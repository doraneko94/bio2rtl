use crate::project::{self, CLOCK_MODE, SCHEMA, TECHNOLOGY};
use clap::Parser;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write;
use std::fs;
use std::io::Write as IoWrite;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "bio2rtl check",
    about = "Validate the project configuration without compiling."
)]
struct Check {
    /// BIO disassembly
    dis: PathBuf,
    /// Project TOML
    #[arg(short, long)]
    config: Option<PathBuf>,
}

#[derive(Parser)]
#[command(
    name = "bio2rtl init",
    about = "Create a minimal bio2rtl.toml using the declared BIO pins."
)]
struct Init {
    /// BIO disassembly
    dis: PathBuf,
    /// External pin mapping, e.g. SDA=17 or SDA=GPIO17
    #[arg(long,value_name="NAME=GPIO",required=true,value_parser=io_pair)]
    io: Vec<(String, u8)>,
    /// Name of the pin whose edges drive the BIO state transitions
    #[arg(long)]
    clock: String,
    /// Project name
    #[arg(short, long)]
    name: Option<String>,
    /// TOML path to create
    #[arg(short, long)]
    config: Option<PathBuf>,
    /// Omit the physical support circuits
    #[arg(long)]
    core_only: bool,
    /// Overwrite an existing config
    #[arg(long)]
    force: bool,
}

fn io_pair(s: &str) -> Result<(String, u8), String> {
    let (n, r) = s
        .split_once('=')
        .ok_or("--io must be NAME=GPIO, e.g. SDA=17 or SDA=GPIO17")?;
    let name = n.trim();
    if !project::valid_pin(name) {
        return Err(format!("invalid pin name '{name}'"));
    }
    let raw = r.trim();
    let num = if raw.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("GPIO")) {
        &raw[4..]
    } else {
        raw
    };
    let gpio = project::gpio_number(num).ok_or_else(|| format!("invalid BIO GPIO in '{s}'"))?;
    if !(0..=31).contains(&gpio) {
        return Err(format!("BIO GPIO{gpio} is outside supported range 0..31"));
    }
    Ok((name.into(), gpio as u8))
}

fn project_name(stem: &str) -> String {
    let mut s = String::new();
    let mut separator = false;
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            if separator {
                s.push('_');
                separator = false;
            }
            s.push(c);
        } else {
            separator = true;
        }
    }
    let s = s.trim_matches('_');
    if s.is_empty() {
        "bio2rtl_project".into()
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        format!("p_{s}")
    } else {
        s.into()
    }
}

fn quoted(s: &str) -> String {
    let json = serde_json::to_string(s).expect("string serialization is infallible");
    ascii_json(&json)
}

fn ascii_json(json: &str) -> String {
    let mut out = String::new();
    for c in json.chars() {
        if c.is_ascii() && c != '\x7f' {
            out.push(c);
        } else {
            for n in c.encode_utf16(&mut [0; 2]) {
                write!(out, "\\u{n:04x}").unwrap();
            }
        }
    }
    out
}

fn check(args: Check) -> Result<String, String> {
    let dis = project::disassembly(&args.dis)?;
    crate::disassembly::parse(&fs::read_to_string(&dis).map_err(|e| e.to_string())?)?;
    let config = project::config_for(&dis, args.config.as_deref())?;
    let cfg = project::validate_pair(&dis, &config)?;
    let mut s = format!(
        "CONFIG PASS: {}\n  project: {}\n",
        config.display(),
        cfg.name
    );
    for p in &cfg.io {
        let suffix = if p.name == cfg.clock_source {
            " [clock source]"
        } else {
            ""
        };
        writeln!(
            s,
            "  {}: BIO GPIO{}, support={}{suffix}",
            p.name, p.gpio, p.support
        )
        .unwrap();
    }
    if cfg.physical_support {
        writeln!(
            s,
            "  technology: {TECHNOLOGY} (current Ver.1 supported value; VDD/VSS implicit)"
        )
        .unwrap();
    } else {
        s.push_str("  physical support: none (core-only)\n");
    }
    Ok(s)
}

