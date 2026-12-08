//! Recover indexed observation outputs from counter offsets, source selection and snapshots.
mod select;
use super::{Context, Result, banks, bindings::Binding};
use crate::{
    boolean::Expr,
    semantic_json::{int, ints, items, name, truthy},
    xschem::read_json,
};
use select::Bit;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};

struct Index<'a> {
    obs: &'a str,
    count: &'a str,
    subtract: i64,
    bit: i64,
    compare: i64,
}
fn indexed(e: &Value) -> Option<Index<'_>> {
    let [op, left, right] = items(e) else {
        return None;
    };
    let (mut lhs, mut rhs) = (left, right);
    if op != "EQ" {
        return None;
    }
    if lhs.get(0).is_some_and(|x| x == "CONST") {
        std::mem::swap(&mut lhs, &mut rhs);
    }
    let [c, compare] = items(rhs) else {
        return None;
    };
    let [b, shr, bit] = items(lhs) else {
        return None;
    };
    let [op, s, args] = items(shr) else {
        return None;
    };
    let [obs, idx] = items(args) else { return None };
    let [ir, obs] = items(obs) else { return None };
    let [sub, minus, args] = items(idx) else {
        return None;
    };
    let [count, literal] = items(args) else {
        return None;
    };
    let [r, count] = items(count) else {
        return None;
    };
    let [k, subtract] = items(literal) else {
        return None;
    };
    if c != "CONST"
        || b != "BIT_VALUE"
        || op != "OP"
        || s != "SHR"
        || ir != "REG"
        || sub != "OP"
        || minus != "SUB"
        || r != "REG"
        || k != "CONST"
    {
        return None;
    }
    Some(Index {
        obs: obs.as_str()?,
        count: count.as_str()?,
        subtract: int(subtract).ok()?,
        bit: int(bit).ok()?,
        compare: int(compare).ok()?,
    })
}
type BitPairs = Map<String, Map<i64, (String, String)>>;
fn bank_pairs(cert: &Value) -> Result<BitPairs> {
    let mut result = Map::new();
    for b in items(&cert["banks"]) {
        let names = banks::naming(b)?;
        let mut bits = Map::new();
        for bit in names {
            let q = name(&bit["q"])?.into();
            let qb = name(&bit["qb"])?.into();
            bits.insert(
                int(&bit["semantic_bit"])?,
                if bit["semantic_on"] == "qb" {
                    (qb, q)
                } else {
                    (q, qb)
                },
            );
        }
        result
            .entry(name(&b["semantic_source"])?.to_owned())
            .or_insert(bits);
    }
    Ok(result)
}
fn pair<'a>(banks: &'a BitPairs, source: &str, bit: i64) -> Result<&'a (String, String)> {
    banks
        .get(source)
        .and_then(|b| b.get(&bit))
        .ok_or_else(|| format!("missing physical observation bit {source}[{bit}]"))
}
fn source_bit(banks: &BitPairs, source: &Value, bit: usize, snap: &Value) -> Result<Expr> {
    let kind = name(&source["kind"])?;
    if kind == "constant" {
        let i = int(&source["value"])?;
        return Ok(Expr::Const(
            i.checked_shr(bit as u32)
                .unwrap_or(if i < 0 { -1 } else { 0 })
                & 1
                != 0,
        ));
    }
    let lo = source.get("lo").map_or(Ok(0), int)?;
    let hi = source.get("hi").map_or(Ok(-1), int)?;
    if (bit as i64) >= hi.saturating_sub(lo).saturating_add(1) {
        return Ok(Expr::Const(false));
    }
    let net = match kind {
        "register_slice" => {
            let (q, qb) = pair(banks, name(&source["source"])?, lo + bit as i64)?;
            if truthy(&source["invert"]) { qb } else { q }
        }
        "external_input_slice" => {
            if !truthy(&snap["claims"]["external_input_source_requires_snapshot"]) {
                return Err("external observation source lacks snapshot proof".into());
            }
            let Some(n) = snap["snapshot_bits"].get(bit) else {
                return Ok(Expr::Const(false));
            };
            &pair(banks, name(&snap["observation_register"])?, int(n)?)?.0
        }
        _ => return Err(format!("unsupported observation source kind '{kind}'")),
    };
    Ok(Expr::Var(net.clone()))
}
fn unobserved_at_zero(oe: &Value) -> Result<bool> {
    for rows in oe["truth_table_by_control_state"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        let mut groups = Map::<String, Map<i64, i64>>::new();
        for r in items(rows) {
            if r.get("count_zero").map_or(Ok(0), int)? != 1 {
                continue;
            }
            let mut key = r.clone();
            let d = key.as_object_mut().ok_or("invalid OE truth row")?;
            d.remove("data_predicate");
            d.remove("next_oe");
            groups.entry(key.to_string()).or_default().insert(
                r.get("data_predicate").map_or(Ok(0), int)?,
                r.get("next_oe").map_or(Ok(0), int)?,
            );
        }
        if groups
            .values()
            .any(|m| m.values().collect::<Set<_>>().len() > 1)
        {
            return Ok(false);
        }
    }
    Ok(true)
}
fn size(width: usize) -> Result<usize> {
    1usize
        .checked_shl(width as u32)
        .ok_or_else(|| "observation selector exceeds addressable size".into())
}

