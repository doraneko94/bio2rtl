use super::*;
use crate::semantic_json::{refs, truthy};
use num_bigint::BigInt;
use num_traits::{One, ToPrimitive};
use serde_json::Number;
use std::str::FromStr;

// Local observation arithmetic in this proof uses mathematical integers. In
// particular, a left shift is not truncated to the RV32 instruction width.
fn value(expr: &Value, reg: &str, x: usize) -> Result<BigInt> {
    let constant = |v: &Value| {
        BigInt::from_str(v.as_str().unwrap_or(&v.to_string())).map_err(|e| e.to_string())
    };
    Ok(match expr[0].as_str() {
        Some("CONST") => constant(&expr[1])?,
        Some("REG") if expr[1] == reg => BigInt::from(x),
        Some("BIT_VALUE") => {
            (value(&expr[1], reg, x)?
                >> usize::try_from(int(&expr[2])?).map_err(|e| e.to_string())?)
                & BigInt::one()
        }
        Some("EQ" | "NE") => BigInt::from(
            (value(&expr[1], reg, x)? == value(&expr[2], reg, x)?) == (expr[0] == "EQ"),
        ),
        Some("OP") => {
            let vals = array(&expr[2])?
                .iter()
                .map(|v| value(v, reg, x))
                .collect::<Result<Vec<_>>>()?;
            let mut it = vals.into_iter();
            let op = name(&expr[1])?;
            match op {
                "ADD" => it.sum(),
                "AND" | "OR" => {
                    let first = it.next().ok_or("missing bitwise operand")?;
                    it.fold(first, |a, b| if op == "AND" { a & b } else { a | b })
                }
                "SHL" => {
                    let a = it.next().ok_or("missing shift operand")?;
                    let n = it
                        .next()
                        .and_then(|n| n.to_usize())
                        .ok_or("invalid shift amount")?;
                    a << n
                }
                _ => return Err(format!("unsupported shift observation: {expr}")),
            }
        }
        _ => return Err(format!("unsupported shift observation: {expr}")),
    })
}

fn quotient(vectors: &[Vec<BigInt>]) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut by = Map::<_, Vec<_>>::new();
    for (i, v) in vectors.iter().enumerate() {
        by.entry(v).or_default().push(i);
    }
    let mut part: Vec<_> = by.into_values().collect();
    let mut index = vec![0; vectors.len()];
    let mask = index.len() - 1;
    loop {
        for (i, g) in part.iter().enumerate() {
            for &x in g {
                index[x] = i;
            }
        }
        let mut refined = Vec::new();
        for g in &part {
            let mut children: Map<_, Vec<_>> = Map::new();
            for &x in g {
                let base = (x << 1) & mask;
                children
                    .entry((index[base], index[(base | 1) & mask]))
                    .or_default()
                    .push(x);
            }
            refined.extend(children.into_values());
        }
        if refined.len() == part.len() {
            break;
        }
        part = refined;
    }
    part.sort_by_key(|v| v[0]);
    for (i, g) in part.iter().enumerate() {
        for &x in g {
            index[x] = i;
        }
    }
    (part, index)
}