fn init(args: Init) -> Result<String, String> {
    let dis = project::disassembly(&args.dis)?;
    let mut names = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    for (name, n) in &args.io {
        if !names.insert(name.as_str()) {
            return Err("duplicate --io names are not allowed".into());
        }
        if !numbers.insert(n) {
            return Err(
                "the same BIO GPIO cannot be assigned to more than one external pin".into(),
            );
        }
    }
    if !names.contains(args.clock.as_str()) {
        return Err(format!(
            "--clock '{}' is not among declared --io names: {names:?}",
            args.clock
        ));
    }
    let name = args
        .name
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| project_name(&dis.file_stem().unwrap_or_default().to_string_lossy()));
    let config = match &args.config {
        Some(p) => project::absolute(p)?,
        None => dis.with_file_name("bio2rtl.toml"),
    };
    let mut toml = format!(
        "schema = \"{SCHEMA}\"\nprogram = {}\nname = {}\n\n",
        quoted(&dis.file_name().unwrap_or_default().to_string_lossy()),
        quoted(&name)
    );
    for (n, g) in &args.io {
        writeln!(toml, "[[io]]\nname = {}\ngpio = {g}\n", quoted(n)).unwrap();
    }
    writeln!(
        toml,
        "[clock]\nmode = \"{CLOCK_MODE}\"\nsource = {}",
        quoted(&args.clock)
    )
    .unwrap();
    if !args.core_only {
        writeln!(toml, "\n[physical_support]\ntechnology = \"{TECHNOLOGY}\"").unwrap();
    }
    let table = toml::from_str(&toml).map_err(|e| format!("{}: {e}", config.display()))?;
    project::Project::parse(&table).map_err(|e| format!("{}: {e}", config.display()))?;
    fs::create_dir_all(config.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(!args.force)
        .create(args.force)
        .truncate(args.force)
        .open(&config)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                format!(
                    "config already exists: {} (use --force to overwrite)",
                    config.display()
                )
            } else {
                format!("{}: {e}", config.display())
            }
        })?;
    file.write_all(toml.as_bytes()).map_err(|e| e.to_string())?;
    let mut s = format!("CREATED: {}\n", config.display());
    for (n, g) in &args.io {
        let suffix = if *n == args.clock {
            " [clock source]"
        } else {
            ""
        };
        writeln!(s, "  {n}: BIO GPIO{g}{suffix}").unwrap();
    }
    if args.core_only {
        s.push_str("  physical support: core-only\n");
    } else {
        writeln!(
            s,
            "  physical support: {TECHNOLOGY}; power pins VDD/VSS are implicit"
        )
        .unwrap();
    }
    writeln!(s, "NEXT: bio2rtl {}", dis.display()).unwrap();
    Ok(s)
}

fn diagnostic(result: Result<String, String>) -> std::process::ExitCode {
    match result {
        Ok(report) => {
            print!("{report}");
            std::process::ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            std::process::ExitCode::FAILURE
        }
    }
}

