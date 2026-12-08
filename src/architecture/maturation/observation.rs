//! Resolve the source observed at each possible selector register value.
use super::{Files, Map, Result, Value, int, items, name, truthy};
use crate::semantic_json::{ints, refs};
use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};
use regex::Regex;
use serde_json::json;
use std::collections::BTreeSet;
pub(super) const VERSION: &str = "bio2rtl-observation-source-projection-v1";
fn evaluate(e: &Value, selector: &str, value: i64) -> Option<BigInt> {
    Some(match e[0].as_str()? {
        "CONST" => e[1].to_string().parse().ok()?,
        "REG" if e[1] == selector => value.into(),
        "BIT_VALUE" => {
            (evaluate(&e[1], selector, value)? >> int(&e[2]).ok()?.to_usize()?) & BigInt::from(1)
        }
        op @ ("EQ" | "NE") => BigInt::from(
            (evaluate(&e[1], selector, value)? == evaluate(&e[2], selector, value)?)
                == (op == "EQ"),
        ),
        "OP" => {
            let mut xs = items(&e[2])
                .iter()
                .map(|x| evaluate(x, selector, value))
                .collect::<Option<Vec<_>>>()?
                .into_iter();
            match e[1].as_str()? {
                "AND" => {
                    let a = xs.next()?;
                    xs.fold(a, |x, y| x & y)
                }
                "OR" => {
                    let a = xs.next()?;
                    xs.fold(a, |x, y| x | y)
                }
                "SHL" => xs.next()? << xs.next()?.to_usize()?,
                "ADD" => xs.sum(),
                _ => return None,
            }
        }
        _ => return None,
    })
}
pub(crate) struct Mirror<'a> {
    pub history: &'a str,
    pub source: &'a str,
    pub hi: i64,
    pub lo: i64,
    pub invert: bool,
    pub relation: &'a str,
}
pub(crate) fn mirrors(s: &Value) -> Result<Vec<Mirror<'_>>> {
    let re = Regex::new(r"^\s*([A-Za-z_]\w*)\s*=\s*(~)?([A-Za-z_]\w*)\[(\d+):(\d+)\]\s*$").unwrap();
    let mut rows = Vec::new();
    for r in items(&s["gpio_mirror_fusion"]["relations"]) {
        let relation = name(r)?;
        if let Some(m) = re.captures(relation) {
            rows.push(Mirror {
                history: m.get(1).unwrap().as_str(),
                source: m.get(3).unwrap().as_str(),
                hi: m[4].parse().map_err(|_| "invalid slice")?,
                lo: m[5].parse().map_err(|_| "invalid slice")?,
                invert: m.get(2).is_some(),
                relation,
            });
        }
    }
    Ok(rows)
}
fn normalize(e: &Value, mirrors: &Map<&str, &Mirror>) -> Result<Value> {
    Ok(match e[0].as_str() {
        None => Value::Null,
        Some("CONST") => json!({"kind":"constant","value":int(&e[1])?}),
        Some("REG") => {
            let r = name(&e[1])?;
            if let Some(m) = mirrors.get(r) {
                json!({"kind":"register_slice","source":m.source,"invert":m.invert,"hi":m.hi,"lo":m.lo,"relation":m.relation})
            } else {
                json!({"kind":"register","source":r,"invert":false})
            }
        }
        _ => {
            if e[0] == "OP" && e[1] == "AND" {
                let mut mask = None;
                let mut shift = None;
                for a in items(&e[2]) {
                    if a[0] == "CONST" {
                        mask = Some(int(&a[1])?);
                    } else if a.is_array() {
                        shift = Some(a);
                    }
                }
                if let (Some(mask), Some(s)) = (mask, shift)
                    && mask > 0
                    && mask as u64 & (mask as u64 + 1) == 0
                    && s[0] == "OP"
                    && s[1] == "SHR"
                    && let [base, k] = items(&s[2])
                    && *base == json!(["GPIO_INPUT"])
                    && k[0] == "CONST"
                {
                    let lo = int(&k[1])?;
                    return Ok(
                        json!({"kind":"external_input_slice","lo":lo,"hi":lo+i64::from(mask.ilog2()),"invert":false}),
                    );
                }
            }
            json!({"kind":"expression","expression":e})
        }
    })
}
pub(super) fn discover(f: &Files) -> super::Proof<Value> {
    let phase = f.phase.value()?;
    let snap = f.cert("observation_snapshot")?;
    let stor = f.cert("storage_relations")?;
    if snap["status"] != "PASS" || stor["status"] != "PASS" {
        return Ok(json!({"version":VERSION,"status":"N_A","reason":"required proofs not PASS"}));
    }
    let obs = name(&snap["observation_register"])?;
    let sel = name(&snap["selector_register"])?;
    let width = int(&items(&phase["architectural_registers"])
        .iter()
        .find(|r| r["id"] == sel)
        .ok_or_else(|| crate::event_relation::quoted_name(sel))?["width"])?;
    let n = 1usize
        .checked_shl(u32::try_from(width).map_err(|_| "invalid selector width")?)
        .ok_or("invalid selector width")?;
    let mirrors = mirrors(&stor)?;
    let aliases = mirrors.iter().map(|r| (r.history, r)).collect();
    let mut predicates = Vec::new();
    for b in items(&phase["predicate_basis"]) {
        let e = &b["expression"];
        let mut rs = BTreeSet::new();
        refs(e, &mut rs);
        if rs.len() == 1 && rs.contains(sel) {
            predicates.push((name(&b["id"])?, e));
        }
    }
    let known: Vec<Map<_, _>> = (0..n)
        .map(|v| {
            predicates
                .iter()
                .filter_map(|(id, e)| Some((*id, !evaluate(e, sel, v as i64)?.is_zero())))
                .collect()
        })
        .collect();
    let mut values = vec![Vec::new(); n];
    let mut evidence = Vec::new();
    for r in items(&phase["update_rules"])
        .iter()
        .filter(|r| r["target"] == obs && truthy(&r["materialize"]))
    {
        let src = normalize(&r["outcome"], &aliases)?;
        let mut compatible = Vec::new();
        for (i, m) in known.iter().enumerate() {
            if items(&r["enable"]).iter().all(|x| {
                x["basis"]
                    .as_str()
                    .and_then(|k| m.get(k))
                    .is_none_or(|p| *p == truthy(&x["polarity"]))
            }) {
                compatible.push(i);
                if !values[i].contains(&src) {
                    values[i].push(src.clone());
                }
            }
        }
        evidence.push(json!({"rule_id":r["rule_id"],"source_transition_ids":items(&r["source_transition_ids"]),"selector_values":compatible,"source":src}));
    }
    let mut final_src = Map::new();
    let mut ambiguous = Map::new();
    let mut ext = Vec::new();
    let mut resolved = Vec::new();
    for (i, mut xs) in values.into_iter().enumerate() {
        if xs.len() == 1 {
            let src = xs.pop().unwrap();
            if src["kind"] == "external_input_slice" {
                ext.push(i);
            }
            resolved.push(i as i64);
            final_src.insert(i.to_string(), src);
        } else {
            ambiguous.insert(i.to_string(), xs);
        }
    }
    let mut expected = snap
        .get("selector_values")
        .map(ints)
        .transpose()?
        .unwrap_or_default();
    expected.sort();
    let pass = resolved == expected && ambiguous.is_empty() && !ext.is_empty();
    Ok(
        json!({"version":VERSION,"status":if pass{"PASS"}else{"FAIL"},"observation_register":obs,"selector_register":sel,"selector_width":width,
        "selector_values":expected,"source_by_selector":final_src,"ambiguous_or_missing":ambiguous,"external_input_selector_values":ext,"snapshot_bits":items(&snap["snapshot_bits"]),"rule_evidence":evidence,
        "authority":["phase40.update_rules","observation_snapshot","storage_relations"],"physical_recipe_used":false,"protocol_names_used":false}),
    )
}
