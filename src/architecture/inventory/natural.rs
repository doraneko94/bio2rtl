//! Determine which physical input events can update individual retained bits.
use super::{Map, Result, Set, Value, int, items, name};
use num_bigint::BigInt;
use serde_json::json;

// With no cross-bit operations, evaluating all-zero and all-one input words
// gives both rows of the unary truth table for every bit in a single walk.
fn unary_words(e: &Value, reg: &str) -> Option<(BigInt, BigInt)> {
    match e.get(0)?.as_str()? {
        "REG" if e[1] == reg && items(e).len() == 2 => Some((0.into(), (-1).into())),
        "CONST" => {
            let value = crate::semantic_json::wide_int(&e[1]).ok()?;
            Some((value.clone(), value))
        }
        "OP" => {
            let op = e[1].as_str()?;
            let initial = match op {
                "AND" => -1,
                "OR" | "XOR" => 0,
                _ => return None,
            };
            items(&e[2])
                .iter()
                .try_fold((initial.into(), initial.into()), |(a, b), child| {
                    let (lo, hi) = unary_words(child, reg)?;
                    Some(match op {
                        "AND" => (a & lo, b & hi),
                        "OR" => (a | lo, b | hi),
                        _ => (a ^ lo, b ^ hi),
                    })
                })
        }
        _ => None,
    }
}
pub(crate) fn changed_bits(expr: &Value, reg: &str, width: i64) -> Set<i64> {
    let Some((zero, one)) = unary_words(expr, reg) else {
        return (0..width).collect();
    };
    let changed = zero | !one;
    (0..width).filter(|i| changed.bit(*i as u64)).collect()
}
pub fn domain(phase: &Value, reg: &str, store: &Value, keep: Option<&[i64]>) -> Result<Value> {
    let width = store["semantic_width"]
        .as_i64()
        .filter(|n| *n != 0)
        .or_else(|| store["storage_bits"].as_i64().filter(|n| *n != 0))
        .unwrap_or(1);
    let mut active = Set::new();
    for r in items(&phase["update_rules"])
        .iter()
        .filter(|r| r["target"] == reg)
    {
        let changed = changed_bits(&r["outcome"], reg, width);
        if keep.map_or(!changed.is_empty(), |bs| {
            bs.iter().any(|b| changed.contains(b))
        }) {
            active.insert(r["event_class"].as_str().unwrap_or(""));
        }
    }
    let tokens: Set<_> = active
        .iter()
        .flat_map(|s| s.split('+'))
        .filter(|s| !s.is_empty())
        .collect();
    let edges: Vec<_> = ["PHEVT_RISE", "PHEVT_FALL"]
        .into_iter()
        .filter(|s| tokens.contains(s))
        .collect();
    let asyncs: Vec<_> = tokens
        .into_iter()
        .filter(|s| s.starts_with("HEVT"))
        .collect();
    let clock = match edges.as_slice() {
        [] if active.is_empty() => "STATIC_HOLD",
        [] => "EVENT_ONLY",
        [edge] => *edge,
        _ => "MULTI_PHASE_EDGE",
    };
    Ok(
        json!({"clock_domain":clock,"phase_edges":edges,"async_event_candidates":asyncs,"active_event_classes":active}),
    )
}
pub fn latch_candidates(
    phase: &Value,
    storage: &Map<&str, &Value>,
    arch: &Map<&str, &Value>,
) -> Result<Vec<String>> {
    let edges = items(&phase["scheduler_detectors"])
        .iter()
        .filter(|d| d["kind"] == "QUALIFIED_INPUT_EDGE")
        .map(|d| name(&d["event_id"]))
        .collect::<Result<Set<_>>>()?;
    let mut out = Vec::new();
    // Retain the storage-plan order, including multiple independent latches.
    for row in items(&phase["storage_optimization"]["register_storage"]) {
        let reg = name(&row["register"])?;
        if storage[reg]["storage_bits"] != 1
            || !arch.get(reg).is_some_and(|r| r["kind"] == "SEMANTIC")
        {
            continue;
        }
        let mut edge_values = Set::new();
        let mut compatible = true;
        for r in items(&phase["update_rules"])
            .iter()
            .filter(|r| r["target"] == reg)
        {
            let e = &r["outcome"];
            if items(e).len() != 2 || e[0] != "CONST" || !matches!(e[1].as_i64(), Some(0 | 1)) {
                compatible = false;
                break;
            }
            if name(&r["event_class"])?
                .split('+')
                .any(|s| edges.contains(s))
            {
                edge_values.insert(int(&e[1])?);
            }
        }
        if compatible && edge_values.len() == 2 {
            out.push(reg.into());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod bit_effect_tests {
    use super::*;

    #[test]
    fn wide_constants_only_change_the_bits_selected_by_the_expression() {
        let high = BigInt::from(1u8) << 128usize;
        let e = json!([
            "OP",
            "XOR",
            [["REG", "acc"], ["CONST", high.to_string()], ["CONST", 1]]
        ]);
        assert_eq!(changed_bits(&e, "acc", 130), Set::from([0, 128]));
        let e = json!([
            "OP",
            "AND",
            [["REG", "acc"], ["CONST", (!high).to_string()]]
        ]);
        assert_eq!(changed_bits(&e, "acc", 130), Set::from([128]));
        assert_eq!(changed_bits(&e, "other", 3), Set::from([0, 1, 2]));
    }
}
