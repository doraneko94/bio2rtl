//! Deployment at the initialized, enabled sample boundary.
use super::*;
use crate::word_updates::gpio::{functions, sampled};

pub(super) fn deploy(
    a: &Args,
    cfg: &crate::project::Project,
    out: &Path,
    image: &[u8],
    facts: functions::DeploymentCuts,
    provenance: &Value,
) -> Result<String> {
    if a.verify_events.is_some()
        || a.requirements.is_some()
        || a.device_db.is_some()
        || !a.hardware_record.is_empty()
    {
        return Err("UNSUPPORTED: event proofs, product qualification and attached hardware records require the event deployment path".into());
    }
    if !cfg.timing.quantum_sampled {
        return Err("sample-equivalent projects require [timing].quantum_sampled = true".into());
    }
    if cfg.ports.is_some() && !a.board.is_empty() {
        return Err("named ports use your pin constraint file; omit --board or omit the external port map to use the board profile".into());
    }
    if cfg.ports.is_some()
        || !a.board.is_empty()
        || cfg.timing.word_implementation == crate::timing::WordImplementation::Shared
    {
        sampled::profile(cfg)?;
    } else {
        sampled::portable_profile(cfg)?;
    }
    let period = cfg.timing.quantum_divider_raw.map(|q| q >> 16);
    for &b in &a.board {
        let hz = match b {
            board::Board::Ulx3s85 => 25_000_000,
            _ => 100_000_000,
        };
        if cfg.timing.bio_clock_hz.unwrap().get() != hz {
            return Err(
                format!("board oscillator is {hz} Hz; project reference clock differs").into(),
            );
        }
    }
    let (cuts, may_drive, always_drive) = facts;
    let reads = cuts.sample_mask();
    let configured = cfg.io.iter().fold(0, |bits, p| bits | (1u32 << p.gpio));
    let missing = (reads | may_drive) & !configured;
    if missing != 0 {
        return Err(format!("sampled GPIO absent from the project: mask {missing:#010x}").into());
    }
    let io: Vec<_> = cfg
        .io
        .iter()
        .map(|p| {
            let bit = 1u32 << p.gpio;
            let kind = if may_drive & bit == 0 {
                "direct_input"
            } else if always_drive & bit != 0 && reads & bit == 0 {
                "push_pull_output"
            } else {
                "bidirectional_gpio"
            };
            json!({"name":p.name,"bio_gpio":p.gpio,"electrical_kind":kind,"clock_source":false})
        })
        .collect();
    let mut timer = crate::word_updates::gpio::profile::Profile::start();
    let (mut rtl, schedule) = if cfg.timing.word_implementation
        == crate::timing::WordImplementation::Shared
    {
        let (rtl, schedule) =
            cuts.scheduled_rtl(period.expect("validated shared clock"), false, false)?;
        write_json(&out.join("schedule.json"), &schedule)?;
        (
            rtl,
            Some(
                json!({"path":"schedule.json","minimum_strobe_spacing":schedule["minimum_strobe_spacing"],"temporary_words":schedule["temporary_words"],"operators":schedule["operators"]}),
            ),
        )
    } else {
        let rtl = if cfg.timing.word_implementation == crate::timing::WordImplementation::Simplified
        {
            cuts.simplified_rtl(false)
        } else {
            cuts.rtl()
        };
        (rtl, None)
    };
    if let Some(ports) = &cfg.ports {
        rtl.push_str(&super::sample_clock::named_top(
            &cfg.name,
            ports,
            period.expect("validated named clock"),
        ));
    }
    fs::write(out.join("core.sv"), rtl)?;
    timer.mark("emit_sampled_rtl", cuts.nets.len());
    fs::write(out.join("program.bin"), image)?;
    let mut boards = Vec::new();
    let mut failed = false;
    for &b in &a.board {
        let mut stage = board::project(b, out, &io, true, period, a.run_tools)?;
        if let Some(bench) = &a.testbench {
            let sim = board::simulate(
                b,
                &out.join(text(&stage["directory"])?),
                bench,
                &a.verilator,
            )?;
            stage["simulation"] = sim["status"].clone();
            failed |= sim["status"] != "PASS";
            stage["simulation_evidence"] = sim;
        }
        stage["sample_period_clocks"] = period.into();
        stage["input_observation"] = json!({"synchronizer_stages":2,"sample_period_reference_edges":period,
            "scope":"The core accepts the previous second-stage value only at an enabled edge; an input between samples can be missed. Digital aperture and pad delays are uncharacterized."});
        failed |= stage["error"].is_string();
        boards.push(stage);
    }
    let report = json!({
        "schema":"bio2rtl-sample-deployment-v1","mode":cfg.mode.name(),"project":cfg.name,
        "firmware_sha256":crate::file_hash::sha256(&out.join("program.bin"))?,
        "portable_rtl":{"path":"core.sv","module":if cfg.ports.is_some(){&cfg.name}else{"bio_sampled"},"sha256":crate::file_hash::sha256(&out.join("core.sv"))?},
        "external_ports":cfg.ports,"sample_clock":if cfg.ports.is_some(){"Named FPGA ports; two input synchronizer stages, integer clock divider, first rising edge initializes the sampled core. Functional reset inputs pass through the synchronizers."}else{"clk; sampled_gpio is provided by the caller and consumed on sample_enable. Host snap and synchronization settings describe the source contract."},
        "word_implementation":cfg.timing.word_implementation, "word_schedule":schedule,
        "contract":if schedule.is_some() {"Restart cancels pending work and restores the initialized boundary. A strobe samples the input and publishes the preceding pad state. The next transfer commits before the next strobe. Strobes must respect minimum_strobe_spacing; pad values hold between strobes."}else{"At restart the core restores the initialized boundary. Each enabled rising clock samples one GPIO word, advances all live state and publishes the preceding pad data and direction. Disabled edges hold all three."},
        "settings": provenance, "machine_analysis":{"read_mask":reads,"possible_oe_mask":may_drive,"constant_driven_mask":always_drive,"bidirectional_mask":may_drive & (reads | !always_drive),"registered_transfer":cuts,"sample_sequence": "Decoded transfer between parked Quantum waits"}, "input_mask":reads,"may_drive_mask":may_drive,"io":io,"boards":boards,
        "source_timing_equivalence":"NOT_PROVED","startup_equivalence":"NOT_PROVED","hardware":"NOT_TESTED",
        "sample_induction":"NOT_RUN","tr1um":"Run bio2rtl build with the same listing and project; sampled_proof.json records the mapped proof scope."
    });
    write_json(&out.join("report.json"), &report)?;
    if failed {
        return Err("requested FPGA stage failed; see report.json and board stage logs".into());
    }
    Ok(format!(
        "Sample-level RTL: {}\nDeployment evidence: {}\n",
        out.join("core.sv").display(),
        out.join("report.json").display()
    ))
}
