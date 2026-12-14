//! Closed-orbit specialization for an autonomous, single-core GPIO pulse source.
mod gates;
mod orbit;
mod verify;
use crate::{
    disassembly::image_from_listing,
    project::{self, Project},
    timing::Mode,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
pub(crate) use verify::replay;
type Error = Box<dyn std::error::Error>;
type Result<T> = std::result::Result<T, Error>;

pub(crate) fn profile(cfg: &Project) -> std::result::Result<(), String> {
    if cfg.mode == Mode::EventEquivalent {
        if cfg.timing.autonomous_pwm.is_some() {
            return Err("an autonomous PWM contract needs a clocked mode".into());
        }
        return Ok(());
    }
    let Some(pwm) = cfg.timing.autonomous_pwm.as_ref() else {
        return cfg.mode.require_event_backend();
    };
    if !pwm.preserve_start_phase
        || cfg.physical_support
        || cfg.io.len() != 1
        || cfg.io[0].support != "auto"
        || cfg.mode != Mode::TimingEquivalent
        || cfg.timing.bio_clock_hz.is_none()
        || cfg.timing.gpio_sync_bypass_mask != Some(0)
        || cfg.timing.quantum_divider_raw.is_some_and(|q| {
            q & 0xffff != 0
                || q >> 16 < 2
                || cfg.timing.bio_clock_hz.map(|n| n.get()) != Some(1_000_000)
        })
        || !cfg.timing.inputs.is_empty()
        || cfg.timing.tolerance_ps != Some(0)
        || cfg.timing.output_max_delay_ps.is_some()
        || pwm.high_cycles >= pwm.period_cycles
    {
        return Err("UNSUPPORTED: autonomous PWM requires one core-only output, a declared reference clock (1 MHz for snapped integer Quantum), default GPIO synchronizers, preserved startup phase, exact widths and no external transactions".into());
    }
    let out = &cfg.io[0].name;
    let names = [
        cfg.clock_source.clone(),
        out.clone(),
        format!("{out}_oe"),
        format!("{out}_n"),
        format!("{out}_oe_n"),
        "reset".into(),
    ];
    if !project::valid_pin(&cfg.name)
        || names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != names.len()
        || names.iter().any(|n| {
            n.starts_with("phase_")
                || n.strip_prefix('g')
                    .or_else(|| n.strip_prefix('n'))
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
        })
    {
        return Err("invalid or conflicting port or module name for autonomous profile".into());
    }
    Ok(())
}

fn write(dir: &Path, file: &str, value: &impl serde::Serialize) -> Result<()> {
    fs::write(dir.join(file), serde_json::to_string_pretty(value)? + "\n")?;
    Ok(())
}

pub(crate) fn compile(root: &Path, cfg: &Project) -> std::result::Result<(), String> {
    specialize(root, cfg).map_err(|e| e.to_string())
}
fn specialize(root: &Path, cfg: &Project) -> Result<()> {
    profile(cfg)?;
    let bridge = PathBuf::from(
        std::env::var_os("BIO2RTL_STATE_BRIDGE")
            .ok_or("set BIO2RTL_STATE_BRIDGE to the official RTL checkpoint executable")?,
    )
    .canonicalize()?;
    let dis = project::workspace_dis(root)?;
    let image = image_from_listing(&dis)?;
    if !image.zero_filled_ranges.is_empty() {
        return Err("UNSUPPORTED: incomplete autonomous program image".into());
    }
    let pad_config = if cfg.timing.quantum_divider_raw.is_some() {
        orbit::check_program(&image.bytes)?;
        "specified integer divider and output snap to core 0"
    } else {
        let decoded = crate::disassembly::parse(&fs::read_to_string(&dis)?)?;
        let pulse = crate::word_updates::gpio::periodic::pulse_train(&decoded).ok_or(
            "UNSUPPORTED: immediate GPIO needs a closed input-independent instruction orbit",
        )?;
        if pulse.pin != cfg.io[0].gpio {
            return Err("declared output differs from machine-derived driven GPIO".into());
        }
        "immediate GPIO publication, default divider, no sampled input or host transactions"
    };
    let dir = root.join("build");
    let fw = dir.join("bio_program.bin");
    fs::write(&fw, image.bytes)?;
    let raw = orbit::explore(&bridge, &fw, cfg)?;
    if let Err(reason) = raw.check_pwm(cfg) {
        let changes: Vec<_> = raw
            .values
            .iter()
            .enumerate()
            .filter(|(i, v)| *i == 0 || raw.values[*i - 1] != **v)
            .map(|(i, v)| json!({"cycle":i,"oe":v>>1,"driven_value":v&1}))
            .collect();
        write(
            &dir,
            "clocked_reference_failure.json",
            &json!({"status":"FAIL","reason":reason.to_string(),"contract":cfg.timing,"firmware_sha256":crate::file_hash::sha256(&fw)?,"reference_repeat_from":raw.repeat,"reference_cycles":raw.values.len(),"gpio_changes":changes}),
        )?;
        return Err(reason);
    }
    let reduced = raw.compress();
    let circuit = gates::map(&reduced, cfg);
    write(&dir, "physical_dhir_v18_stage7.json", &circuit)?;
    fs::write(
        dir.join(format!("{}.structural.v", cfg.name)),
        circuit.verilog()?,
    )?;
    let start = std::time::Instant::now();
    verify::run(&dir, cfg, &circuit, &raw)?;
    let seconds = start.elapsed().as_secs_f64();
    let library: Value =
        serde_json::from_str(include_str!("../../../technology/tr1um_cell_area.json"))?;
    let mut components = BTreeMap::<String, (usize, f64)>::new();
    let mut area = 0.;
    for cell in &circuit.cells {
        let measured = library["cell_area_um2"][&cell.kind]
            .as_f64()
            .ok_or("unmeasured clocked cell")?;
        area += measured;
        let c = components
            .entry(cell.component.clone().unwrap())
            .or_default();
        c.0 += 1;
        c.1 += measured;
    }
    let components: BTreeMap<_, _> = components
        .into_iter()
        .map(|(group, (count, area))| {
            (
                group,
                json!({"cells":count,"area_um2":(area*100.).round()/100.}),
            )
        })
        .collect();
    let proof = json!({"schema":"bio2rtl-autonomous-proof-v1","status":"PASS","mode":cfg.mode,"bio_clock_hz":cfg.timing.bio_clock_hz,
        "reference":"baochip/bio-sim 7e9c9615e1c900c7ddae1c4645a87078b217abc3","reference_bridge_sha256":crate::file_hash::sha256(&bridge)?,
        "firmware_sha256":crate::file_hash::sha256(&fw)?,"verilog_sha256":crate::file_hash::sha256(&dir.join(format!("{}.structural.v",cfg.name)))?,
        "proof_basis":crate::timing::oracle::PROJECTED_PROOF,"full_rtl_projection_proof":"NOT_PROVED",
        "contract":cfg.timing,"scope":format!("Core 0 alone. Zero-initialized two-state official model, upstream reset, APB load, {pad_config}. Observation begins at APB start completion. No later host activity or external GPIO input. Dedicated reset establishes that start state."),
        "excluded":"Host boot/reset transactions, asynchronous inputs, other cores and physical propagation are outside this autonomous core proof.",
        "golden_repeat_from_cycle":raw.repeat,"golden_cycle_count":raw.values.len(),"reduced_prefix_cycles":reduced.repeat,"period_cycles":reduced.values.len()-reduced.repeat,
        "first_drive_cycle":raw.values.iter().position(|v|v&2!=0),"first_high_cycle":raw.values.iter().position(|v|*v==3),
        "mapped_proof_seconds":seconds,"components":components,"method":"Projected checkpoint recurrence, independent PWM width and startup requirements, structural Verilog simulation of both clock halves and equality of all mapped storage at loop closure."});
    write(&dir, "clocked_pad_proof.json", &proof)?;
    write(
        &dir,
        "stage7_declarative_mapper_report.json",
        &json!({"status":"PASS","total_cells":circuit.cells.len(),"dffr":circuit.cells.iter().filter(|c|c.kind=="DFFR").count(),"area_um2":(area*100.).round()/100.}),
    )?;
    write(
        &dir,
        "io_report.json",
        &json!({"status":"PASS","io":[{"bio_gpio":cfg.io[0].gpio,"name":cfg.io[0].name,"electrical_kind":"data and separate active-high output enable"}]}),
    )?;
    write(
        &dir,
        "core_interface_inferred.json",
        &json!({"status":"PASS","physical_support_enabled":false,"ports":circuit.ports}),
    )?;
    crate::xschem::export(root)?;
    crate::routing::export(root)?;
    Ok(())
}