pub fn run(args: &[OsString]) -> Option<std::process::ExitCode> {
    let mut exit_status = 0u8;
    let result = match args.first().and_then(|a| a.to_str()) {
        Some("encode-correlated-group") => crate::correlated_state::apply::run(args),
        Some("verify-correlated-group") => crate::correlated_state::verify::run(args),
        Some("analyze-history-sharing") => crate::history::run(args),
        Some("analyze-observed-state") => crate::observation_specialization::run(args),
        Some("analyze-observed-packed-bits") => {
            crate::architecture::observation_bits::production::run(args)
        }
        Some("elide-observed-packed-bits") => {
            crate::observation_specialization::apply::packed::run(args)
        }
        Some("apply-shift-projection") => {
            crate::observation_specialization::projection::apply::run(args).map(
                |(report, status)| {
                    exit_status = status;
                    report
                },
            )
        }
        Some("analyze-shift-projection") => {
            crate::observation_specialization::projection::run(args).map(|(report, status)| {
                exit_status = status;
                report
            })
        }
        Some("compare-structural-netlists") => {
            crate::structural_sv::verify::pair::run(args).map(|(report, status)| {
                exit_status = status;
                report
            })
        }
        Some("verify-generic-structural") => {
            crate::structural_sv::verify::run(args).map(|(report, status)| {
                exit_status = status;
                report
            })
        }
        Some("analyze-full-boolean-sv-resub") => {
            return Some(diagnostic(crate::structural_sv::resub::run(args)));
        }
        Some("map-tr1um-structural-sv") => {
            return Some(diagnostic(crate::structural_sv::historical::run(
                args,
                crate::structural_sv::Mapping::Direct,
            )));
        }
        Some("map-tr1um-structural-sv-v2") => {
            return Some(diagnostic(crate::structural_sv::historical::run(
                args,
                crate::structural_sv::Mapping::Canonical,
            )));
        }
        Some("map-tr1um-structural-sv-v3") => {
            return Some(diagnostic(crate::structural_sv::historical::run(
                args,
                crate::structural_sv::Mapping::Polarity,
            )));
        }
        Some("map-generic-structural") => crate::structural_sv::run(args),
        Some("factor-shift-clear") => crate::observation_specialization::recurrence::run(args),
        Some("elide-observed-state") => crate::observation_specialization::apply::run(args),
        Some("analyze-bit-liveness") => crate::bit_liveness::run(args),
        Some("elide-unused-high-bits") => crate::bit_liveness::apply::run(args),
        Some("apply-shared-counter") => crate::counter_ownership::apply::run(args),
        Some("share-history-storage") => crate::history::apply::run(args),
        Some("directed-event-model") => {
            crate::event_sim::scenarios::directed(args).map(|(report, status)| {
                exit_status = status;
                report
            })
        }
        Some("verify-history-model") => crate::history::model::run(args),
        Some("verify-history-structure") => crate::history::structure::run(args),
        Some("analyze-correlated-groups") => crate::correlated_state::run(args),
        Some("remove-unused-decodes") => crate::phase_elision::decode::run(args),
        Some("phase-elision-analysis") => crate::phase_elision::run(args),
        Some("inspect-sampled-phase-elision") => {
            return Some(diagnostic(crate::phase_elision::sampled(args)));
        }
        Some("inspect-sampled-counter") => match crate::counter_ownership::sampled::run(args) {
            Ok((report, status)) => {
                exit_status = status;
                Ok(report)
            }
            Err(reason) => return Some(diagnostic(Err(reason))),
        },
        Some("inspect-packed-observation") => {
            return Some(diagnostic(
                crate::architecture::observation_bits::diagnostic(args),
            ));
        }
        Some("apply-phase-elision") => crate::phase_elision::apply::run(args),
        Some("analyze-derived-state") => crate::derived_state::run(args),
        Some("apply-derived-state") => crate::derived_state::apply(args),
        Some("verify-derived-state") => crate::derived_state::verify(args),
        Some("prove-load-hold") => crate::architecture::maturation::prove_load_hold(args),
        Some("prove-direct-and-observation") => crate::architecture::maturation::run(args),
        Some("recover-physical-inventory") => crate::architecture::inventory::run(args),
        Some("materialize-event-relation") => crate::materialization::run(args),
        Some("verify-event-relation") => crate::materialization::verify(args),
        Some("sampled-frontend") => crate::edge_model::frontend::run(args),
        Some("semantic-frontend") => return Some(crate::edge_model::frontend::standalone(args)),
        Some("recover-event-scheduler") => crate::scheduler_recovery::run(args),
        Some("emit-event-sv") => crate::event_sv::run(args),
        Some("minimize-joint-guards") => crate::guard_minimization::semantic::minimize(args),
        Some("verify-joint-guards") => crate::guard_minimization::semantic::verify(args),
        Some("minimize-guard-cubes") => crate::guard_minimization::minimize(args),
        Some("verify-guard-cubes") => crate::guard_minimization::verify(args),
        Some("analyze-abstract-storage") => crate::abstract_storage::analysis::run(args),
        Some("annotate-abstract-storage") => crate::abstract_storage::annotate(args),
        Some("verify-abstract-storage") => crate::abstract_storage::verify(args),
        Some("pack-constant-bits") => crate::abstract_storage::pack(args),
        Some("minimize-event-expressions") => crate::expression_minimization::optimize(args),
        Some("verify-event-expressions") => crate::expression_minimization::verify(args),
        Some("production") => crate::production::run(args),
        Some("counter-ownership") => crate::counter_ownership::run(args),
        Some("legal-event-product") => crate::legal_product::run(args),
        Some("joint-control-domain") => crate::joint_domain::run(args),
        Some("attach-storage-plan") => crate::storage_plan::run(args),
        Some("behavioral-direct-table") => crate::direct_table::run(args),
        Some("behavioral-quotient") => crate::behavioral_quotient::run(args),
        Some("analyze-sampling") => crate::timing::sampling::run(args).map(|(report, status)| {
            exit_status = status;
            report
        }),
        Some("analyze-timing") => {
            let args = Check::parse_from(args);
            (|| {
                let dis = project::disassembly(&args.dis)?;
                let cfg = project::validate_pair(
                    &dis,
                    &project::config_for(&dis, args.config.as_deref())?,
                )?;
                let analysis = crate::timing::analyze_path(&dis)?;
                serde_json::to_string_pretty(&serde_json::json!({"mode":cfg.mode,"requirements":cfg.timing,"analysis":analysis})).map_err(|e| e.to_string())
            })()
        }
        Some("report-hardware") => crate::deploy::report_hardware(args),
        Some("spec") => crate::spec::run(args),
        Some("deploy") => crate::deploy::run(args),
        Some("analyze-retirement") => crate::word_updates::gpio::instruction_rules(args),
        Some("prepare-imem") => crate::host_image::run(args),
        Some("analyze-gpio") => crate::word_updates::gpio::run(args),
        Some("analyze-updates") => crate::word_updates::run(args),
        Some("check") => check(Check::parse_from(args)),
        Some("run-bio-sim-example") => crate::bio_sim_examples::run(args),
        Some("prepare-local-models") => crate::local_models::run(args),
        Some("generate-i2c-benchmark") => crate::benchmark::run(args),
        Some("benchmark") => benchmark(Benchmark::parse_from(args)),
        Some("init") => init(Init::parse_from(args)),
        Some("build") => crate::build_cli::build(crate::build_cli::parse(&args[1..])),
        Some(
            "lower"
            | "check-example-signals"
            | "semantic-workspace"
            | "recover-architecture"
            | "core-certificates"
            | "storage-relations"
            | "architecture-certificates"
            | "dynamic-certificates"
            | "logic-service"
            | "edge-model"
            | "semantic-ssa"
            | "prepare"
            | "register-ssa"
            | "state-ssa"
            | "optimize-ssa"
            | "recover-state"
            | "recover-frontend"
            | "io-intent"
            | "core-interface"
            | "report-core-interface"
            | "physical-support"
            | "report-physical-support"
            | "compile-workspace"
            | "read-config"
            | "emit-verilog"
            | "export-core"
            | "route-core"
            | "export-fullchip"
            | "verify-core"
            | "verify-fullchip",
        ) => return None,
        _ => crate::build_cli::build(crate::build_cli::parse(args)),
    };
    Some(match result {
        Ok(s) => {
            print!("{s}");
            std::process::ExitCode::from(exit_status)
        }
        Err(e) => {
            eprintln!("bio2rtl: ERROR: {e}");
            std::process::ExitCode::from(2)
        }
    })
}

