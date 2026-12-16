//! Implementation-independent analysis. No cell library or board profile is an input.
mod allocation;
mod architecture;
mod bands;
mod bench;
mod bus;
mod capture;
mod connected;
mod connected_ports;
mod counter_ports;
mod cover;
mod cpu;
mod cpu_paths;
mod discrete_capture;
mod factored_events;
mod flash;
mod fsmd;
mod functional;
mod groups;
mod hardware;
mod hierarchical;
mod host_clock;
mod logic_sites;
mod mcu_resources;
mod multicore;
mod package_paths;
mod partition;
mod parts;
mod phase_source;
mod pico;
mod pico_service;
mod pio;
mod port_service;
mod procurement;
mod recognition;
mod registers;
mod report;
pub(crate) use report::redraw;
mod sample_bank;
mod sample_port;
mod search;
mod selection;
mod service;
mod shift_ports;
mod specialists;
mod strobe;
mod timer;
mod workload;
use crate::{
    deploy::behavior,
    disassembly,
    event_sim::{Program, Simulator},
    production::{Options, Runner},
};
use clap::Parser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    FeedbackAccumulator,
    BufferedSerialTransfer,
    Periodic,
    Counter,
    Divider,
    EdgeSequence,
    ShiftRegister,
    PulseWidth,
    CountTriggeredPulse,
    HysteresisCounter,
    LogicGate,
    QuadratureCounter,
    ConfiguredPwm,
    ConfiguredCompare,
    Timer,
    DataHold,
    Pwm,
    I2cTarget,
}
#[derive(Serialize)]
struct Feature {
    kind: Kind,
    #[serde(serialize_with = "known_width")]
    width: usize,
    input: Option<u8>,
    edge: String,
    initial: String,
    history: Option<u32>,
    outputs: BTreeMap<u8, usize>,
    evidence: Value,
}
impl Feature {
    fn quantum_periodic(&self) -> bool {
        self.kind == Kind::Periodic && self.evidence["quantum_period_ticks"].is_string()
    }
}

fn retired_pulse_graph(pulse: crate::word_updates::gpio::periodic::PulseTrain) -> FunctionGraph {
    let mut g = FunctionGraph::new("Autonomous instruction-retirement waveform");
    let low = pulse.period - pulse.high;
    g.add(Feature {
        kind: Kind::Periodic, width: 1, input: None, edge: "instruction retirement".into(),
        initial: "output disabled at reset".into(), history: None,
        outputs: BTreeMap::from([(pulse.pin,0)]),
        evidence: json!({"period_retirements":pulse.period,"high_retirements":pulse.high,
            "low_retirements":low,"orbit_entry_pc":pulse.entry_pc,"prefix_retirements":pulse.prefix,
            "first_drive_after_retirements":pulse.first_drive,"first_high_after_retirements":pulse.first_high,
            "transitions_retirements_data_oe":pulse.transitions,
            "update":format!("One repeating pulse. High for {} retired instructions and low for {low}. Clock cycles per instruction vary.",pulse.high)}),
    });
    g.evidence = json!({"proof":"The same PC, register expressions, GPIO mask, DATA and OE recur with deterministic successors. No external reads or waits.",
        "scope":"Single running core after peripheral reset, immediate GPIO publication, no other pad writers or host reconfiguration. Register values on entry may be arbitrary. Wall-clock pulse widths and startup latency require separate evidence."});
    g
}