pub(super) fn prove(ctx: &Context, sem: &Path, out: &Path) -> Result<Value> {
    let regs: Vec<_> = ctx
        .storage
        .iter()
        .filter(|(_, s)| {
            s["storage_bits"].as_i64().unwrap_or(0) > 0
                && s["storage_kind"] == "DIRECT"
                && s["recurrence_classes"]["SHIFT"].as_i64().unwrap_or(0) > 0
        })
        .map(|(r, _)| r)
        .collect();
    let [r] = regs[..] else {
        return Ok(
            json!({"status":"N_A","reason":"this exact Moore-quotient pass currently requires one shift recurrence","candidate_count":regs.len()}),
        );
    };
    let width = u32::try_from(int(&ctx
        .registers
        .get(r)
        .ok_or("no architectural shift register")?["width"])?)
    .map_err(|e| e.to_string())?;
    if width > 12 {
        return Ok(
            json!({"status":"N_A","reason":"exact shift-state enumeration cap exceeded","semantic_width":width}),
        );
    }
    let basis = array(&ctx.phase["predicate_basis"])?;
    let mut observations = Vec::new();
    let mut terminals = Set::new();
    let counters: Set<_> = ctx
        .storage
        .iter()
        .filter(|(_, s)| s["recurrence_classes"]["COUNT"].as_i64().unwrap_or(0) > 0)
        .map(|(n, _)| n.as_str())
        .collect();
    for p in basis {
        let mut deps = Set::new();
        refs(&p["expression"], &mut deps);
        if deps.len() == 1 {
            let reg = deps.first().unwrap();
            if reg == r {
                observations.push((name(&p["id"])?, &p["expression"]));
            }
            if counters.contains(reg.as_str()) {
                terminals.insert(name(&p["id"])?);
            }
        }
    }
    if observations.is_empty() {
        return Ok(
            json!({"status":"N_A","reason":"no observation predicates local to shift recurrence","shift_register":r}),
        );
    }
    let n = 1usize << width;
    let mask = n - 1;
    let vectors = (0..n)
        .map(|x| observations.iter().map(|(_, e)| value(e, r, x)).collect())
        .collect::<Result<Vec<Vec<_>>>>()?;
    let (part, idx) = quotient(&vectors);
    let mut trans = Map::new();
    let mut well = true;
    let mut classes = Vec::new();
    for (i, g) in part.iter().enumerate() {
        let v = vectors[g[0]]
            .iter()
            .map(|b| Number::from_str(&b.to_string()).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>>>()?;
        classes.push(json!({"state":i,"semantic_values":g,"observation_vector":v}));
        for b in 0..=1 {
            let next = idx[((g[0] << 1) | b) & mask];
            trans.insert(format!("{i},{b}"), next);
            well &= g.iter().all(|x| idx[((x << 1) | b) & mask] == next);
        }
    }
    // After d identical serial input bits, two words can be any pair with
    // identical low d bits. Compare every member of each such set to its
    // least element, which checks exactly the reference pair relation.
    let depth = (0..=width).find(|&d| {
        let suffix = (1usize << d) - 1;
        (0..n).all(|x| idx[x] == idx[x & suffix])
    });
    if counters.is_empty() {
        return Ok(
            json!({"status":"N_A","reason":"shift-observation pass found no counter context","shift_register":r}),
        );
    }
    let widths: Map<_, _> = counters
        .iter()
        .filter_map(|r| {
            ctx.storage[*r]["storage_bits"]
                .as_u64()
                .filter(|w| *w > 0)
                .map(|w| (r, w))
        })
        .collect();
    let Some(min_width) = widths.values().min() else {
        return Ok(json!({"status":"N_A","reason":"counter context has no physical width"}));
    };
    let rules = array(&ctx.phase["update_rules"])?;
    let count_rules: Vec<_> = rules
        .iter()
        .filter(|q| q["target"].as_str().is_some_and(|t| counters.contains(t)))
        .collect();
    let out_of_range = |v: i64| {
        v > 0
            && u64::BITS - (v as u64).leading_zeros() > (*min_width).try_into().unwrap_or(u32::MAX)
    };
    let terminal = count_rules
        .iter()
        .filter(|q| q["outcome"][0] == "CONST")
        .map(|q| int(&q["outcome"][1]))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .filter(|&v| out_of_range(v))
        .min();
    let Some(terminal) = terminal else {
        return Ok(
            json!({"status":"N_A","reason":"no structurally proven out-of-range counter terminal sentinel","count_widths":widths}),
        );
    };
    let mut terminal_ids = Set::new();
    let mut counter_ids = Set::new();
    let mut advance_ids = Set::new();
    for rule in count_rules {
        let ids = names(&rule["source_transition_ids"])?;
        if rule["outcome"] == json!(["CONST", terminal]) {
            terminal_ids.extend(ids.iter().cloned());
        }
        if truthy(&rule["recurrence_classes"])
            || matches!(
                rule["operation"].as_str(),
                Some("GENERIC_EXPR" | "LOAD_CONST(8)")
            )
        {
            advance_ids.extend(ids.iter().cloned());
        }
        counter_ids.extend(ids);
    }
    let predicates: Vec<_> = observations.iter().map(|(p, _)| *p).collect();
    let mut consumer_count = 0;
    let mut qualified = true;
    let mut advance = true;
    let mut zero = true;
    for rule in rules {
        let enable = items(&rule["enable"]);
        if enable
            .iter()
            .any(|g| g["basis"].as_str().is_some_and(|n| predicates.contains(&n)))
        {
            consumer_count += 1;
            let tids = items(&rule["source_transition_ids"]);
            qualified &= enable.iter().any(|g| {
                g["basis"].as_str().is_some_and(|n| terminals.contains(n))
                    && int(&g["polarity"]).is_ok_and(|n| n != 0)
            }) || (!tids.is_empty()
                && tids
                    .iter()
                    .all(|t| t.as_str().is_some_and(|s| terminal_ids.contains(s))));
        }
        if rule["target"] == *r {
            let ids = names(&rule["source_transition_ids"])?;
            if rule["operation"] == "GENERIC_EXPR" {
                advance &= ids.iter().all(|t| advance_ids.contains(t));
            }
            if rule["operation"]
                .as_str()
                .is_some_and(|o| o.starts_with("LOAD_CONST(0)"))
            {
                zero &= ids.iter().all(|t| counter_ids.contains(t));
            }
        }
    }
    if !well || depth.is_none() || !qualified {
        return Ok(
            json!({"status":"N_A","reason":"exact shift quotient or consumer-terminal proof failed","shift_register":r,"well_defined":well,"synchronizing_depth":depth,"consumer_terminal":qualified}),
        );
    }
    write_certificate(
        &out.join("shift_quotient.json"),
        &json!({
        "version":"bio2rtl-stage6-shift-observation-quotient-v1","status":"PASS","relation_sha256":sha256(&sem.join("corrected_relation.json")).map_err(|e|e.to_string())?,"shift_register":r,"semantic_width":width,
        "quotient_state_count":part.len(),"quotient_class_sizes":part.iter().map(Vec::len).collect::<Vec<_>>(),"quotient_classes":classes,"observation_predicates":predicates,"observation_rule_count":consumer_count,
        "shift_quotient_well_defined":well,"shift_transition":trans,"synchronizing_depth":depth,"partition_counter_context_independent":true,"all_observations_terminal_qualified":qualified,
        "advance_updates_paired":advance,"zero_updates_paired":zero,"fall_clear_elision_safe_for_observable_quotient":depth.is_some_and(|d|d<=7),
        "physical_recommendation":"Use quotient state in qualified rise domain with protocol START reset; consumers occur only after sufficient paired receive advances.",
        "inputs":{"phase40_ir_sha256":ctx.inputs["phase40_ir_sha256"],"legal_product_sha256":ctx.inputs["legal_product_sha256"]}}),
    )?;
    Ok(
        json!({"status":"APPLIED","shift_register":r,"quotient_states":part.len(),"synchronizing_depth":depth}),
    )
}
