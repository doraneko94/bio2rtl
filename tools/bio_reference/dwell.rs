//! Tight common High/Low dwell after a separately fixed boot interval.
//! Larger D admits a subset of inputs and only extends output deadlines.
use super::{Args, Bridge, Contract, Result, prove};
use bio2rtl::file_hash::sha256;
use serde_json::{Value, json};
use std::{
    fmt::Write,
    fs,
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn derive(
    args: &Args,
    original: &Contract,
    mapped: &Value,
    anchor: &Value,
    bridge: &mut Bridge,
    initial: usize,
) -> Result<Value> {
    let upper = original.minimum_low_half_cycles;
    if original.minimum_high_half_cycles != upper || anchor["post_initialization_events"] != "PASS"
    {
        return Ok(
            json!({"status":"UNSUPPORTED","reason":"Requires an established steady-state upper bound with equal High and Low holds."}),
        );
    }
    // The exported cell model has settled before the shortest possible grid
    // interval. Its state sequence is invariant under all longer holds.
    if mapped["status"] != "PASS"
        || mapped["max_observed_offset_ps_in_cell_model"]
            .as_u64()
            .is_none_or(|ps| ps >= 500_000)
    {
        return Ok(
            json!({"status":"UNSUPPORTED","reason":"The mapped cell model did not settle inside one half-clock on all reachable boundaries."}),
        );
    }
    let boot = original.minimum_initial_low_half_cycles.unwrap_or(upper);
    let mut query = original.clone();
    query.minimum_initial_low_half_cycles = Some(boot);
    let mut high = upper;
    let mut low = 0;
    let mut best = anchor.clone();
    let mut failure = Value::Null;
    let mut probes = vec![json!({"half_cycles":upper,"status":"PASS"})];
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        query.minimum_high_half_cycles = mid;
        query.minimum_low_half_cycles = mid;
        let proof = prove(&query, bridge, initial)?;
        let status = proof["post_initialization_events"]
            .as_str()
            .ok_or("missing probe result")?;
        probes.push(json!({"half_cycles":mid,"status":status}));
        match status {
            "PASS" => {
                high = mid;
                best = proof;
            }
            "FAIL" => {
                low = mid;
                failure = proof["counterexample"].clone();
            }
            other => return Err(format!("inconclusive dwell proof at {mid}: {other}").into()),
        }
    }
    let failing_replay = if low == 0 {
        Value::Null
    } else {
        replay(args, original, &failure, bridge, initial, "adjacent")?
    };
    let mut prefix = vec![json!({"external":0,"half_cycles":boot})];
    let mut phase = 0;
    let mut target = original.initial_value;
    for i in 0..original
        .rising_values
        .len()
        .checked_mul(2)
        .ok_or("phase count overflow")?
    {
        prefix.push(json!({"external":1u32 << original.input_gpio,"half_cycles":high.checked_add(i % 2).ok_or("dwell overflow")?}));
        prefix.push(json!({"external":0,"half_cycles":high.checked_add((i+1) % 2).ok_or("dwell overflow")?}));
        target = original.rising_values[phase];
        phase = if phase + 1 == original.rising_values.len() {
            original.repeat_from
        } else {
            phase + 1
        };
    }
    let admitted = json!({"input_prefix":prefix,"oe":original.driven_gpio_mask,"value":target});
    let admitted_replay = replay(args, original, &admitted, bridge, initial, "admitted")?;
    let mut late_replay = Value::Null;
    if let Some(wait) = failure["subsequent_low_hold"]["target_seen_after_half_cycles"].as_u64() {
        let mut extended = failure.clone();
        extended["input_prefix"]
            .as_array_mut()
            .ok_or("missing failing prefix")?
            .push(json!({"external":0,"half_cycles":wait}));
        extended["value"] = failure["target"].clone();
        late_replay = replay(args, original, &extended, bridge, initial, "late")?;
    }
    let ps = u64::try_from(high)?
        .checked_mul(500_000)
        .ok_or("dwell overflow")?;
    Ok(json!({
        "status":"PASS",
        "criterion":"Smallest common post-start High and Low on the 500,000 ps digital grid with output settled by the earliest permitted next edge.",
        "proof_basis":bio2rtl::timing::oracle::PROJECTED_PROOF,
        "full_rtl_projection_proof":"NOT_PROVED",
        "initial_low_half_cycles":boot,
        "minimum_half_cycles":high,
        "minimum_ps":ps,
        "minimum_like_polarity_edge_interval_ps":ps.checked_mul(2).ok_or("period overflow")?,
        "maximum_output_response_half_cycles":best["maximum_output_response_half_cycles"],
        "reachable_boundaries":best["reachable_boundaries"],
        "startup_difference":best["startup_difference"],
        "mapped_max_observed_offset_ps":mapped["max_observed_offset_ps_in_cell_model"],
        "probes":probes,
        "adjacent_failing_half_cycles":if low==0 {None} else {Some(low)},
        "adjacent_counterexample":failure,
        "continuous_rtl_replay":failing_replay,
        "admitted_continuous_replay":admitted_replay,
        "late_target_continuous_replay":late_replay,
        "unique_official_transitions_across_probes":bridge.transitions(),
        "excluded":"Non-grid phases, shorter initial Low, extra external ports or host traffic, independent asymmetric High and Low bounds, and physical timing."
    }))
}

