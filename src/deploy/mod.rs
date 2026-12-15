//! Portable deployment uses the checked compiler products before technology mapping.
pub(crate) mod behavior;
mod board;
mod clocked;
mod hardware;
pub(crate) use hardware::run as report_hardware;
mod proof;
mod report;
mod requirements;
mod rtl;
mod sample_clock;
mod sampled;
pub(crate) mod selection;
mod timed;
use clap::Parser;
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn text(v: &Value) -> Result<&str> {
    v.as_str()
        .ok_or_else(|| "missing string in compiler IR".into())
}
fn list(v: &Value) -> Result<&Vec<Value>> {
    v.as_array()
        .ok_or_else(|| "missing list in compiler IR".into())
}
fn version(tool: &Path, flag: &str) -> Value {
    std::process::Command::new(tool)
        .arg(flag)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| json!(String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or(Value::Null)
}
fn read(p: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
fn write_json(p: &Path, v: &Value) -> Result<()> {
    Ok(fs::write(p, serde_json::to_string_pretty(v)? + "\n")?)
}
#[derive(Parser)]
#[command(
    name = "bio2rtl deploy",
    about = "Generate portable RTL, FPGA projects and a requirements report from a BIO listing"
)]
struct Args {
    dis: PathBuf,
    /// Project TOML. Otherwise discover bio2rtl.toml or emit an externally enabled sample core.
    #[arg(short, long)]
    config: Option<PathBuf>,
    /// Verify listing bytes against this independent BIO executable.
    #[arg(long)]
    firmware: Option<PathBuf>,
    /// New or empty destination (default: build/<project>/deploy).
    #[arg(short, long)]
    out: Option<PathBuf>,
    #[arg(long, value_enum)]
    board: Vec<board::Board>,
    /// Run installed synthesis, place-and-route and bitstream tools.
    #[arg(long, requires = "board")]
    run_tools: bool,
    /// Official CPU and peripheral proof directories for strict snapped GPIO timing.
    #[arg(long)]
    timing_evidence: Option<PathBuf>,
    /// Optional independent rising-edge contract used only after RTL generation.
    #[arg(long)]
    verify_events: Option<PathBuf>,
    #[arg(long, default_value = "yosys")]
    formal_yosys: PathBuf,
    /// Optional independent SystemVerilog testbench with top module testbench.
    #[arg(long, requires = "board")]
    testbench: Option<PathBuf>,
    /// Verilator executable used with --testbench.
    #[arg(long, default_value = "verilator")]
    verilator: PathBuf,
    /// External product requirements used only for device qualification.
    #[arg(long)]
    requirements: Option<PathBuf>,
    /// Attach a board observation after matching the executable, RTL and reference bitstream.
    #[arg(long)]
    hardware_record: Vec<PathBuf>,
    /// Override the distributed device catalog with an external JSON file.
    #[arg(long)]
    device_db: Option<PathBuf>,
    /// Maximum external signal pins (selected board headers include reset; excludes power and ground).
    #[arg(long)]
    max_pins: Option<usize>,
}
pub(crate) fn run(args: &[OsString]) -> std::result::Result<String, String> {
    deploy(Args::parse_from(args)).map_err(|e| e.to_string())
}
fn deploy(a: Args) -> Result<String> {
    let dis = crate::project::disassembly(&a.dis)?;
    let config = crate::project::config_for(&dis, a.config.as_deref())?;
    let configured = a.config.is_some() || config.try_exists()?;
    let raw = if configured {
        crate::project::read_table(&config)?
    } else {
        toml::Table::new()
    };
    let mut inferred = None;
    let (cfg, _) = crate::project::resolve(&dis, &raw, || {
        let facts = crate::word_updates::gpio::functions::listing_cuts(&dis)
            .map_err(|e| format!("UNSUPPORTED: cannot derive a sampled GPIO core: {e}. For a supported event circuit, declare the externally wired clock and pins with -c. Example for a clock on GPIO0 and an output on GPIO1 (replace with the actual connections):\nschema = \"bio2rtl-project-v1.1\"\nname = \"event_core\"\nio = [{{name=\"CK\",gpio=0}}, {{name=\"OUT\",gpio=1}}]\n[clock]\nmode = \"io_edges\"\nsource = \"CK\""))?;
        let mask = (facts.0.sample_mask(), facts.1, facts.2);
        inferred = Some(facts);
        Ok(mask)
    })?;
    let provenance = crate::project::setting_sources(&cfg, &raw);
    let sample_mode = cfg.mode == crate::timing::Mode::SampleEquivalent;
    let checkpoint = !cfg.timing.quantum_sampled
        && match cfg.mode {
            crate::timing::Mode::TimingEquivalent => {
                cfg.timing.autonomous_pwm.is_some() || cfg.timing.sample_filter.is_some()
            }
            crate::timing::Mode::CycleEquivalent => cfg.timing.cycle_gpio.is_some(),
            _ => false,
        };
    let timed = a.timing_evidence.is_some();
    if timed && cfg.mode != crate::timing::Mode::TimingEquivalent {
        return Err("--timing-evidence requires timing-equivalent mode".into());
    }
    if cfg.mode == crate::timing::Mode::TimingEquivalent && !timed && !checkpoint {
        return Err("UNSUPPORTED: timing-equivalent deploy requires independent --timing-evidence DIR (CPU retirement and snapped peripherals); see tests/timing/prepare_snapped.sh and the report proof recipe".into());
    }
    if !sample_mode && !timed && !checkpoint {
        cfg.mode.require_event_backend()?;
    }
    let image = crate::disassembly::image_from_listing(&dis)?.bytes;
    if let Some(bin) = &a.firmware
        && fs::read(bin)? != image
    {
        return Err("listing and executable differ".into());
    }
    // The sampled clock is on the FPGA board. Reset occupies a header pin on all profiles.
    let external_signals = cfg.io.len() + usize::from(!a.board.is_empty());
    let (product, requirements_sha256) = selection::Product::load(a.requirements.as_deref())?;
    let (catalog, catalog_sha256) = selection::catalog(a.device_db.as_deref())?;
    let required_pins = external_signals.max(product.min_signal_pins.unwrap_or(0));
    if a.max_pins.is_some_and(|max| max < required_pins) {
        return Err("required external pins exceed the specified connector capacity".into());
    }
    let out = a
        .out
        .clone()
        .unwrap_or_else(|| crate::project::default_output(&cfg.name, "deploy"));
    let _lock = crate::project::reserve_output(&out)?;
    let out = out.canonicalize()?;
    if checkpoint {
        return clocked::deploy(&a, &cfg, &dis, &config, &out, &provenance);
    }
    if let Some(evidence) = &a.timing_evidence {
        return timed::deploy(&a, &cfg, &dis, &config, evidence, &out, &provenance);
    }
    if sample_mode {
        let facts = match inferred {
            Some(cuts) => cuts,
            None => crate::word_updates::gpio::functions::listing_cuts(&dis)?,
        };
        return sampled::deploy(&a, &cfg, &out, &image, facts, &provenance);
    }
    let build = out.join("tr1um");
    crate::build_cli::build(crate::build_cli::parse(&[
        dis.clone().into_os_string(),
        "-c".into(),
        config.clone().into_os_string(),
        "--build-dir".into(),
        build.clone().into_os_string(),
    ]))?;
    let spec = read(&build.join("circuit_specification.json"))?;
    let interface = read(&build.join("io_report.json"))?;
    let io = list(&interface["io"])?;
    product.validate_pads(io)?;
    let ir = read(&build.join("semantic/phase40.ir.json"))?;
    let (sv, sampled, storage) = rtl::generate(&build, io, &ir)?;
    fs::write(out.join("core.sv"), sv)?;
    let image_bytes = image.len();
    fs::write(out.join("program.bin"), image)?;
    let hash = crate::file_hash::sha256;
    let formal = match &a.verify_events {
        Some(file) if !sampled => proof::verify(&out, file, &a.formal_yosys, io)?,
        Some(_) => {
            return Err(
                "rising-edge proof does not describe a sampled multi-input contract".into(),
            );
        }
        None => json!({"status":"NOT_TESTED"}),
    };
    let mut reports = Vec::new();
    let mut errors = formal["status"] != "PASS" && formal["status"] != "NOT_TESTED";
    for b in a.board {
        let mut report = board::project(b, &out, io, sampled, None, a.run_tools)?;
        if let Some(bench) = &a.testbench {
            let directory = out.join(text(&report["directory"])?);
            let sim = board::simulate(b, &directory, bench, &a.verilator)?;
            report["simulation"] = sim["status"].clone();
            errors |= sim["status"] != "PASS";
            report["simulation_evidence"] = sim;
        }
        report["formal"] = formal["status"].clone();
        errors |= report["error"].is_string();
        reports.push(report);
    }
    let evidence = |origin: &str, value: &Value| json!({"origin":origin,"value":value});
    let counts = |k: &str| io.iter().filter(|p| p["electrical_kind"] == k).count();
    let timing = read(&build.join("instruction_timing_analysis.json"))?;
    let firmware_hash = hash(&out.join("program.bin"))?;
    let mut report = json!({
        "schema":"bio2rtl-deployment-v2","project":cfg.name,"mode":cfg.mode.name(),
        "compiler_version":env!("CARGO_PKG_VERSION"),"listing_sha256":hash(&dis)?,"config_sha256":hash(&config)?,
        "firmware_sha256":firmware_hash,"independent_binary_checked":a.firmware.is_some(),"portable_rtl":{"path":"core.sv","sha256":hash(&out.join("core.sv"))?},
        "tr1um_build":"tr1um","specification":{
            "firmware_bytes":evidence("program.bin",&json!(image_bytes)),
            "pins":evidence("compiler_io_analysis",&interface["io"]),
            "input_count":counts("direct_input"),"output_count":counts("push_pull_output"),"bidirectional_count":counts("open_drain")+counts("bidirectional_gpio"),
            "observed_behavior":behavior::analyze(&ir,io,sampled),
            "event_detectors":evidence("semantic_ir",&ir["scheduler_detectors"]),"state":evidence("implementation",&storage),
            "operator_analysis":requirements::dependencies(&ir)?,"state_variables":ir["architectural_registers"],
            "instruction_sites_and_read_intervals":timing,"tr1um":evidence("mapped_implementation",&spec["standard_cells"]),
            "state_variable_origin":"machine-derived semantic/phase40.ir.json architectural_registers; widths selected by analysis",
            "evidence_types":{"proved_lower_bound":null,"implemented_usage":["state","tr1um","boards[].synthesis_cells_by_type","boards[].family_synthesis.resources"],"finite_simulation":"boards[].simulation_evidence","physical_measurement":null,"external_requirement":"product_requirements","estimate":null},
            "sampled_by_board_clock":sampled,"timing_requirements":evidence("project_configuration",&spec["timing_requirements"]),
            "external_signal_pins":evidence("BIO pads plus external reset for a selected board; onboard oscillator excluded",&json!(external_signals)),
            "max_connector_pins":evidence("user_requirement",&json!(a.max_pins)),
            "minimum_resources":{"origin":"unconfirmed","value":null},"minimum_product_speed_hz":{"origin":"unconfirmed","value":null}},
        "archived_official":requirements::prior_official(&build,&firmware_hash)?,"portable_event_equivalence":formal,"tr1um_equivalence":spec["equivalence"],"physical_board_test":"NOT_TESTED","boards":reports});
    report["product_requirements"] = json!({"origin":"external_requirement","file":a.requirements,"sha256":requirements_sha256,"value":product,"minimum_signal_pins_including_requested_reserve":required_pins});
    report["device_catalog"] = json!({"origin":a.device_db.as_deref().unwrap_or(Path::new("technology/deployment/devices.json")),"source_type":if a.device_db.is_some() {"external file"} else {"distributed catalog snapshot"},"sha256":catalog_sha256});
    report["candidates"] = selection::select(
        &catalog,
        &product,
        required_pins,
        &reports,
        &json!({"firmware_sha256":report["firmware_sha256"],"config_sha256":report["config_sha256"],"portable_rtl_sha256":report["portable_rtl"]["sha256"]}),
        &report["specification"],
    )?;
    hardware::attach(&mut report, &out, &a.hardware_record)?;
    write_json(&out.join("report.json"), &report)?;
    report::html(&out, &report)?;
    if errors {
        return Err(format!(
            "one or more requested verification or FPGA stages failed; see {}/report.json",
            out.display()
        )
        .into());
    }
    Ok(format!("{}\n", out.join("report.html").display()))
}