impl Context<'_> {
    pub(super) fn observation_tx(&self) -> Result<Value> {
        let oe = self.cert("oe_recurrence")?;
        let shared = self.cert("shared_counter")?;
        let index = self.cert("shared_counter_index_projection")?;
        let snap = self.cert("observation_snapshot")?;
        let src = self.cert("observation_source_projection")?;
        let local = self.cert("observation_local_bit_elimination")?;
        if local.is_null()
            || [&oe, &shared, &index, &snap, &src]
                .into_iter()
                .any(|v| v["status"] != "PASS")
        {
            return Ok(Value::Null);
        }
        let basis = oe["data_predicate_basis"].as_str().unwrap_or("");
        let phase = self.phase()?;
        let Some(parsed) = items(&phase["predicate_basis"])
            .iter()
            .find(|r| r["id"] == basis)
            .and_then(|r| indexed(&r["expression"]))
        else {
            return Ok(Value::Null);
        };
        if parsed.bit != 0
            || parsed.count != index["semantic_count_source"]
            || parsed.count != oe["decrement_count_source"]
            || index["relations_by_phase"]["H"]
                .get("offset_mod")
                .map_or(Ok(-999), int)?
                != parsed.subtract
        {
            return Ok(Value::Null);
        }
        let width = usize::try_from(int(&index["physical_counter_width"])?)
            .map_err(|_| "negative counter width")?;
        let modulus = size(width)?;
        let load = self.cert("load_hold_semantic_recurrence")?;
        let counter = self.interface_binding(Binding::SharedCounter, false)?;
        let oe_bind = self.interface_binding(Binding::OutputEnable, false)?;
        if load["status"] != "PASS" || !truthy(&counter) || !truthy(&oe_bind) {
            return Ok(Value::Null);
        }
        let bits = items(&counter["counter_bits"]);
        if bits.len() != width {
            return Ok(Value::Null);
        }
        let mut variables = Vec::new();
        let mut index_bits = Vec::new();
        for (i, b) in bits.iter().enumerate() {
            let q = name(&b["net"])?.to_owned();
            let qb = name(&b["complement"])?.to_owned();
            index_bits.push(json!({"q":q,"qb":qb}));
            variables.push(Bit {
                name: format!("index_{i}"),
                q,
                qb,
            });
        }
        let selector = name(&src["selector_register"])?;
        let selector_width =
            usize::try_from(int(&src["selector_width"])?).map_err(|_| "negative selector width")?;
        let banks = bank_pairs(&load)?;
        for i in 0..selector_width {
            let (q, qb) = pair(&banks, selector, i as i64)?;
            variables.push(Bit {
                name: format!("selector_{i}"),
                q: q.clone(),
                qb: qb.clone(),
            });
        }
        let count = size(selector_width)?;
        let mut values = ints(&src["selector_values"])?;
        values.sort_unstable();
        if values.into_iter().ne(0..count as i64) {
            return Ok(Value::Null);
        }
        let sources = (0..count)
            .map(|s| {
                src["source_by_selector"]
                    .get(s.to_string())
                    .ok_or_else(|| format!("missing observation source {s}"))
            })
            .collect::<Result<Vec<_>>>()?;
        let storage = items(&phase["storage_optimization"]["register_storage"])
            .iter()
            .find(|r| r["register"] == parsed.obs);
        let w = if let Some(s) = storage {
            s.get("semantic_width").map_or(Ok(1), int)?
        } else {
            let r = items(&phase["architectural_registers"])
                .iter()
                .find(|r| r["id"] == parsed.obs)
                .ok_or_else(|| format!("no semantic storage {}", parsed.obs))?;
            r.get("width").map_or(Ok(1), int)?
        };
        let obs_width = usize::try_from(w).map_err(|_| "negative observation width")?;
        let selector_bits = &variables[width..];
        let select_order = selector_bits.iter().rev().collect::<Vec<_>>();
        let mut obs = Vec::new();
        for bit in 0..obs_width {
            let vals = sources
                .iter()
                .map(|s| source_bit(&banks, s, bit, &snap).map(Some))
                .collect::<Result<Vec<_>>>()?;
            obs.push(select::synth(&vals, &select_order)?);
        }
        let mut checks = Vec::new();
        for r in items(&local["results"]) {
            if r["register"] != parsed.obs
                || r["classification"] != "PASS_OBSERVATION_LOCAL_BIT_ELIMINATION"
            {
                continue;
            }
            let bit = usize::try_from(int(&r["semantic_bit"])?)
                .map_err(|_| "negative observation bit")?;
            let f = &r["formula"];
            let mut ok = false;
            if f["kind"] == "ATOM" && f["atom"]["register"] == selector {
                let val = int(&f["atom"]["value"])?;
                let mut want = Expr::Const(true);
                for (i, b) in selector_bits.iter().enumerate() {
                    want = Expr::And(vec![
                        want,
                        Expr::Var(if val >> i & 1 != 0 {
                            b.q.clone()
                        } else {
                            b.qb.clone()
                        }),
                    ])
                    .canon();
                }
                ok = obs.get(bit) == Some(&want);
            }
            checks.push(json!({"bit":bit,"status":if ok{"PASS"}else{"FAIL"}}));
        }
        if checks.iter().any(|r| r["status"] != "PASS") {
            return Err(format!(
                "observation-local projection mismatch {}",
                crate::semantic_literal::repr(&json!(checks))
            ));
        }
        if !unobserved_at_zero(&oe)? {
            return Err("data predicate is observed at count_zero".into());
        }
        let mut table = Vec::new();
        for s in &sources {
            for i in 0..modulus {
                table.push(if i == modulus - 1 {
                    None
                } else if i >= obs_width {
                    Some(Expr::Const(false))
                } else {
                    Some(source_bit(&banks, s, i, &snap)?)
                });
            }
        }
        let p = self.root.join("technology/tr1um_cell_area.json");
        let area = if p.exists() {
            let data: Value = read_json(&p)?;
            match data.get("cell_area_um2") {
                Some(d) => serde_json::from_value(d.clone()).map_err(|e| e.to_string())?,
                None => Map::new(),
            }
        } else {
            Map::new()
        };
        let (expr, order) = select::best_order(&variables, &table, parsed.compare, &area)?;
        let out = oe_bind["data_predicate"]["net"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("pred_{}", basis.to_lowercase()), str::to_owned);
        let mut inputs = Set::new();
        expr.variables(&mut inputs);
        let mut comps = Map::new();
        for b in &variables {
            comps.insert(&b.q, &b.qb);
        }
        for b in &variables {
            comps.insert(&b.qb, &b.q);
        }
        Ok(
            json!({"version":"bio2rtl-auto-observation-indexed-output-plan-v1","interface_inputs":inputs,"interface_outputs":[out],"outputs":{(out):expr.json()},"helpers":{},"complements":comps,
            "resolved_from":"semantic_indexed_predicate+shared_counter_projection+observation_source_projection+snapshot_proof","binding_discovery_from_semantic_authority_complete":true,
            "semantic_basis":basis,"semantic_indexed_predicate":{"observation_register":parsed.obs,"count_register":parsed.count,"subtract":parsed.subtract,"bit_value_bit":parsed.bit,"compare_value":parsed.compare},
            "physical_index_relation":{"phase":"H","offset_cancelled":parsed.subtract,"width":width,"dontcare_index":modulus-1,"index_bits":index_bits},
            "observation_projection":{"register":parsed.obs,"width":obs_width,"selector_register":selector,"selector_width":selector_width},"observation_local_cross_checks":checks,"technology_factoring_search":order}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_count_must_hide_both_data_values_in_each_control_group() {
        let mut oe = json!({"truth_table_by_control_state":{"0":[{"count_zero":1,"control":1,"data_predicate":0,"next_oe":0},
            {"count_zero":1,"control":1,"data_predicate":1,"next_oe":0},{"count_zero":1,"control":0,"data_predicate":1,"next_oe":1}]}});
        assert!(unobserved_at_zero(&oe).unwrap());
        oe["truth_table_by_control_state"]["0"][1]["next_oe"] = json!(1);
        assert!(!unobserved_at_zero(&oe).unwrap());
    }
}