fn replay(
    args: &Args,
    contract: &Contract,
    witness: &Value,
    bridge: &mut Bridge,
    initial: usize,
    name: &str,
) -> Result<Value> {
    let segments = witness["input_prefix"]
        .as_array()
        .ok_or("no adjacent witness")?;
    let mut text = String::new();
    let mut expected = Vec::new();
    let mask = contract.observed_gpio_mask;
    let mut specified = vec![(contract.driven_gpio_mask, contract.initial_value)];
    let mut phase = 0;
    let mut previous = 0;
    let mut state = initial;
    for s in segments {
        let ext = u32::try_from(s["external"].as_u64().ok_or("invalid external input")?)?;
        let n = s["half_cycles"].as_u64().ok_or("missing witness length")?;
        if (ext & !previous) & (1 << contract.input_gpio) != 0 {
            let sample = (contract.driven_gpio_mask, contract.rising_values[phase]);
            if specified.last() != Some(&sample) {
                specified.push(sample);
            }
            phase = if phase + 1 == contract.rising_values.len() {
                contract.repeat_from
            } else {
                phase + 1
            };
        }
        previous = ext;
        writeln!(text, "{ext} {n}")?;
        for _ in 0..n {
            let sample = bridge.step(state, ext)?;
            state = sample.id;
            expected.push((sample.oe, sample.oe & sample.data));
        }
    }
    let rle = args.scratch.join(format!("{name}-witness.rle"));
    fs::write(&rle, text)?;
    let cmd = Command::new(&args.bridge)
        .arg(&args.firmware)
        .arg("event-witness")
        .arg(
            contract
                .gpio_sync_bypass_mask
                .map_or_else(|| "default".into(), |mask| mask.to_string()),
        )
        .stdin(Stdio::from(fs::File::open(&rle)?))
        .output()?;
    let log = args.scratch.join(format!("{name}-continuous.log"));
    fs::write(&log, &cmd.stdout)?;
    if !cmd.status.success() {
        return Err(format!(
            "continuous RTL witness failed: {}",
            String::from_utf8_lossy(&cmd.stderr)
        )
        .into());
    }
    let mut pins = String::new();
    let mut checked = 0;
    let mut final_count = None;
    for line in std::str::from_utf8(&cmd.stdout)?.lines() {
        if let Some(s) = line.strip_prefix("WITNESS ") {
            let (oe, v) = s.split_once(' ').ok_or("invalid continuous pad sample")?;
            let oe = oe.parse::<u32>()?;
            let pad = (oe, oe & v.parse::<u32>()?);
            if expected.get(checked) != Some(&pad) {
                return Err(format!(
                    "continuous official RTL differs at half-clock {}",
                    checked + 1
                )
                .into());
            }
            writeln!(pins, "{} {}", pad.0, pad.1)?;
            checked += 1;
        } else if let Some(s) = line.strip_prefix("REPLAY ") {
            final_count = Some(s.parse::<usize>()?);
        }
    }
    let (oe, v) = *expected.last().ok_or("empty counterexample")?;
    let boot = contract
        .minimum_initial_low_half_cycles
        .unwrap_or(contract.minimum_low_half_cycles);
    let mut observed = Vec::new();
    for &(oe, v) in expected
        .get(boot.checked_sub(1).ok_or("empty boot interval")?..)
        .ok_or("witness ends before boot")?
    {
        let event = (oe & mask, v & mask);
        if observed.last() != Some(&event) {
            observed.push(event);
        }
    }
    if checked != expected.len()
        || final_count != Some(checked)
        || witness["oe"] != (oe & mask)
        || witness["value"] != (v & mask)
    {
        return Err("continuous RTL did not reproduce the full adjacent witness".into());
    }
    let pin_path = args.scratch.join(format!("{name}-continuous.pins"));
    fs::write(&pin_path, pins)?;
    Ok(
        json!({"status":"PASS","half_cycles":checked,"stimulus_sha256":sha256(&rle)?,"trace_sha256":sha256(&pin_path)?,"event_order_and_values":{"equal_on_this_prefix":specified==observed,"specified_oe_driven_pairs":specified,"observed_oe_driven_pairs":observed},"final_oe":oe & mask,"final_driven_value":v & mask,"scope":"Finite replay on continuous official RTL, with no restore or omitted state. All pad enables and all driven bits checked after every half-clock."}),
    )
}

