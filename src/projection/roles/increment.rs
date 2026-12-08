//! Prove whether a rising event increments the shared counter, including terminal handling.
use super::{Context, Result, clock, fit, predicate, samples};
use crate::boolean::Expr;
use crate::semantic_json::{int, items, truthy};
use serde_json::{Value, json};
use std::collections::BTreeMap as Map;

pub(in crate::projection) fn increment(ctx: &Context) -> Result<Value> {
    const VER: &str = "bio2rtl-shared-counter-increment-role-v1";
    let status = |st: &str, why: &str| json!({"version":VER,"status":st,"reason":why});
    let cert = ctx.cert("shared_counter")?;
    if cert.is_null() {
        return Ok(status("N_A", "no shared-counter proof"));
    }
    if cert["status"] != "PASS" || truthy(&cert["counterexamples"]) {
        return Ok(status("N_A", "shared-counter proof not PASS"));
    }
    let src = cert["semantic_sources"]["increment_source"]
        .as_str()
        .unwrap_or("");
    if src.is_empty() {
        return Ok(status("FAIL", "increment semantic source absent"));
    }
    let width =
        u32::try_from(int(&cert["counter_width"])?).map_err(|_| "negative counter width")?;
    let mask = 1i64
        .checked_shl(width)
        .and_then(|v| v.checked_sub(1))
        .ok_or("counter width exceeds supported register size")?;
    let shift = clock::shift(ctx)?;
    if shift["status"] != "PASS" {
        return Ok(status("FAIL", "base legal-domain phase role unavailable"));
    }
    let projected = predicate::projections(ctx)?;
    let phase = ctx.phase()?;
    let basis = predicate::basis(phase)?;
    let condition = json!(["EQ", ["REG", src], ["CONST", mask]]);
    let term = items(&phase["predicate_basis"])
        .iter()
        .filter_map(|r| r["id"].as_str())
        .find(|id| projected.contains_key(*id) && basis[*id] == condition);
    let Some(id) = term else {
        return Ok(status(
            "FAIL",
            "no projected terminal predicate for increment source",
        ));
    };
    let ctrl = ctx.read("generated_certificates/control_factorization.json")?;
    let plan = crate::recipe_keys::encoding_plan(ctx.root)?;
    if !truthy(&plan) {
        return Ok(status("FAIL", "control encoding plan unavailable"));
    }
    let (rise, fall) = match clock::bank_names(ctx) {
        Ok(v) => v,
        Err(e) => {
            return Ok(status(
                "FAIL",
                &format!("control physical projection unavailable: {e}"),
            ));
        }
    };
    if rise.is_empty() && fall.is_empty() {
        return Ok(status(
            "FAIL",
            "factorized control physical interface unavailable",
        ));
    }
    let controls = clock::Controls {
        rise,
        fall,
        codes: super::super::predicates::control_codes(&ctrl, &plan)?,
    };
    let latch = ctx.latch(None)?;
    let expr = Expr::parse(&shift["expression"])?.canon();
    let features = vec!["phase_role".into(), id.into()];
    let mut table = fit::Table::new();
    let mut legal = 0;
    let mut expanded = 0;
    let mut conflicts = Vec::new();
    for row in samples::samples(ctx, Some("PHEVT_RISE"))? {
        let Some(st) = row.control_state.filter(|_| row.phase == "L") else {
            continue;
        };
        let (Some(&a), Some(&b)) = (row.semantic.get(src), row.next_semantic.get(src)) else {
            continue;
        };
        legal += 1;
        let mut env = controls.env(st)?;
        if let Some((s, q, _)) = &latch
            && let Some(v) = row.semantic.get(s)
        {
            env.insert(q.clone(), (v & 1) as u8);
        }
        let Ok(enabled) = expr.evaluate(&env) else {
            continue;
        };
        let term = predicate::value(&row, id, &basis[id]);
        let target = a != mask && b == (a.wrapping_add(1) & mask);
        for &v in match term {
            Some(false) => &[0][..],
            Some(true) => &[1][..],
            None => &[0, 1][..],
        } {
            let key = vec![u8::from(enabled), v];
            expanded += 1;
            if let Some(old) = table.insert(key.clone(), target)
                && old != target
                && conflicts.len() < 16
            {
                conflicts.push(
                    json!({"key":key,"old":u8::from(old),"new":u8::from(target),"class":row.class}),
                );
            }
        }
    }
    if !conflicts.is_empty() {
        return Ok(
            json!({"version":VER,"status":"FAIL","reason":"increment role conflict","counterexamples":conflicts}),
        );
    }
    let (abstract_expr, dc) = fit::minimize(&features, &table)?;
    let physical = fit::substitute(
        &abstract_expr,
        &Map::from([
            ("phase_role".into(), shift["expression"].clone()),
            (id.into(), projected[id].clone()),
        ]),
    );
    Ok(
        json!({"version":VER,"status":"PASS","role":"shared_counter_increment_enable","semantic_source":src,"event":"PHEVT_RISE",
        "chosen_features":features,"abstract_expression":abstract_expr,"physical_expression":physical,"legal_rows":legal,"expanded_partial_rows":expanded,
        "unique_cared_rows":table.len(),"dontcare_rows":dc,"counterexamples":[],"authority":["shared-counter recurrence proof","legal-domain phase role","semantic predicate projection","legal product"],
        "binding_cache_used":false,"protocol_names_used_for_discovery":false}),
    )
}