fn known_width<S: serde::Serializer>(width: &usize, s: S) -> std::result::Result<S::Ok, S::Error> {
    (*width > 0).then_some(*width).serialize(s)
}
#[derive(Serialize)]
struct FunctionGraph {
    #[serde(skip_serializing_if = "Option::is_none")]
    circuits: Option<crate::word_updates::gpio::cuts::Circuits>,
    #[serde(skip)]
    kernel: Option<cpu::Kernel>,
    model: String,
    features: BTreeMap<String, Feature>,
    connections: Vec<Value>,
    residual: Vec<String>,
    evidence: Value,
}
impl FunctionGraph {
    fn new(model: &str) -> Self {
        Self {
            circuits: None,
            kernel: None,
            model: model.into(),
            features: BTreeMap::new(),
            connections: vec![],
            residual: vec![],
            evidence: Value::Null,
        }
    }
    fn add(&mut self, f: Feature) -> String {
        let id = format!("F{}", self.features.len() + 1);
        if let Some(pin) = f.input {
            self.connections
                .push(json!({"from":format!("GPIO{pin}"),"to":id,"role":"input","event":f.edge}));
        }
        if self.model == "Quantum sample transfer" {
            self.connections
                .push(json!({"from":"Quantum","to":id,"role":"sample_clock"}));
        }
        for (pin, bit) in &f.outputs {
            self.connections
                .push(json!({"from":id,"to":format!("GPIO{pin}"),"bit":bit,"role":"output"}));
        }
        self.features.insert(id.clone(), f);
        id
    }
}
fn events(dis: &Path, dir: &Path) -> Result<FunctionGraph> {
    let binary = std::env::current_exe()?;
    let workdir = dir.join("semantic");
    let stage = "corrected_relation_verify";
    Runner::for_spec(&binary)?.run(
        &Options {
            dis: dis.into(),
            workdir: workdir.clone(),
            output: workdir.join("event"),
            timeout: 180.,
            stop_after: Some(stage.into()),
        },
        &mut String::new(),
    )?;
    let m: Value = serde_json::from_slice(&fs::read(workdir.join("manifest.json"))?)?;
    let row = m["stages"]
        .as_array()
        .and_then(|a| a.iter().rev().find(|r| r["stage"] == stage))
        .ok_or("missing verified relation")?;
    let ir: Value = serde_json::from_slice(&fs::read(
        row["outputs"]["corrected.json"]["path"]
            .as_str()
            .ok_or("missing event IR")?,
    )?)?;
    let p = Program::read(&ir, false)?;
    let sim = Simulator::new(&p, None)?;
    let inputs = crate::interface::input_bits(&ir)?;
    let mut graph = FunctionGraph::new("Recovered digital event relation");
    // Keep the same guarded transitions consumed by the event simulator and
    // TR-1um lowering. Rows with no architectural write retain old state.
    let rules = ir["update_rules"]
        .as_array()
        .ok_or("missing guarded event rules")?;
    graph.evidence = json!({"event_relation":{
        "boundary":"Qualified GPIO events; all enabled transfers read the preceding architectural bank.",
        "initialization":ir["startup"],"state":ir["architectural_registers"],"detectors":ir["scheduler_detectors"],"scheduler":ir["scheduler_owned_sources"],"scheduler_circuit":crate::materialization::scheduler::Scheduler::read(&ir)?.circuit(),
        "classes":ir["event_classes"],"predicates":ir["predicate_basis"],
        "updates":rules.iter().filter(|r|r["operation"]!="HOLD").map(|r|json!({"event":r["event_class"],"target":r["target"],"guard":r["enable"],"next":r["outcome"],"source_transitions":r["source_transition_ids"]})).collect::<Vec<_>>(),
        "default_update":"hold previous value","relation_verification":ir["verification"],
        "sample_tick_equivalence":"NO_SAMPLED_MITER","pin_cycle_equivalence":"UNKNOWN"
    }});
    if inputs.len() == 1 && sim.oe().count_ones() == 1 {
        let input = *inputs.first().unwrap() as u32;
        let out = sim.oe().trailing_zeros();
        let b = behavior::edge_sequence(&p, input, out)?;
        if b["family"] == "edge-sequence" {
            let props = &b["properties"];
            graph.add(Feature {
                kind: if props["divide_by"].is_number() {
                    Kind::Divider
                } else {
                    Kind::EdgeSequence
                },
                width: 0,
                input: Some(input as u8),
                edge: props["active_edge"].as_str().ok_or("missing edge")?.into(),
                initial: props["reset_output"].to_string(),
                history: Some(0),
                outputs: BTreeMap::from([(out as u8, 0)]),
                evidence: b,
            });
            return Ok(graph);
        }
        if let Some(table) = behavior::unary_table(&p, input, out)? {
            graph.add(Feature {
                kind: Kind::LogicGate,
                width: 1,
                input: Some(input as u8),
                edge: "level".into(),
                initial: ((sim.output() >> out) & 1).to_string(),
                history: None,
                outputs: BTreeMap::from([(out as u8, 0)]),
                evidence: table,
            });
            return Ok(graph);
        }
    }
    // Protocol discovery uses only the scheduler's two external edge pins.
    // Try each direction independently and retain only a unique address responder.
    let pins: BTreeSet<_> = ir["scheduler_detectors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["input_bit"].as_u64())
        .collect();
    if pins.len() == 2 {
        for &clk in &pins {
            let data = *pins.iter().find(|&&p| p != clk).unwrap();
            let mut b = behavior::scan_bus(&p, clk as u32, data as u32)?;
            if let Some(address) = b["properties"]["address_7bit"].as_u64() {
                bus::registers(&p, clk as u32, data as u32, address as u8, &mut b)?;
                let mut observed = 0u64;
                for write in b["register_probes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|probe| probe["writes"].as_array().into_iter().flatten())
                {
                    observed |= write["driven_mask_after_stop"].as_u64().unwrap_or(0);
                }
                let id = graph.add(Feature {
                    kind: Kind::I2cTarget,
                    width: 8,
                    input: Some(clk as u8),
                    edge: "protocol".into(),
                    initial: "unknown".into(),
                    history: None,
                    outputs: BTreeMap::new(),
                    evidence: b,
                });
                graph
                    .connections
                    .push(json!({"from":format!("GPIO{data}"),"to":id,"role":"bidirectional_SDA"}));
                for pin in (0..32).filter(|&i| {
                    observed & (1 << i) != 0 && i != data as usize && i != clk as usize
                }) {
                    for role in ["observed pad data", "observed output enable"] {
                        graph.connections.push(
                            json!({"from":id,"to":format!("GPIO{pin}"),"role":role,"bit":pin}),
                        );
                    }
                }
            }
        }
    }
    graph.residual.push("Full pad data, direction, protocol, timing and initialization relation requires further decomposition".into());
    Ok(graph)
}
#[derive(Parser)]
#[command(about = "Infer functions and allocate chip resources from BIO machine code")]
struct Args {
    /// Also save the C, PIO, RTL and intermediate analysis files used in validation.
    #[arg(long)]
    emit_models: bool,
    /// Compile sampled CPU kernels and inspect their Thumb control flow (requires GNU Arm tools).
    #[arg(long)]
    cpu_paths: bool,
    /// Build and time a dedicated SRAM service with the installed Pico SDK and Arm tools.
    #[arg(long)]
    pico_service: bool,
    /// Link single-port firmware with installed STM32/CMSIS and AVR device packs.
    #[arg(long)]
    port_packs: Option<PathBuf>,
    /// Attach one finite instrumented test, bound to its UF2, capture and BIO image.
    #[arg(long)]
    bench_result: Option<PathBuf>,
    dis: PathBuf,
    /// Optional project settings. By default, look for bio2rtl.toml.
    #[arg(short, long)]
    config: Option<PathBuf>,
    /// New or empty destination (default: build/<project>/spec).
    #[arg(short, long)]
    out: Option<PathBuf>,
}
impl Args {
    fn model_scratch(&self) -> Result<Option<crate::build_cli::TempDir>> {
        let detailed =
            self.emit_models || self.cpu_paths || self.pico_service || self.port_packs.is_some();
        Ok((!detailed)
            .then(|| crate::build_cli::TempDir::new(&std::env::temp_dir()))
            .transpose()?)
    }
}
pub(crate) fn run(args: &[OsString]) -> std::result::Result<String, String> {
    run_report(Args::parse_from(args)).map_err(|e| e.to_string())
}

fn run_report(a: Args) -> Result<String> {
    let multi = matches!(
        a.dis.extension().and_then(|v| v.to_str()),
        Some("json" | "jsonc")
    );
    if multi && a.config.is_some() {
        return Err(
            "a multicore command stream supplies its own host settings; -c requires a single .dis"
                .into(),
        );
    }
    let cfg = if multi { None } else { associated(&a)? };
    let name = cfg
        .as_ref()
        .map(|cfg| cfg.project_name(&a.dis))
        .transpose()?
        .unwrap_or_else(|| crate::project::listing_name(&a.dis));
    let out = a
        .out
        .clone()
        .unwrap_or_else(|| crate::project::default_output(&name, "spec"));
    let _lock = crate::project::reserve_output(&out)?;
    if multi {
        return multicore::analyze(a, &out);
    }
    analyze(a, &out, cfg).map(|(message, _)| message)
}

enum ReportProject {
    Labels(crate::project::Labels),
    Contract(Box<crate::project::Project>, toml::Table),
}

impl ReportProject {
    fn project_name(&self, listing: &Path) -> std::result::Result<String, String> {
        match self {
            Self::Labels(labels) => labels.project_name(listing),
            Self::Contract(project, _) => Ok(project.name.clone()),
        }
    }
}

type Associated = Option<ReportProject>;

fn associated(a: &Args) -> Result<Associated> {
    let path = crate::project::config_for(&a.dis, a.config.as_deref())?;
    if a.config.is_none() && !path.try_exists()? {
        return Ok(None);
    }
    let raw = crate::project::read_table(&path)?;
    if raw.keys().all(|k| matches!(k.as_str(), "name" | "pins")) {
        return Ok(Some(ReportProject::Labels(
            toml::Value::Table(raw).try_into()?,
        )));
    }
    // A detailed automatic config can belong to a different listing in the same directory.
    if let Some(program) = raw.get("program").and_then(toml::Value::as_str)
        && path.with_file_name(program).canonicalize().ok() != Some(a.dis.canonicalize()?)
    {
        if a.config.is_some() {
            return Err(format!(
                "{}: program={program:?} does not identify {}",
                path.display(),
                a.dis.display()
            )
            .into());
        }
        return Ok(None);
    }
    let (project, _) = crate::project::resolve(&a.dis, &raw, || {
        let (cuts, drive, fixed) = crate::word_updates::gpio::functions::listing_cuts(&a.dis)?;
        Ok((cuts.sample_mask(), drive, fixed))
    })?;
    Ok(Some(ReportProject::Contract(Box::new(project), raw)))
}

fn analyze(a: Args, out: &Path, cfg: Associated) -> Result<(String, FunctionGraph)> {
    let mut timer = crate::word_updates::gpio::profile::Profile::start();
    let path = fs::canonicalize(&a.dis)?;
    let (dis, linked) = disassembly::report_image::read(&path)?;
    timer.mark("decode", dis.instructions.len());
    fs::create_dir_all(out)?;
    let scratch = a.model_scratch()?;
    let models = scratch.as_ref().map_or(out, |d| d.path.as_path());
    let timing = crate::timing::inspect(&dis);
    let quantum = dis.instructions.iter().any(|i| {
        u32::from_str_radix(&i.raw_bytes, 16)
            .is_ok_and(|w| disassembly::is_quantum_write(w, i.raw_bytes.len() / 2))
    });
    let result = if let Some(image) = &linked {
        let mut inventory = FunctionGraph::new("Linked instruction and data inventory");
        inventory.residual.push(format!("{} bytes of instructions and {} bytes of linked data. Behavior across memory accesses and control flow has not been proved; no complete implementation is qualified.", image.code_end,image.bytes.len()-image.code_end));
        inventory.evidence = json!({"instruction_sites":timing.sites.len(),"instruction_dependencies":timing.time_or_resource_dependencies});
        inventory.residual.push(format!("Decoded instruction dependencies: {}. Reachability, runtime addresses and peripheral responses require further analysis.", timing.time_or_resource_dependencies.iter().copied().collect::<Vec<_>>().join(", ")));
        Ok(inventory)
    } else if quantum {
        crate::word_updates::gpio::functions::inspect_or_words(
            &dis,
            true,
            recognition::sampled,
            |reason, words, cuts| {
                let mut partial = FunctionGraph::new("Quantum word transfer");
                partial.kernel = cuts
                    .kernel(&Default::default())
                    .map(cpu::Kernel::from_words);
                partial.circuits = Some(cuts);
                partial.evidence = words;
                partial.residual.push(reason);
                partial
            },
        )
    } else {
        events(&path, models).map_err(|e| e.to_string())
    };
    let mut graph = result.unwrap_or_else(|e| {
        if !quantum && let Some(pulse) = crate::word_updates::gpio::periodic::pulse_train(&dis) {
            return retired_pulse_graph(pulse);
        }
        let mut g = FunctionGraph::new("Unresolved machine behavior");
        g.residual.push(e);
        if quantum && let Some(profile) = crate::word_updates::gpio::sampled::wait_profile(&dis) {
            if profile["implicit_sites_on_recurrence"].as_array().is_some_and(|v| !v.is_empty())
                && let Ok(Some((cuts, words))) = crate::word_updates::gpio::functions::inspect_or_words(
                    &dis, false, |mut s, mut cuts| {
                        recognition::retired_edges(&mut s,&mut cuts);
                        cuts.groups=groups::recognize(&mut s,&cuts);
                        Some((cuts,s.transfer))
                    }, |_,words,cuts| Some((cuts,words["word_transfer"].clone())))
            {
                // Preserve the available cuts without assigning a one-tick
                // CPU, timer or FPGA configuration to a multi-wait execution.
                g.model="Retired GPIO-read transfer".into();
                g.evidence=json!({"word_transfer":words,"retired_read_circuits":cuts,
                    "sample_entry_reachability":{"status":"UNKNOWN"},
                    "scope":"State from one retired GPIO read to the next. The sample at each read is an independent word. Multiple Quantum releases can change pad snapshots during the interval."});
            }
            if g.evidence.is_null(){g.evidence=json!({})}
            g.evidence["wait_paths"]=profile;
        }
        g
    });
    let all_outputs_recognized = !graph.features.is_empty() && graph.residual.is_empty();
    use sha2::{Digest, Sha256};
    if matches!(
        graph.model.as_str(),
        "Quantum sample transfer" | "Quantum word transfer"
    ) {
        graph.evidence["io_sequence"] =
            json!(crate::word_updates::gpio::sampled::io_sequence(&dis));
    }
    let image_layout = linked.as_ref().map(|i| json!({"code_bytes":i.code_end,"data_bytes":i.bytes.len()-i.code_end,
        "source":"Linked sibling .bin; executable prefix checked against the listing and its bio-sim post-link code boundary",
        "relocated_instruction_pcs":i.changed_words}));
    let bytes = match linked {
        Some(i) => i.bytes,
        None => disassembly::firmware_image(dis)?.bytes,
    };
    let mut clock = Value::Null;
    if let Some(ReportProject::Contract(p, _)) = &cfg {
        clock = json!({"source":"associated bio2rtl project","equivalence":p.mode,"quantum_sampled":p.timing.quantum_sampled,"bio_clock_hz":p.timing.bio_clock_hz,"quantum_divider_raw":p.timing.quantum_divider_raw,"gpio_sync_bypass_mask":p.timing.gpio_sync_bypass_mask,"tolerance_ps":p.timing.tolerance_ps,"output_max_delay_ps":p.timing.output_max_delay_ps,"input_windows":p.timing.inputs});
        if p.mode == crate::timing::Mode::CycleEquivalent {
            graph.residual.push("Cycle-by-cycle compatibility is requested; component models cover initialized functional observations only".into());
        }
        if quantum && !p.timing.quantum_sampled {
            graph.residual.push("The associated project does not establish snapped input and output at the Quantum boundary".into());
        }
        if !p.timing.inputs.is_empty() || p.timing.output_max_delay_ps.is_some() {
            graph.residual.push("The associated project specifies external pin timing; complete pad and interconnect timing against those limits is unverified".into());
        }
    }
    if clock.is_null()
        && let Some(host) = host_clock::discover(&path, &bytes)
    {
        clock = host;
    }
    if matches!(
        graph.model.as_str(),
        "Quantum sample transfer" | "Quantum word transfer"
    ) {
        let period = match (
            clock["bio_clock_hz"].as_u64(),
            clock["quantum_divider_raw"].as_u64(),
        ) {
            (Some(hz), Some(q)) if hz > 0 && q >= 65536 && q & 65535 == 0 => Some((q >> 16, hz)),
            _ => None,
        };
        graph.evidence["snapped_io_schedule"] = crate::timing::io_schedule(
            clock["quantum_divider_raw"]
                .as_u64()
                .filter(|q| q & 65535 == 0 && *q >= 131072)
                .map(|q| q >> 16),
            clock["bio_clock_hz"].as_u64(),
        );
        graph.evidence["sample_contract"] = json!({
            "sample_period_seconds":period.map(|(cycles,hz)|json!({"numerator":cycles,"denominator":hz})),
            "consecutive_same_polarity_edges_min_samples":2,
            "prior_sample_publication_delay_ticks":1,
            "initialized_external_input_condition":"For a phase-independent observation, each synchronized level must cover a sample instant outside setup/hold. Hold strictly longer than one sample interval plus applicable aperture and uncertainty.",
            "quantum_divider_raw":clock["quantum_divider_raw"],"instruction_clock_hz":clock["bio_clock_hz"],"gpio_and_state_update_interval_quantum_ticks":1,
            "sample_to_logical_publication_quantum_ticks":0,"sampled_result_to_publication_quantum_ticks":1,
            "event_detection_delay_quantum_ticks":{"min":0,"max":1,"condition":"At the synchronized input; aperture, pad delay and CPU retirement are separate."},
            "max_same_polarity_event_rate":"one per two Quantum samples","max_iteration_instructions":graph.evidence["max_retired_instructions_per_iteration"],
            "sample_to_internal_update_cpu_cycles":null,"physical_pad_aperture_seconds":null,"verified_cpu_completion_bound_cycles":null
        });
        for f in graph.features.values_mut() {
            if let Some((cycles, hz)) = period {
                let seconds = |ticks: u64| json!({"numerator":(u128::from(ticks)*u128::from(cycles)).to_string(),"denominator":hz});
                if f.kind == Kind::PulseWidth {
                    f.evidence["resolution_seconds"] = seconds(1);
                    if let Some(max) = f.evidence["max_count"].as_u64() {
                        f.evidence["max_measurement_seconds"] = seconds(max);
                    }
                }
                if let Some(ticks) = f.evidence["period_ticks"]
                    .as_u64()
                    .or_else(|| f.evidence["quantum_period_ticks"].as_str()?.parse().ok())
                {
                    f.evidence["nominal_period_seconds"] = seconds(ticks);
                }
            }
        }
    }
    let boot_sites =
        &graph.evidence["word_transfer"]["implicit_quantum_wait_sites_before_first_sample"];
    if boot_sites.as_array().is_some_and(|sites| !sites.is_empty()) {
        graph.residual.push("Boot uses an implicit Quantum operand before the first sample. Reachability of the sample boundary from hardware start is unproved.".into());
        graph.evidence["sample_entry_reachability"] = json!({
            "status":"UNKNOWN", "implicit_wait_pcs":boot_sites,
            "scope":"The recurrence describes execution after the first GPIO sample. A Quantum enable does not establish instruction retirement or entry into that recurrence."
        });
    }
    if let Some(c) = &graph.circuits {
        fs::write(models.join("sampled-circuits.sv"), c.rtl())?;
    }
    let mut solutions = allocation::search(&graph, &clock, models)?;
    for setup in solutions["configurations"].as_array_mut().unwrap() {
        if setup["implementation"] == "CPU sampled transfer with PWM wrap polling" {
            setup["pico_sdk_startup_c"] =
                json!(graph.kernel.as_ref().unwrap().write(models, setup)?);
        } else if let Some(file) = pico::write(models, setup)? {
            setup["pico_sdk_startup_c"] = json!(file);
        }
        if setup["implementation"] == "Timer-paced CPU on a single GPIO port"
            && setup["program"].is_string()
            && let Some(packs) = &a.port_packs
        {
            setup["linked_port"] = port_service::build(models, packs, setup)?;
        }
        if a.cpu_paths
            && let (Some(file), Some(core)) = (
                setup["pico_sdk_startup_c"].as_str(),
                setup["assignments"][0]["cpu_core"].as_str(),
            )
        {
            let residual = setup["implementation"] == partition::METHOD;
            let field = if residual {
                "compiled_residual"
            } else {
                "compiled_update"
            };
            let mut paths = cpu_paths::characterize(models, file, core)
                .unwrap_or_else(|e| json!({"status":"ERROR","reason":e.to_string()}));
            if residual {
                paths["external_calls"]="Peripheral exchange uses external test-ABI calls in this object. Inspect the linked SDK firmware for its MMIO sequence. FIFO backpressure has no bound here.".into();
            }
            setup["timing"][field] = paths;
        }
        if let Some(path) = service::characterize(setup) {
            setup["service_path"] = path;
        }
    }
    if a.pico_service {
        let mut services = Vec::new();
        for setup in solutions["configurations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["implementation"] == "CPU sampled transfer with PWM wrap polling")
        {
            services.push(pico_service::build(
                models,
                graph.kernel.as_ref().unwrap(),
                setup,
                &graph.evidence["sample_contract"],
            )?);
        }
        solutions["linked_services"] = json!(services);
    }
    let machine = format!("{:x}", Sha256::digest(&bytes));
    let bench = a
        .bench_result
        .as_deref()
        .map(|p| bench::observation(p, &machine))
        .transpose()?;
    let history: Vec<Value> = serde_json::from_str(include_str!(
        "../../docs/baseline/bio2spec-startup-observations.json"
    ))?;
    let startup = history.into_iter().find(|h| h["machine_sha256"] == machine);
    let quantum_relation = startup
        .as_ref()
        .map(|h| match clock["quantum_divider_raw"].as_u64() {
            None => "SOURCE_QUANTUM_UNKNOWN",
            Some(raw)
                if Some(raw)
                    == h["quantum_clocks"]
                        .as_u64()
                        .and_then(|q| q.checked_mul(65536)) =>
            {
                "SAME_QUANTUM"
            }
            Some(_) => "DIFFERENT_QUANTUM",
        });
    let startup_scope = if quantum_relation == Some("DIFFERENT_QUANTUM") {
        "UNKNOWN_OTHER_QUANTUM"
    } else if startup.is_some() {
        "HISTORICAL_FIXTURE_FAIL"
    } else if graph.evidence["sample_entry_reachability"].is_object() {
        "UNRESOLVED_SAMPLE_ENTRY"
    } else {
        "UNVERIFIED"
    };
    let sampled =
        graph.evidence["sample_contract"]["gpio_and_state_update_interval_quantum_ticks"] == 1;
    let source_assessment = json!({"semantic_scope":graph.model,"sampled_semantics_available":sampled,"all_outputs_recognized":all_outputs_recognized,
        "sample_contract_applicable":sampled && clock["quantum_sampled"]!=false && clock["equivalence"]!="cycle-equivalent",
        "startup":startup_scope,"historical_quantum_relation":quantum_relation,
        "fixture_conditions":startup.as_ref().map(|_|json!({"observer":"tests/spec/generality/pads.cpp","reset":"Sim::reset() before core 0 load; other cores not started","load":"core 0, loaded_imem_sha256 in historical_source_startup","io_config":{"sync_bypass":0,"snap_inputs":0,"snap_outputs":0},"stimulus":"Deterministic half-clock input from fixture or observer, observed over 512 Quantum releases"})),
        "strict_pin_timing":"UNVERIFIED","sample_entry":graph.evidence["sample_entry_reachability"]});
    procurement::assess(&mut solutions, &graph, &source_assessment);
    solutions["prototype_choices"] = json!(procurement::choices(
        &solutions,
        &graph.evidence["sample_contract"],
        &graph,
    ));
    solutions["transport_comparison"] = json!(service::transport_ranking(
        solutions["configurations"].as_array().unwrap()
    ));
    solutions["frequency_selection"] = bands::selection(
        &solutions["prototype_choices"],
        &graph.evidence["sample_contract"],
        startup.is_some() && quantum_relation != Some("DIFFERENT_QUANTUM"),
    );
    let mut report = json!({"schema":"bio2spec-allocation-v2","bio_image_bytes":bytes.len(),"sampled_gpio":graph.kernel.as_ref().map(|k|json!({"inputs":k.inputs,"outputs":k.outputs})),"machine_sha256":machine,"instrumented_bench":bench,
        "historical_source_startup":startup,"source_assessment":source_assessment,
        "io_supply_mv":3300,"clock":clock,"functions":graph,"allocation":solutions,"instruction_timing":timing});
    if let Some(layout) = image_layout {
        report["linked_image"] = layout;
    }
    if let Some(ReportProject::Contract(p, raw)) = &cfg
        && (a.config.is_some() || crate::project::compact(raw))
    {
        report["settings"] = crate::project::setting_sources(p, raw);
        if let Some(ports) = &p.ports {
            report["fpga_ports"] = json!(ports);
            report["fpga_word_implementation"] = json!(p.timing.word_implementation);
        }
    }
    let summary = report::write(
        out,
        &a.dis,
        report,
        match &cfg {
            Some(ReportProject::Labels(labels)) => Some(labels),
            _ => None,
        },
        scratch.as_ref().map(|d| d.path.as_path()),
    )?;
    Ok((
        format!(
            "{} high-level functions, {} unresolved items. {summary} {}\n",
            graph.features.len(),
            graph.residual.len(),
            out.join("report.html").display()
        ),
        graph,
    ))
}
