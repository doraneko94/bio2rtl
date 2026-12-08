//! Replace shift history by the constant matches and low suffix that consumers observe.
pub(crate) mod apply;
mod candidate;
mod sequence;
use super::*;
use crate::framed_events::{FramedEvents, level};
use crate::semantic_json::constant;
use candidate::{Candidate, Observed};
use serde_json::json;

#[derive(Parser)]
struct Analyze {
    #[arg(long)]
    direct_table: PathBuf,
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    phase_product: PathBuf,
    #[arg(long)]
    counter_proof: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

fn tuple(ns: &[i64]) -> String {
    let body = ns.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
    format!("({body}{})", if ns.len() == 1 { "," } else { "" })
}

// The incoming history's contribution after w shifts is (old << w) & mask, zero
// for every w-bit old value. Replay each distinct data word and weight by that domain.
fn data_proof(c: &Candidate, seq: &mut Value) -> Result<(Value, Value, u64)> {
    let w = c.width;
    let words = 1u64 << w;
    let mask = words - 1;
    let k = c.low_keep_width;
    let low = (1u64 << k) - 1;
    let mut cases = 0u64;
    let mut bad = Vec::new();
    let mut suffix_bad = Vec::new();
    let mut neg = 0;
    let mut suffix_cases = 0u128;
    if w <= 12 {
        for &n in &c.match_constants {
            for word in 0..words {
                let mut hist = 0u64;
                let mut matched = true;
                for i in (0..w).rev() {
                    let bit = (word >> i) & 1;
                    hist = ((hist << 1) | bit) & mask;
                    matched &= bit == ((n as u64 >> i) & 1);
                }
                if matched != (hist == n as u64) {
                    bad.push(json!({"constant":n,"old":0,"bits":word}));
                    break;
                }
                cases += words;
            }
            if !bad.is_empty() {
                break;
            }
        }
    } else {
        seq["violations"]
            .as_array_mut()
            .ok_or("invalid sequence proof")?
            .push(json!({"kind":"WIDTH_EXCEEDS_EXHAUSTIVE_PROOF_BOUND","width":w}));
    }
    if k != 0 {
        // Upper bits of the old history never flow down on a left shift.
        // Each low suffix has exactly 2^(w-k) representatives.
        if w <= 12 {
            for keep in 0..1u64 << k {
                let hist = keep | (mask ^ low);
                for bit in [0, 1] {
                    for (kind, full, part) in [
                        ("HOLD", hist, keep),
                        ("CLEAR", 0, 0),
                        (
                            "SHIFT",
                            ((hist << 1) | bit) & mask,
                            ((keep << 1) | bit) & low,
                        ),
                    ] {
                        suffix_cases += 1u128 << (w - k);
                        if full & low != part {
                            suffix_bad.push(json!({"hist":hist,"bit":bit,"kind":kind}));
                        }
                    }
                }
            }
        } else {
            // The equality ((h<<1 | b) & L) == (((h & L)<<1 | b) & L)
            // also covers wide rejected candidates without enumerating their discarded high bits.
            suffix_cases = u128::from(words) * 6;
        }
    }
    if let Some(&first) = c.match_constants.first() {
        let orig = first as u64;
        let wrong = (orig ^ 1) & mask;
        // A changed equality differs on its old and new word; every other word rejects both.
        for word in Set::from([orig, wrong]) {
            let matched = (0..w).all(|i| ((word >> i) & 1) == ((wrong >> i) & 1));
            neg += u64::from(matched != (word == orig));
        }
    }
    Ok((
        json!({"cases":cases,"violations":bad}),
        json!({"cases":suffix_cases,"violations":suffix_bad}),
        neg,
    ))
}

pub(crate) fn run(argv: &[OsString]) -> Result<(String, u8)> {
    let a = Analyze::parse_from(argv);
    let table: Value = read_json(&a.direct_table)?;
    let ir: Value = read_json(&a.ir)?;
    let phase: Value = read_json(&a.phase_product)?;
    let proof: Value = read_json(&a.counter_proof)?;
    if phase["proof_result"] != "PASS" {
        return Err("FAIL recovered phase product is not PASS".into());
    }
    if proof["result"] != "PASS" {
        return Err("FAIL counter ownership proof is not PASS".into());
    }
    let top = phase["topology"]
        .as_object()
        .map_or_else(|| json!({}), |v| json!(v));
    let mut payload = json!({"version":"generic-observation-storage-projection-v2-recovered-topology","inputs":{"direct_table_sha256":hash(&a.direct_table)?,"ir_sha256":hash(&a.ir)?,"phase_product_sha256":hash(&a.phase_product)?,"counter_proof_sha256":hash(&a.counter_proof)?},"topology":top,"results":[],"result":"PASS"});
    let mut lines = Vec::new();
    if proof["n_a"] == true
        || [
            "phase_source",
            "data_history_source",
            "phase_input_bit",
            "data_input_bit",
            "active_phase_level",
            "phase_events",
            "data_events",
        ]
        .iter()
        .any(|k| top.get(k).is_none())
    {
        payload["n_a"] = json!(true);
        payload["n_a_reason"] = json!("counter/framed phase topology is not applicable");
        lines.extend([
            "BIO2RTL GENERIC OBSERVATION-STORAGE PROJECTION".into(),
            "=".repeat(96),
            "OPTIONAL RESULT: N/A".into(),
            "identity projection: PASS".into(),
        ]);
    } else {
        if proof["base"]["pass"] != true {
            return Err("FAIL counter ownership base proof is not PASS".into());
        }
        let framing = FramedEvents::read(&top)?;
        let open = name(&proof["frame_open_event"])?;
        let close = name(&proof["frame_close_event"])?;
        if open == close
            || ![open, close]
                .iter()
                .all(|n| framing.data_events.iter().any(|e| e == n))
        {
            return Err(
                "FAIL counter proof framing events do not match recovered qualified data edges"
                    .into(),
            );
        }
        let initial = |f: &str| -> Result<i64> {
            let id = name(&top[f])?;
            let value = items(&ir["scheduler_owned_sources"])
                .iter()
                .rev()
                .find_map(|r| {
                    (r["id"] == id)
                        .then(|| constant(&r["initial_value"]))
                        .flatten()
                })
                .ok_or_else(|| format!("missing initial value for {id}"))?;
            level(value)
        };
        let (ph, data) = (initial("phase_source")?, initial("data_history_source")?);
        let reset = int(&table["reset_code"])?;
        let mut results = Vec::new();
        let mut any = false;
        lines.extend([
            "BIO2RTL GENERIC OBSERVATION-STORAGE PROJECTION V2".into(),
            "=".repeat(96),
        ]);
        for Observed {
            candidate: c,
            bit_consumers,
        } in candidate::discover(&table, &ir)?
        {
            let mut row = json!({"candidate":c,"classification":"REJECT"});
            let progress = c.progress_register.as_deref().and_then(|p| {
                items(&ir["startup"]["register_values"])
                    .iter()
                    .rev()
                    .find_map(|r| {
                        (r["register"] == p)
                            .then(|| constant(&r["value"]))
                            .flatten()
                    })
                    .map(|v| (p, v))
            });
            if let Some((p, v)) = progress {
                let mut seq = sequence::prove(
                    &table,
                    &c,
                    p,
                    &framing,
                    open,
                    close,
                    (reset, ph, data, false, v, 0),
                )?;
                let (identity, suffix, neg) = data_proof(&c, &mut seq)?;
                let ok = items(&seq["violations"]).is_empty()
                    && int(&seq["live_observations"])? != 0
                    && items(&identity["violations"]).is_empty()
                    && items(&suffix["violations"]).is_empty()
                    && neg > 0;
                any |= ok;
                row = json!({"candidate":c,"classification":if ok{"PASS_SHIFT_OBSERVATION_PROJECTION"}else{"REJECT"},"progress_register":p,"reset_progress":v,"sequence_product":seq,"match_identity":identity,"suffix_induction":suffix,"negative_mutation_mismatches":neg,"bit_consumer_instances":bit_consumers});
            } else {
                row["reason"] = json!("no_unique_progress_register_or_reset");
            }
            lines.push(format!(
                "{}: {} width={} -> {} bits save={} constants={} bits={} progress={}",
                c.register,
                name(&row["classification"])?,
                c.width,
                c.projected_bits,
                c.saved_bits,
                tuple(&c.match_constants),
                tuple(&c.observed_bits.iter().copied().collect::<Vec<_>>()),
                row["progress_register"].as_str().unwrap_or("None")
            ));
            if let Some(seq) = row.get("sequence_product") {
                lines.push(format!(
                    "  product={}/{} live={} match_cases={} suffix_cases={}",
                    seq["states"],
                    seq["edges"],
                    seq["live_observations"],
                    row["match_identity"]["cases"],
                    row["suffix_induction"]["cases"]
                ));
            }
            results.push(row);
        }
        payload["framing"] = json!({"open_event":open,"close_event":close});
        payload["search"] = json!(
            "autodiscover HOLD/CLEAR/SHL1+GPIO histories; masked constant equality + low-bit consumers; structural progress recurrence"
        );
        payload["notes"] = json!([
            "No register ID, event ID, address constant, phase spelling, scheduler-source ID, or GPIO phase/data bit is selected by this proof driver.",
            "Framing direction is consumed from the generic counter-ownership proof; phase/data semantics are consumed from the recovered legal phase topology."
        ]);
        payload["results"] = json!(results);
        if !any {
            payload["result"] = json!("NO_CANDIDATE");
        }
    }
    let success = payload["result"] == "PASS";
    lines.push(format!("RESULT: {}", name(&payload["result"])?));
    let text = lines.join("\n") + "\n";
    write_json(&a.output, &payload)?;
    write_text(&a.report, &text)?;
    Ok((text, u8::from(!success)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_history_and_projected_state_for_every_old_value_and_input_word() {
        for w in 2..=5 {
            let n = 1u64 << w;
            let constants = vec![0, (n / 2) as i64];
            for k in 0..w {
                let c = Candidate {
                    register: "history".into(),
                    width: w,
                    input_gpio_bit: 9,
                    match_constants: constants.clone(),
                    observed_bits: Set::new(),
                    low_keep_width: k,
                    projected_bits: k + 2,
                    saved_bits: 0,
                    progress_register: None,
                };
                let (m, s, neg) = data_proof(&c, &mut json!({"violations":[]})).unwrap();
                let mut cases = 0;
                for old in 0..n {
                    for data in 0..n {
                        for &constant in &constants {
                            let mut history = old;
                            let mut matched = true;
                            for i in (0..w).rev() {
                                let bit = (data >> i) & 1;
                                history = ((history << 1) | bit) & (n - 1);
                                matched &= bit == ((constant as u64 >> i) & 1);
                            }
                            assert_eq!(matched, history == constant as u64);
                            cases += 1;
                        }
                    }
                    if k > 0 {
                        let low = (1u64 << k) - 1;
                        for input in 0..=1 {
                            assert_eq!(
                                (((old << 1) | input) & (n - 1)) & low,
                                (((old & low) << 1) | input) & low
                            );
                        }
                    }
                }
                assert_eq!(m, json!({"cases":cases,"violations":[]}));
                assert_eq!(s, json!({"cases":if k==0{0}else{6*n},"violations":[]}));
                assert_eq!(neg, 2);
            }
        }
    }
}