pub(crate) fn manifest_text(
    dis: &Path,
    config: &Path,
    cfg: &project::Project,
    build_dir: &Path,
    output_dir: &Path,
    no_verify: bool,
) -> Result<String, String> {
    let hash = |p: &Path| crate::file_hash::sha256(p).map_err(|e| format!("{}: {e}", p.display()));
    let pin_proof = if cfg.timing.sample_filter.is_some() {
        "PASS_SAMPLE_FILTER_PROFILE"
    } else if cfg.timing.cycle_gpio.is_some() {
        "PASS_CYCLE_GPIO_PROFILE"
    } else if cfg.timing.autonomous_pwm.is_some() {
        "PASS_AUTONOMOUS_PROFILE"
    } else {
        "NOT_RUN"
    };
    let manifest = serde_json::json!({
        "bio2rtl_version":env!("CARGO_PKG_VERSION"),
        "project":cfg.name,"status":"PASS",
        "input_dis":dis,"input_dis_sha256":hash(dis)?,
        "config":config,"config_sha256":hash(config)?,
        "build_dir":build_dir,"xschem_dir":output_dir,"verified":!no_verify,
        "verification":{"generated_artifacts":if no_verify {"NOT_RUN"} else {"PASS"},"independent_bio_pin_equivalence":pin_proof},
        "user_toml_contains_internal_nets":false,
    });
    let text = format!(
        "{}\n",
        ascii_json(&serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?)
    );
    Ok(text)
}

#[derive(Parser)]
#[command(
    name = "bio2rtl benchmark",
    about = "Generate the directed Xschem electrical benchmark for a compiled project."
)]
struct Benchmark {
    dis: PathBuf,
    #[arg(short, long)]
    config: Option<PathBuf>,
    #[arg(long, default_value = "build")]
    build_dir: PathBuf,
}
fn benchmark(args: Benchmark) -> Result<String, String> {
    let dis = project::disassembly(&args.dis)?;
    let cfg = project::validate_pair(&dis, &project::config_for(&dis, args.config.as_deref())?)?;
    let build = project::absolute(&args.build_dir)?;
    let dir = build.join("xschem");
    let required = [
        build.join("physical_dhir_v18_stage7.json"),
        build.join("io_report.json"),
        dir.join(format!("{}_fullchip.sym", cfg.name)),
    ];
    let missing: Vec<_> = required
        .iter()
        .filter(|p| !p.is_file())
        .map(|p| p.display().to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "benchmark requires a completed full-chip build. Run `bio2rtl build PROGRAM.dis` first. Missing: {}",
            missing.join(", ")
        ));
    }
    crate::benchmark::generate(&build, &dir)?;
    Ok(format!(
        "BENCHMARK PASS: {}\n  schematic: {}\n  expected:  {}\n  stimulus: SCL PWL + SDA master open-drain NMOS gate PWL\n  observe: V(SCL), V(SDA), V(GPIO0), V(GPIO1)\n",
        cfg.name,
        dir.join(format!("{}_i2c_benchmark.sch", cfg.name))
            .display(),
        build
            .join("i2c_electrical_benchmark_expected.json")
            .display()
    ))
}
