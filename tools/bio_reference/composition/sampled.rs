//! Compose a single sampled data region and a single real x20 write with the
//! official clock-divider and clock-gate model. Time is measured in ACLK edges.
use super::*;

pub(super) struct Budget {
    order: Vec<u32>,
    elapsed: u64,
    deadline: u64,
    wait_write: u64,
    report: Value,
}

pub(super) fn budget(
    a: &Args,
    proof: &Proof,
    sites: &BTreeMap<u32, Site>,
    edges: &Edges,
) -> Result<Budget> {
    let sampled = read(&a.published.join("sampled_proof.json"))?;
    let period = sampled["period_clocks"].as_u64().ok_or("missing period")?;
    let wait = u32::try_from(sampled["wait_pc"].as_u64().ok_or("missing barrier")?)?;
    let pc = u32::try_from(sampled["sample_pc"].as_u64().ok_or("missing sample")?)?;
    // All paths from the sample must return to the barrier. Keep the timing of
    // each branch coupled to its own successor when computing the upper bound.
    if edges
        .iter()
        .any(|(from, targets)| *from != wait && targets.contains(&pc))
    {
        return Err("possible sample without a Quantum barrier".into());
    }
    let mut order = Vec::new();
    visit(
        pc,
        &BTreeSet::from([wait]),
        edges,
        &mut order,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )?;
    let mut remaining = BTreeMap::from([(wait, 0u64)]);
    let mut earliest = remaining.clone();
    let mut branches = Vec::new();
    // Finish at the wait. Count its full instruction at the start, a
    // conservative bound on the first edge released from the parked state.
    for &at in order.iter().chain(std::iter::once(&wait)) {
        let site = sites.get(&at).ok_or("missing sampled instruction")?;
        let exits = proof.edges.get(&at).ok_or("missing sampled exits")?;
        let mut longest = None;
        let mut shortest = u64::MAX;
        for e in exits {
            if e.clocks == 0
                || e.write_clocks.len() != usize::from(site.rd != 0)
                || e.write_clocks.iter().any(|t| *t >= e.clocks)
                || (site.rd == 20 && at != wait)
            {
                return Err("ambiguous wait or retirement strobe".into());
            }
            let clocks = remaining
                .get(&e.to)
                .ok_or("path misses the next wait")?
                .checked_add(e.clocks as u64)
                .ok_or("timing overflow")?;
            let short = earliest[&e.to]
                .checked_add(e.clocks as u64)
                .ok_or("timing overflow")?;
            shortest = shortest.min(short);
            if exits.len() > 1 {
                branches.push(json!({"pc":at,"successor":e.to,"advancing_edges":e.clocks,
                    "minimum_edges_from_branch_to_wait":short,"maximum_edges_from_branch_to_wait":clocks}));
            }
            longest = Some(longest.unwrap_or(0).max(clocks));
        }
        remaining.insert(at, longest.ok_or("missing exit")?);
        earliest.insert(at, shortest);
    }
    let elapsed = remaining[&wait];
    let wait_write = proof.edges[&wait]
        .iter()
        .map(|e| e.write_clocks[0])
        .max()
        .ok_or("no wait write")? as u64;
    // The official gate uses the previous tick. Leave an entire edge for
    // publication and the gate's transparent-low enable before the next tick.
    let deadline = 1 + elapsed + wait_write;

    let hardware_spacing = sampled["shared"]["clocks"]
        .as_u64()
        .map(|n| n + 2)
        .unwrap_or(1);
    let minimum = hardware_spacing.max(deadline + 1);
    let report = json!({"period":period,"program_sha256":sha256(&a.firmware)?,
        "cpu_proof_sha256":sha256(&a.cpu.join("result.json"))?,
        "cpu_back_at_wait_by":deadline,"branch_suffixes":branches,"advancing_loop_edges_range":[earliest[&wait],elapsed],"safe_cpu_period":deadline+1,"hardware_minimum_spacing":hardware_spacing,
        "sufficient_steady_period":minimum,"deadline_met":period>=minimum,
        "scope":"Bound from registered-bus successor clocks. Boot entry, snapped pins and mapped logic are separate obligations."});
    fs::write(
        a.output.join("deadline.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    if period < minimum {
        return Err(format!("UNSUPPORTED: CPU returns by edge {deadline}; hardware spacing {hardware_spacing}; need Q >= {minimum} under the proved bounds, configured {period}").into());
    }
    Ok(Budget {
        order,
        elapsed,
        deadline,
        wait_write,
        report,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish(
    a: &Args,
    proof: &Proof,
    sites: &BTreeMap<u32, Site>,
    reads: &BTreeSet<u32>,
    edges: &Edges,
    gpio_rules: &Path,
    load: &Value,
    budget: Budget,
) -> Result<()> {
    let sampled = read(&a.published.join("sampled_proof.json"))?;
    let period = sampled["period_clocks"]
        .as_u64()
        .ok_or("unspecified period")?;
    let pc = u32::try_from(sampled["sample_pc"].as_u64().ok_or("missing sample")?)?;
    let wait = u32::try_from(sampled["wait_pc"].as_u64().ok_or("missing barrier")?)?;
    let cone = read(&a.peripherals.join("snap/result.json"))?;
    if cone["period"] != period {
        return Err("snap evidence belongs to a different Quantum period".into());
    }
    let gpr = read(&a.peripherals.join("gpio-writes/result.json"))?;
    if !sampled["shared"].is_null() && !a.portable_pins {
        return Err("shared refinement requires the binding and pad checker".into());
    }
    let pin_path = if a.portable_pins {
        portable::prove(a, &sampled, pc, period)?
    } else {
        a.pin_proof.clone().ok_or("missing physical pin proof")?
    };
    let pins = read(&pin_path)?;
    let map = a.published.join("sampled_logic/map");
    let mapped_hash = sha256(&map.join("mapped.v"))?;
    if proof.evidence["parked_bank"]["status"] != "PASS"
        || cone["status"] != "PASS"
        || cone["nonstall_or_delayed_quantum_gate"] != "PASS"
        || gpr["gpr_write_and_hold"] != "PASS"
        || gpr["status"] != "PASS"
        || sha256(gpio_rules)? != sha256(&a.peripherals.join("gpio-writes/rules.v"))?
        || pins["status"] != "PASS"
        || sampled["transfer_sha256"] != sha256(&a.published.join("gpio_transfers/transfers.v"))?
        || sampled["primitive_sha256"] != pins["primitive_sha256"]
        || sampled["firmware_sha256"] != sha256(&a.firmware)?
        || pins["primitive_sha256"] != sha256(&map.join("primitive.json"))?
        || pins["mapped_sha256"] != mapped_hash
        || sampled["mapped_verilog_sha256"] != mapped_hash
        || sampled["status"] != "PASS"
        || sampled["physical_verilog_sha256"] != sha256(&a.physical)?
        || reads != &BTreeSet::from([pc])
        || edges.get(&wait) != Some(&BTreeSet::from([pc]))
        || !sites
            .get(&wait)
            .is_some_and(|s| s.rd == 20 && bio2rtl::disassembly::is_quantum_write(s.word, 4))
    {
        return Err("incompatible sampled CPU, physical pin or clock proof".into());
    }
    let Budget {
        order,
        elapsed,
        deadline,
        wait_write,
        report: budget,
    } = budget;
    let mut result = json!({"status":"PASS","levels":{"L1":"PASS","L2":"PASS","L3":"PASS","L4":"UNKNOWN"},"mode":"timing-equivalent","period":period,"loop_pc_count":order.len()+1,"advancing_loop_clocks_upper_bound":elapsed,"back_at_wait_by_aclk_after_tick":deadline,"initial_relation":{"phase":"Immediately before a common Quantum capture, the active core is parked on the sole x20 strobe in its proved cutpoint path, its mask/GPR and staged/published pad words agree with the dedicated circuit, and its two synchronized samples agree. The byte-enable registered instruction RAM contains the verified image. Other cores quiet, core enabled, bank selected, reset and test overrides inactive, inversions off, input/output snap both select this core. Reachability from a particular boot needs separate evidence.","live":sampled["live"],"boot_values":sampled["seed"]},"induction":"The snapped input remains fixed through the only subsequent operand read. The releasing CPU edge occurs one ACLK after the tick. The closed instruction path executes exactly once, establishes its next image-derived words and pad bank and reaches the next x20 before the following tick. Parked RAM is closed under either dead-response parity, with no register or pad side effects. The next capture publishes the previous bank. Holding clock and configuration active repeats the relation for arbitrary input and any number of periods.","cpu_proof_sha256":sha256(&a.cpu.join("result.json"))?,"pin_proof_sha256":sha256(&pin_path)?,"physical_sha256":sha256(&a.physical)?,"program_sha256":sha256(&a.firmware)?,"load":load["layout"],"cells":sampled["total_cells"],"area_um2":sampled["area_um2"],"physical_timing":"NOT_TESTED"});
    result["deadline"] = budget;
    if !sampled["shared"].is_null() {
        result["shared_binding"] = pins["binding"].clone();
        result["shared_proof_inputs"] = json!({"schedule_sha256":sha256(&a.published.join("schedule.json"))?,
            "cut_reference_sha256":sampled["shared"]["reference_sha256"],"word_contract_sha256":sha256(&a.output.join("word_contract.v"))?,
            "pin_contract_sha256":pins["reference_sha256"],"mapped_verilog_sha256":mapped_hash,
            "snap_proof_sha256":sha256(&a.peripherals.join("snap/result.json"))?,
            "gpio_write_proof_sha256":sha256(&a.peripherals.join("gpio-writes/result.json"))?});

        result["commit_after_accept"] = json!(
            sampled["shared"]["clocks"]
                .as_u64()
                .ok_or("missing stages")?
                + 1
        );
    }
    if sampled["sampled_divider_restart"] == true {
        if cone["restart_pulse_sequence"] != "PASS" {
            return Err(
                "divider-restart deployment needs the peripheral reset-prefix proof".into(),
            );
        }
        let solver = if a.yosys.components().count() > 1 {
            a.yosys.canonicalize()?
        } else {
            a.yosys.clone()
        };
        let reset = reset::prove(&a.cpu, &a.output, &solver, proof)?;
        let mut prefix = Vec::new();
        if wait != 0 {
            visit(
                0,
                &BTreeSet::from([wait]),
                edges,
                &mut prefix,
                &mut BTreeSet::new(),
                &mut BTreeSet::new(),
            )?;
        }
        let mut clocks = BTreeMap::from([(wait, wait_write)]);
        for at in prefix {
            let worst = proof.edges[&at]
                .iter()
                .map(|edge| {
                    clocks
                        .get(&edge.to)
                        .ok_or("boot path misses first wait")?
                        .checked_add(edge.clocks as u64)
                        .ok_or("boot deadline overflow")
                })
                .collect::<std::result::Result<Vec<_>, _>>()?
                .into_iter()
                .max()
                .ok_or("empty boot path")?;
            clocks.insert(at, worst);
        }
        let latest_entry = (period + 2)
            .checked_sub(clocks[&0])
            .ok_or("boot prefix cannot be guaranteed to park before the first functional snap")?;
        result["startup"] = json!({
            "reset_to_pc_zero":reset,"pc_zero_to_first_park_advancing_clocks_upper_bound":clocks[&0],
            "latest_pc_zero_entry_after_divider_restart":latest_entry,
            "reset_live_projection":{"live_slots":sampled["live"],"constant_after_prefix":sampled["seed"],"staged_data_oe":[sampled["seed"][16],sampled["seed"][17]],"published_before_first_functional_snap":[0,0],"other_gprs":"unconstrained at prefix entry","first_input":"arbitrary second synchronizer stage at the functional snap"},
            "early_empty_snap_after_restart":2,"first_processing_snap_after_restart":period+3,
            "entry_contract":"R is the last effective divider reset edge. Stable integer divisor and snapped core-zero I/O. Published DATA and OE initially zero. Both staging banks must still be zero at R+2. At PC zero the pad staging and mask must have reset values; live GPRs are derived from the decoded boot transfer with arbitrary incoming register values. The loaded core runs from the proved PC-zero cutpoint without intervening stalls until the sole explicit wait, before R+Q+3. No other core or host pad writer. Two synchronized samples at the first functional snap come from the same pins.",
            "conditional_prefix":"PASS","arbitrary_host_boot":"NOT_PROVED","L4":"UNKNOWN"});
    }
    result["io_schedule"] =
        bio2rtl::timing::io_schedule(Some(period), sampled["reference_clock_hz"].as_u64());
    result["portable_rtl_sha256"] = json!(sha256(&map.join("source.v"))?);
    result["pin_checker"] = json!(if a.portable_pins {
        "decoded transfers and independent pad scheduler"
    } else {
        "external pin contract"
    });
    // A parked core can be part-way through the wait instruction. Keep
    // retirement offsets relative to the first GPIO instruction cutpoint.
    let mut arrivals = BTreeMap::from([(pc, (0usize, 0usize))]);
    let mut strobes = Vec::new();
    for at in order.iter().rev() {
        let (first, last) = arrivals[at];
        for e in &proof.edges[at] {
            let next = (first + e.clocks, last + e.clocks);
            let span = arrivals.entry(e.to).or_insert(next);
            span.0 = span.0.min(next.0);
            span.1 = span.1.max(next.1);
            for offset in &e.write_clocks {
                strobes.push(
                    json!({"pc":at,"successor_pc":e.to,"destination_register":sites[at].rd,
                    "min_aclk":first + offset,"max_aclk":last + offset}),
                );
            }
        }
    }
    result["register_write_strobes"] = json!({"origin":"Entry to the proved GPIO instruction cutpoint after release. Branch-specific exit delays, measured in advancing ACLK edges; extrema may overapproximate feasible data paths.","edges":strobes});
    fs::write(
        a.output.join("result.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    Ok(())
}