pub(super) fn check_baseline(file: &Path, contract: &Path, report: &Value) -> Result<()> {
    let reference: Value = serde_json::from_slice(&fs::read(file)?)?;
    let hash = sha256(contract)?;
    let c = reference["cases"]
        .as_array()
        .ok_or("invalid dwell baseline")?
        .iter()
        .find(|x| x["firmware_sha256"] == report["firmware_sha256"] && x["contract_sha256"] == hash)
        .ok_or("untracked dwell firmware/contract")?;
    let r = &report["derived_common_dwell"];
    if r["status"] != "PASS"
        || c["startup_verdict"] != report["status"]
        || c["mapped_sha256"] != report["mapped"]["structural_v_sha256"]
        || [
            "minimum_half_cycles",
            "maximum_output_response_half_cycles",
            "adjacent_failing_half_cycles",
        ]
        .iter()
        .any(|k| c[k] != r[k])
        || [
            "admitted_continuous_replay",
            "continuous_rtl_replay",
            "late_target_continuous_replay",
        ]
        .iter()
        .any(|&k| c["proof"][k]["event_order_and_values"] != r[k]["event_order_and_values"])
        || c["witness_trace_sha256"] != r["continuous_rtl_replay"]["trace_sha256"]
        || c["admitted_trace_sha256"] != r["admitted_continuous_replay"]["trace_sha256"]
    {
        return Err("dwell regression: startup verdict, derived width, latency, mapped circuit or replayed witness differs".into());
    }
    Ok(())
}

pub(super) fn describe(r: &Value) -> String {
    if r["status"] != "PASS" {
        return format!(
            "\n\nPost-initialization width analysis {}. {}\n",
            r["status"], r["reason"]
        );
    }
    format!(
        "\n\nWith an initial Low of at least {} half-clocks, each subsequent High and Low must last at least {} half-clocks ({} ps) for this symmetric contract. Successive rising edges may be as close as {} ps. The maximum observed output response in the proved domain is {} half-clocks. The digital proof uses both half-clock phases. Physical timing remains uncharacterized.\n",
        r["initial_low_half_cycles"],
        r["minimum_half_cycles"],
        r["minimum_ps"],
        r["minimum_like_polarity_edge_interval_ps"],
        r["maximum_output_response_half_cycles"]
    )
}
