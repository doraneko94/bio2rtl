//! Prove a natural register increments modulo its width or holds on the recovered phase edge.
use super::{Files, Map, Result, Value, int, items, name, names};
use serde_json::json;
const VERSION: &str = "bio2rtl-direct-state-recurrence-generic-v1";
pub(super) fn discover(f: &Files) -> Result<Value> {
    let arch = f.architecture.value()?;
    let q = f.quotient.value()?;
    let legal = f.legal.value()?;
    let rows: Vec<_> = items(&arch["physical_state"])
        .iter()
        .filter(|s| s["role"] == "direct_state" && s["proof"] == "phase_ir_natural_storage")
        .collect();
    let [r] = rows.as_slice() else {
        return Ok(
            json!({"version":VERSION,"status":"N_A","reason":format!("unique direct-state natural-storage candidate absent ({})",rows.len())}),
        );
    };
    let reg = name(&r["semantic_source"])?;
    let width = int(&r["bits"])?;
    let na = |reason: &str| json!({"version":VERSION,"status":"N_A","semantic_source":reg,"reason":reason});
    let dom = &r["natural_update_domain"];
    let phase = items(&dom["phase_edges"]);
    let asyncs = items(&dom["async_event_candidates"]);
    if phase.len() != 1 || asyncs.is_empty() {
        return Ok(na(
            "candidate is not single-phase plus asynchronous-reset state",
        ));
    }
    let Some(idx) = items(&q["tracked_registers"]).iter().position(|n| n == reg) else {
        return Ok(na("candidate absent from behavioral quotient"));
    };
    if q["varying_registers_in_merged_blocks"][reg]
        .as_i64()
        .unwrap_or(0)
        != 0
    {
        return Ok(na("candidate varies inside behavioral quotient classes"));
    }
    let reps = items(&q["classes"])
        .iter()
        .map(|c| Ok((int(&c["code"])?, int(&c["representative"][idx])?)))
        .collect::<Result<Map<_, _>>>()?;
    let columns = names(&legal["edge_tuple"])?;
    let col = |key: &str| {
        columns
            .iter()
            .position(|n| n == key)
            .ok_or_else(|| format!("missing edge column {key}"))
    };
    let (ec, cc, nc) = (col("event")?, col("class")?, col("next_class")?);
    let mask = if width >= 63 {
        i64::MAX
    } else {
        (1i64 << width) - 1
    };
    let mut ops = Map::new();
    let mut counterexamples = Vec::new();
    let (mut nphase, mut nreset) = (0usize, 0usize);
    for e in items(&legal["unique_edges"]) {
        let event = name(&e[ec])?;
        let a = reps.get(&int(&e[cc])?).ok_or("missing source class")?;
        let b = reps.get(&int(&e[nc])?).ok_or("missing destination class")?;
        if event == phase[0] {
            nphase += 1;
            let op = if b == a {
                "HOLD"
            } else if *b == a.wrapping_add(1) & mask {
                "INC_MOD"
            } else {
                if counterexamples.len() < 32 {
                    counterexamples.push(json!({"kind":"phase_recurrence","event":event,"cur":a,"next":b,"class":e[cc],"next_class":e[nc]}));
                }
                "OTHER"
            };
            *ops.entry(op).or_insert(0usize) += 1;
        } else if a != b
            && event
                .split('+')
                .any(|token| asyncs.iter().any(|s| s == token))
        {
            nreset += 1;
            *ops.entry("ASYNC_RESET").or_insert(0) += 1;
            if *b != 0 && counterexamples.len() < 32 {
                counterexamples
                    .push(json!({"kind":"async_nonzero","event":event,"cur":a,"next":b}));
            }
        }
    }
    if !ops.contains_key("INC_MOD") {
        counterexamples.push(json!({"kind":"no_increment_family"}));
    }
    if nreset == 0 {
        counterexamples.push(json!({"kind":"no_async_reset_change"}));
    }
    if !counterexamples.is_empty() {
        let mut r = na("modulo/reset recurrence not proven");
        counterexamples.truncate(32);
        r["counterexamples"] = json!(counterexamples);
        return Ok(r);
    }
    Ok(
        json!({"version":VERSION,"status":"PASS","semantic_source":reg,"width":width,"phase_event":phase[0],"async_reset_events":asyncs,"operation_counts":ops,"phase_rows":nphase,"async_reset_rows":nreset,
        "recurrence":{"phase_edge":"advance ? (state + 1) mod 2^width : state","async_events":"state := 0"},"advance_role":"ADVANCE_ON_PHASE_EDGE","counterexamples":[],
        "proof_scope":"EXACT BEHAVIORAL-QUOTIENT SOURCE VALUE + LEGAL-PRODUCT CLASS/NEXT-CLASS EDGES; NO PROTOCOL SIGNAL NAMES","inputs":{"architecture_ir_sha256":f.architecture.hash()?,
        "behavioral_quotient_sha256":f.quotient.hash()?,"legal_product_sha256":f.legal.hash()?}}),
    )
}
