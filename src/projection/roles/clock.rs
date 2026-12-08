//! Prove the shift enable on the reachable physical control, data and latch bits.
use super::{Context, Result, fit, predicate, samples};
use crate::semantic_json::{int, items, name, names, refs, truthy};
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};

pub(super) fn bank_names(ctx: &Context) -> Result<(Vec<String>, Vec<String>)> {
    let c = ctx.contract("phase_factorized_control")?;
    let binding = if c.is_null() {
        ctx.control_binding()?
    } else {
        c["neutral_interface_binding"].clone()
    };
    let q = |bank: &str| {
        binding["banks"][bank]
            .get("q")
            .map_or_else(|| Ok(Vec::new()), names)
    };
    Ok((q("rise")?, q("fall")?))
}
pub(super) struct Controls {
    pub rise: Vec<String>,
    pub fall: Vec<String>,
    pub codes: Map<i64, (i64, i64)>,
}
impl Controls {
    pub fn env(&self, state: i64) -> Result<Map<String, u8>> {
        let &(r, f) = self
            .codes
            .get(&state)
            .ok_or_else(|| format!("unknown control state {state}"))?;
        let mut env = Map::new();
        for (bank, code) in [(&self.rise, r), (&self.fall, f)] {
            for (i, n) in bank.iter().enumerate() {
                env.insert(
                    n.clone(),
                    ((code.checked_shr(i as u32).unwrap_or(0)) & 1) as u8,
                );
            }
        }
        Ok(env)
    }
}
fn shift_guard(row: &samples::Sample, e: &Value, pid: &str) -> Option<bool> {
    let semantic = || {
        if e.get(0)? != "EQ" || e.get(2)?.get(0)? != "CONST" {
            return None;
        }
        let lhs = e.get(1)?;
        let c = int(&e[2][1]).ok()?;
        match lhs[0].as_str()? {
            "REG" => Some(*row.semantic.get(lhs[1].as_str()?)? == c),
            "BIT_VALUE" if lhs[1][0] == "REG" => {
                let a = *row.semantic.get(lhs[1][1].as_str()?)?;
                let i = u32::try_from(int(&lhs[2]).ok()?).ok()?;
                Some((a.checked_shr(i).unwrap_or(if a < 0 { -1 } else { 0 }) & 1) == c)
            }
            _ => None,
        }
    };
    semantic().or_else(|| row.guard_basis_values.get(pid).map(|v| *v != 0))
}
pub(in crate::projection) fn shift(ctx: &Context) -> Result<Value> {
    const VER: &str = "bio2rtl-legal-role-shift-clock-v1";
    let na = |why: String| json!({"version":VER,"status":"N_A","reason":why});
    let phase = ctx.phase()?;
    let cert = ctx.read("generated_certificates/shift_quotient.json")?;
    if cert["status"] != "PASS" {
        return Ok(na("shift proof not PASS".into()));
    }
    let src = name(&cert["shift_register"])?;
    let rules = items(&phase["update_rules"])
        .iter()
        .filter(|r| {
            r["target"] == src
                && r["event_class"] == "PHEVT_RISE"
                && r["operation"] == "GENERIC_EXPR"
        })
        .collect::<Vec<_>>();
    let [rule] = rules.as_slice() else {
        return Ok(na(format!(
            "unique shift rise rule not found ({})",
            rules.len()
        )));
    };
    let (rise, fall) = bank_names(ctx)?;
    let mut features = rise.clone();
    features.extend(fall.clone());
    if features.is_empty() {
        return Ok(na("factorized control interface unavailable".into()));
    }
    let basis = predicate::basis(phase)?;
    let mut sources = Set::new();
    let mut guards = Vec::new();
    for g in items(&rule["enable"]) {
        let id = name(&g["basis"])?;
        let e = basis
            .get(id)
            .ok_or_else(|| format!("missing shift predicate {id}"))?;
        refs(e, &mut sources);
        guards.push((id, e, truthy(&g["polarity"])));
    }
    let mut pairs = Map::new();
    for src in sources {
        let bits = ctx.pairs(&src, &Value::Null)?;
        if !bits.is_empty() {
            features.extend(bits.iter().map(|(_, q, _)| q.clone()));
            pairs.insert(src, bits);
        }
    }
    let latch = ctx
        .latch(None)?
        .filter(|(src, q, _)| !src.is_empty() && !q.is_empty());
    if let Some((_, q, _)) = &latch {
        features.push(q.clone());
    }
    let mut unique = Set::new();
    features.retain(|n| unique.insert(n.clone()));
    let ctrl = ctx.read("generated_certificates/control_factorization.json")?;
    let plan = crate::recipe_keys::encoding_plan(ctx.root)?;
    if !truthy(&plan) {
        return Err("control encoding plan unavailable".into());
    }
    let controls = Controls {
        rise,
        fall,
        codes: super::super::predicates::control_codes(&ctrl, &plan)?,
    };
    let mut table = fit::Table::new();
    let mut rows = Vec::new();
    let mut conflicts = Vec::new();
    'sample: for row in samples::samples(ctx, Some("PHEVT_RISE"))? {
        let Some(st) = row.control_state.filter(|_| row.phase == "L") else {
            continue;
        };
        let mut env = controls.env(st)?;
        for (src, bits) in &pairs {
            let Some(&v) = row.semantic.get(src) else {
                continue 'sample;
            };
            for (i, q, _) in bits {
                let i = u32::try_from(*i).map_err(|_| "negative physical bit index")?;
                env.insert(
                    q.clone(),
                    (v.checked_shr(i).unwrap_or(if v < 0 { -1 } else { 0 }) & 1) as u8,
                );
            }
        }
        if let Some((s, q, _)) = &latch {
            let Some(v) = row.semantic.get(s) else {
                continue;
            };
            env.insert(q.clone(), (v & 1) as u8);
        }
        let mut target = true;
        for &(id, e, positive) in &guards {
            let Some(v) = shift_guard(&row, e, id) else {
                continue 'sample;
            };
            target &= v == positive;
        }
        let key = features
            .iter()
            .map(|n| {
                env.get(n)
                    .copied()
                    .ok_or_else(|| format!("unknown physical net {n}"))
            })
            .collect::<Result<Vec<_>>>()?;
        if let Some(old) = table.insert(key.clone(), target)
            && old != target
            && conflicts.len() < 16
        {
            conflicts.push(json!({"physical_key":key,"old":u8::from(old),"new":u8::from(target),"class":row.class}));
        }
        rows.push((key, target, row.class));
    }
    if !conflicts.is_empty() {
        return Ok(
            json!({"version":VER,"status":"FAIL","reason":"role not a function of projected physical features","counterexamples":conflicts}),
        );
    }
    let (expr, dc) = fit::minimize(&features, &table)?;
    let truth = crate::boolean::proof::Domain::new(&features, features.len() as i64)?
        .table(&crate::boolean::Expr::parse(&expr)?)?;
    let mut bad = Vec::new();
    for (key, t, class) in &rows {
        let index = key.iter().rev().fold(0u64, |a, &b| (a << 1) | u64::from(b));
        let got = truth.bit(index);
        if got != *t && bad.len() < 16 {
            bad.push(json!({"class":class,"got":u8::from(got),"expected":u8::from(*t),"physical_key":key}));
        }
    }
    Ok(
        json!({"version":VER,"status":if bad.is_empty(){"PASS"}else{"FAIL"},"role":"shift_clock_enable","semantic_source":src,"event":"PHEVT_RISE",
        "physical_variables":features,"expression":expr,"legal_rows":rows.len(),"unique_physical_rows":table.len(),"on_rows":table.values().filter(|&&v|v).count(),"dontcare_rows":dc,
        "counterexamples":bad,"semantic_rule_id":rule["rule_id"],"authority":["phase40.update_rules","directfsm_table selected guard polarities","behavioral_quotient representatives","legal_product","control_factorization","semantic architecture contracts"],
        "recovered_predicate_binding_cache_used":false,"protocol_names_used_for_discovery":false}),
    )
}
