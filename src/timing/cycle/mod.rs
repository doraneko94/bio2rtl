//! Dedicated clocked transducers for one externally driven GPIO, one observed
//! output and an explicit cold-boot or post-start timing contract.
mod filter;
mod image;
mod machine;
mod map;
mod quotient;
mod verify;
use crate::{
    disassembly::image_from_listing,
    project::{self, Project},
    timing::oracle::Bridge,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub(crate) use verify::replay;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Pins {
    module: String,
    input: String,
    output: String,
    clock: String,
}
pub(crate) fn profile(cfg: &Project) -> std::result::Result<(), String> {
    pins(cfg).map(|_| ()).map_err(|e| e.to_string())
}
fn pins(cfg: &Project) -> Result<(Pins, u8, u8)> {
    use crate::timing::Mode;
    let timing = &cfg.timing;
    let (input, output) = match (&timing.cycle_gpio, &timing.sample_filter, cfg.mode) {
        (Some(req), None, Mode::CycleEquivalent)
            if req.host == "core0_apb_boot_then_idle"
                && timing.quantum_divider_raw.is_none()
                && timing.gpio_sync_bypass_mask.is_some() =>
        {
            (&req.input, &req.output)
        }
        (None, Some(req), Mode::TimingEquivalent)
            if timing.gpio_sync_bypass_mask == Some(0)
                && timing
                    .quantum_divider_raw
                    .is_some_and(|q| q & 0xffff == 0 && q >> 16 != 0) =>
        {
            (&req.input, &req.output)
        }
        _ => {
            return Err(
                "UNSUPPORTED: incompatible GPIO mode, host, synchronizer or divider".into(),
            );
        }
    };
    if cfg.physical_support
        || cfg.io.len() != 2
        || cfg.timing.autonomous_pwm.is_some()
        || cfg.timing.bio_clock_hz.map(|n| n.get()) != Some(1_000_000)
        || cfg.timing.output_max_delay_ps.is_some()
        || !cfg.timing.inputs.is_empty()
        || cfg.timing.tolerance_ps != Some(0)
        || cfg.io.iter().any(|i| i.support != "auto")
    {
        return Err("UNSUPPORTED: this GPIO profile requires a single core, an idle host after start, a 1 MHz external clock, explicit synchronization, one variable GPIO input and one observed output, and zero timing tolerance".into());
    }
    let pin = |name: &str| {
        cfg.io
            .iter()
            .find(|i| i.name == name)
            .map(|i| i.gpio)
            .ok_or("missing cycle GPIO binding")
    };
    let (i, o) = (pin(input)?, pin(output)?);
    let mut names = vec![
        cfg.clock_source.clone(),
        input.clone(),
        output.clone(),
        format!("{}_oe", output),
        "reset".into(),
    ];
    if timing.cycle_gpio.is_some() {
        names.push("bio_reset".into());
    }
    if i == o
        || !project::valid_pin(&cfg.name)
        || names.iter().collect::<BTreeSet<_>>().len() != names.len()
        || names.iter().any(|n| {
            (timing.cycle_gpio.is_some() && n.starts_with("cycle_"))
                || (cfg.timing.sample_filter.is_some()
                    && (n.starts_with("filter_") || n.starts_with("phase_")))
                || n.strip_prefix('g')
                    .or_else(|| n.strip_prefix('n'))
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        })
    {
        return Err("invalid or conflicting cycle GPIO port names".into());
    }
    Ok((
        Pins {
            module: cfg.name.clone(),
            input: input.clone(),
            output: output.clone(),
            clock: cfg.clock_source.clone(),
        },
        i,
        o,
    ))
}
pub(crate) fn compile(root: &Path, cfg: &Project) -> std::result::Result<(), String> {
    specialize(root, cfg).map_err(|e| e.to_string())
}
fn specialize(root: &Path, cfg: &Project) -> Result<()> {
    let (pins, input, output) = pins(cfg)?;
    let bridge = PathBuf::from(
        std::env::var_os("BIO2RTL_STATE_BRIDGE")
            .ok_or("set BIO2RTL_STATE_BRIDGE to the official RTL checker")?,
    )
    .canonicalize()?;
    let image = image_from_listing(&project::workspace_dis(root)?)?;
    if !image.zero_filled_ranges.is_empty() {
        return Err("UNSUPPORTED: incomplete GPIO firmware".into());
    }
    let filter = cfg.timing.sample_filter.as_ref();
    image::validate(&image.bytes, filter.is_some())?;
    let dir = root.join("build");
    let fw = dir.join("bio_program.bin");
    fs::write(&fw, image.bytes)?;
    let bridge_digest = crate::file_hash::sha256(&bridge)?;
    let divider = cfg.timing.quantum_divider_raw;
    let reference_start = std::time::Instant::now();
    let oracle = if let Some(q) = divider {
        Bridge::sampled(&bridge, &fw, q)?
    } else {
        Bridge::cycle(&bridge, &fw, cfg.timing.gpio_sync_bypass_mask.unwrap())?
    };
    let raw = machine::explore(oracle, input, output, filter.is_some())?;
    if crate::file_hash::sha256(&bridge)? != bridge_digest {
        return Err("official reference executable changed during exploration".into());
    }
    let reference_seconds = reference_start.elapsed().as_secs_f64();
    let reduce_start = std::time::Instant::now();
    let (half, classes) = machine::minimize(&raw.rows, &raw.high);
    let reduction_seconds = reduce_start.elapsed().as_secs_f64();
    let check_start = std::time::Instant::now();
    let certificate = quotient::check(&raw.rows, &raw.high, &half, &classes)?;
    let relation_seconds = check_start.elapsed().as_secs_f64();
    drop(classes);
    let synthesis_start = std::time::Instant::now();
    let library: Value =
        serde_json::from_str(include_str!("../../../technology/tr1um_cell_area.json"))?;
    let (circuit, synthesis, rising_states) = if let Some(req) = filter {
        let period = (divider.unwrap() >> 16) as usize;
        let (first, pairs, startup) =
            filter::prove(&raw.rows, period, &raw.quantum_enable, req, &dir)?;
        let (c, choices) = filter::map(
            &pins,
            period,
            first,
            req.consecutive_samples.get(),
            &library,
        )?;
        (
            c,
            json!({"method":"external clock phase counter with verified consecutive samples","mapping_candidates":choices,
            "startup_quantum_cycles":startup,"first_drive_cycle":first,"sample_period_cycles":period,
            "contract_product_states":pairs,"contract_product_transitions":2*pairs}),
            None,
        )
    } else {
        let model = machine::rising(&half);
        let (c, plan) = map::map(&model, &pins, &library)?;
        (c, plan, Some(model.len()))
    };
    let synthesis_seconds = synthesis_start.elapsed().as_secs_f64();
    let file = dir.join(format!("{}.structural.v", cfg.name));
    fs::write(&file, circuit.verilog()?)?;
    let write = |name: &str, v: &Value| -> Result<()> {
        fs::write(dir.join(name), serde_json::to_string_pretty(v)? + "\n")?;
        Ok(())
    };
    write(
        "physical_dhir_v18_stage7.json",
        &serde_json::to_value(&circuit)?,
    )?;
    let start = std::time::Instant::now();
    let (pairs, edges) = verify::verify(&dir, &pins, &circuit, &half, filter.is_none())?;
    let elapsed = start.elapsed().as_secs_f64();
    let mut groups = BTreeMap::<&str, (usize, f64)>::new();
    let mut area = 0.;
    for cell in &circuit.cells {
        let a = library["cell_area_um2"][&cell.kind]
            .as_f64()
            .ok_or("unmeasured standard cell")?;
        let g = groups
            .entry(cell.component.as_deref().unwrap())
            .or_default();
        g.0 += 1;
        g.1 += a;
        area += a;
    }
    let groups: BTreeMap<_, _> = groups
        .into_iter()
        .map(|(g, (c, a))| (g, json!({"cells":c,"area_um2":(a*100.).round()/100.})))
        .collect();
    let (scope, excluded) = if filter.is_some() {
        (
            "Core 0 after official reset, load, fixed integer Quantum, snapped input and output, and APB start. External inputs are zero during boot. From start the designated pin can take either value before every half-clock. Compare all drive enables and driven values indefinitely. Low drive arms the filter. Each Quantum samples the input from two rising edges earlier. N consecutive equal samples update the output on the next boundary.",
            "Additional external inputs, host transactions or chip reset after start, analog and physical timing.",
        )
    } else {
        (
            "Two-state digital pads, cold power-on, upstream reset/load/configure/start on core 0, then an idle host. Either external input level before every half-clock, including boot. Either chip reset level before every half-clock after boot. Compare drive enables and driven values before and after both edges, indefinitely.",
            "Host writes after start, different clock relationships, extra external GPIOs, analog and physical timing.",
        )
    };
    let mut proof = json!({"schema":"bio2rtl-clocked-gpio-proof-v1","mode":cfg.mode,"status":"PASS",
        "reference":"baochip/bio-sim 7e9c9615e1c900c7ddae1c4645a87078b217abc3","reference_bridge_sha256":bridge_digest,
        "proof_basis":crate::timing::oracle::PROJECTED_PROOF,"full_rtl_projection_proof":"NOT_PROVED",
        "stopped_core_projection_used":filter.is_none(),"quotient_check":certificate,
        "stage_seconds":{"reference_startup_and_exploration":reference_seconds,"partition_refinement":reduction_seconds,"quotient_check":relation_seconds,"specialization_and_cell_mapping":synthesis_seconds,"mapped_product":elapsed},
        "firmware_sha256":crate::file_hash::sha256(&fw)?,"verilog_sha256":crate::file_hash::sha256(&file)?,
        "scope":scope,"excluded":excluded,"input_gpio":input,"output_gpio":output,
        "external_undriven_other_inputs":0,"driven_pin_feedback":true,"fclk_hz":1_000_000,"fclk_to_pclk_frequency_ratio":8,
        "contract":cfg.timing,"reference_states":raw.rows.len(),"reference_transitions":raw.steps,
        "observable_half_clock_classes":half.len(),"mapped_product_states":pairs,"mapped_product_transitions":edges,
        "mapped_proof_seconds":elapsed,"components":groups,"synthesis":synthesis});
    if let Some(states) = rising_states {
        proof["cold_boot_half_clocks"] = json!(raw.boot);
        proof["rising_states"] = json!(states);
    }
    write("clocked_pad_proof.json", &proof)?;
    write(
        "stage7_declarative_mapper_report.json",
        &json!({"status":"PASS","total_cells":circuit.cells.len(),"dffr":circuit.cells.iter().filter(|c|c.kind=="DFFR").count(),"area_um2":(area*100.).round()/100.}),
    )?;
    write(
        "io_report.json",
        &json!({"status":"PASS","io":[{"bio_gpio":input,"name":pins.input,"electrical_kind":"external input"},{"bio_gpio":output,"name":pins.output,"electrical_kind":"data and active-high output enable"}]}),
    )?;
    write(
        "core_interface_inferred.json",
        &json!({"status":"PASS","physical_support_enabled":false,"ports":circuit.ports}),
    )?;
    crate::xschem::export(root)?;
    crate::routing::export(root)?;
    Ok(())
}
