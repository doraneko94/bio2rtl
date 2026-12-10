use crate::project_cli;
use crate::{
    bitwidth, disassembly, lower, observable, prepare, register_updates, semantic_boundary, ssa,
    ssa_opt, state_recovery, width_infer,
};
use serde::Serialize;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

#[derive(Serialize)]
pub(crate) struct FrontendResult {
    pub(crate) state_ssa: ssa::SsaProgram,
    pub(crate) optimized: ssa_opt::Optimized,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) recovery: Option<state_recovery::Recovery>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observable: Option<observable::ObservableCone>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) boundaries: Option<Vec<semantic_boundary::Boundary>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    storage: Option<register_updates::Storage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) widths: Option<Widths>,
}

#[derive(Serialize)]
pub(crate) struct Widths {
    observations: bitwidth::Observations,
    pub(crate) inferred: width_infer::Inference,
    loop_bounds: crate::loop_bound::Analysis,
    pub(crate) final_state: crate::final_state::Final,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Analysis {
    Optimize,
    Recover,
    RecoverWithWidths,
}

pub(crate) fn analyze(
    dis: &disassembly::Disassembly,
    mode: Analysis,
) -> Result<FrontendResult, String> {
    let prepared = if mode == Analysis::Recover {
        prepare::prepare_frontend(dis)?
    } else {
        prepare::prepare(dis)?
    };
    let state_ssa = ssa::convert(prepared, ssa::Namespace::State)?;
    let optimized = ssa_opt::optimize(state_ssa.program.blocks.clone())?;
    let recovery = if mode != Analysis::Optimize {
        Some(state_recovery::recover(&state_ssa, &optimized.blocks)?)
    } else {
        None
    };
    let observable = recovery
        .as_ref()
        .map(|r| observable::trace(&optimized.blocks, r))
        .transpose()?;
    let boundaries = recovery
        .as_ref()
        .map(|_| semantic_boundary::analyze(&optimized.blocks));
    let storage = observable
        .as_ref()
        .map(|cone| register_updates::analyze(&optimized.blocks, cone));
    let widths = storage
        .as_ref()
        .filter(|_| mode == Analysis::RecoverWithWidths)
        .map(|s| {
            let observations = bitwidth::observe(&optimized.blocks, &s.stack_candidates);
            let inferred = width_infer::infer_machine(
                &optimized.blocks,
                &observations,
                &s.width_sources,
                dis.executable,
            );
            let loop_bounds =
                crate::loop_bound::analyze(&optimized.blocks, &inferred.bound_required_families);
            let final_state = crate::final_state::prove(
                &optimized.blocks,
                &inferred,
                &loop_bounds,
                dis.executable,
            );
            Widths {
                observations,
                inferred,
                loop_bounds,
                final_state,
            }
        });
    Ok(FrontendResult {
        state_ssa,
        optimized,
        recovery,
        observable,
        boundaries,
        storage,
        widths,
    })
}

fn run(args: &[std::ffi::OsString]) -> Result<(), String> {
    if args.first().is_some_and(|a| a == "check-example-signals") {
        print!("{}", crate::example_signals::run(args)?);
        return Ok(());
    }
    if args.len() == 1 && args[0] == "logic-service" {
        return crate::logic_service::serve(io::stdin().lock(), io::stdout().lock());
    }
    if args.first().is_some_and(|a| a == "dynamic-certificates") {
        use clap::Parser;
        #[derive(Parser)]
        struct DynamicCertificates {
            build: std::path::PathBuf,
            #[arg(long)]
            out: Option<std::path::PathBuf>,
            #[arg(long, default_value="oe", value_parser=["shared","snapshot","oe"])]
            stop_after: String,
            #[arg(long)]
            optional: bool,
        }
        let c = DynamicCertificates::parse_from(args);
        let out = crate::dynamic::output_dir(&c.build, c.out);
        print!(
            "{}",
            crate::dynamic::run(&c.build, &out, &c.stop_after, c.optional)?
        );
        return Ok(());
    }
    if args.len() == 1 && args[0] == "semantic-ssa" {
        let input = serde_json::from_reader(io::stdin().lock()).map_err(|e| e.to_string())?;
        let model = crate::semantic_ssa::build(&input)?;
        return serde_json::to_writer(io::stdout().lock(), &model).map_err(|e| e.to_string());
    }
    if args.len() == 1 && args[0] == "edge-model" {
        let input = serde_json::from_reader(io::stdin().lock()).map_err(|e| e.to_string())?;
        let model = crate::edge_model::recover(input)?;
        return serde_json::to_writer(io::stdout().lock(), &model).map_err(|e| e.to_string());
    }
    let [command, path] = args else {
        return Err(
            "usage: bio2rtl-rs check PROGRAM.dis [-c CONFIG] | init PROGRAM.dis --io NAME=GPIO --clock NAME | read-config CONFIG | <lower|prepare|register-ssa|state-ssa|optimize-ssa|recover-state> FILE.dis | emit-verilog OUTPUT.v < DHIR.json | export-core ROOT | export-fullchip ROOT".into(),
        );
    };

    let path = Path::new(path);
    match command.to_str() {
        Some(
            cmd @ ("io-intent"
            | "core-interface"
            | "report-core-interface"
            | "physical-support"
            | "report-physical-support"),
        ) => {
            use crate::interface::Mode;
            let mode = match cmd {
                "io-intent" => Mode::Intent,
                "core-interface" | "report-core-interface" => Mode::Core,
                _ => Mode::Support,
            };
            let output = crate::interface::resolve(path, mode, cmd.starts_with("report-"))?;
            return serde_json::to_writer(io::stdout().lock(), &output).map_err(|e| e.to_string());
        }
        Some("semantic-workspace") => {
            let binary = env::current_exe().map_err(|e| e.to_string())?;
            print!("{}", crate::semantic_frontend::run(path, &binary)?);
            return Ok(());
        }
        Some("recover-architecture") => {
            let config = crate::project::workspace_config(path)?;
            crate::compiler::recover_architecture(path, &config)?;
            return Ok(());
        }
        Some(cmd @ ("storage-relations" | "core-certificates")) => {
            let out = crate::dynamic::output_dir(path, None);
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let report = if cmd == "core-certificates" {
                crate::architecture::core::prove(path, &out)?
            } else {
                crate::architecture::storage::prove(path, &out)?
            };
            print!("{report}");
            return Ok(());
        }
        Some("architecture-certificates") => {
            print!("{}", crate::architecture::generate(path)?);
            return Ok(());
        }
        Some("compile-workspace") => {
            return crate::compiler::compile_workspace(path);
        }
        Some("read-config") => {
            let (table, _) = crate::project::load(path)?;
            return serde_json::to_writer(io::stdout().lock(), &table).map_err(|e| e.to_string());
        }
        Some("emit-verilog") => return crate::physical::write_verilog(io::stdin().lock(), path),
        Some(
            cmd @ ("export-core" | "route-core" | "export-fullchip" | "verify-core"
            | "verify-fullchip"),
        ) => {
            let report = match cmd {
                "export-core" => crate::xschem::export(path)?,
                "route-core" => crate::routing::export(path)?,
                "export-fullchip" => crate::fullchip::export(path)?,
                "verify-core" => crate::verify_export::core(path)?,
                _ => crate::verify_export::fullchip(path)?,
            };
            return io::stdout()
                .lock()
                .write_all(report.as_bytes())
                .map_err(|e| e.to_string());
        }
        _ => {}
    }
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let dis = disassembly::parse(&String::from_utf8_lossy(&bytes))?;
    let mut output = io::BufWriter::new(io::stdout().lock());
    match command.to_str() {
        Some("lower") => serde_json::to_writer(&mut output, &lower::lower_cfg(&dis)?),
        Some("prepare") => serde_json::to_writer(&mut output, &prepare::prepare(&dis)?),
        Some("register-ssa" | "state-ssa") => {
            let ns = if command == "register-ssa" {
                ssa::Namespace::Register
            } else {
                ssa::Namespace::State
            };
            serde_json::to_writer(&mut output, &ssa::convert(prepare::prepare(&dis)?, ns)?)
        }
        Some(cmd @ ("optimize-ssa" | "recover-state" | "recover-frontend")) => {
            let mode = match cmd {
                "optimize-ssa" => Analysis::Optimize,
                "recover-frontend" => Analysis::Recover,
                _ => Analysis::RecoverWithWidths,
            };
            let analysis = analyze(&dis, mode)?;
            serde_json::to_writer(&mut output, &analysis)
        }
        _ => {
            return Err(
                "expected subcommand lower, prepare, register-ssa, state-ssa, optimize-ssa, recover-state, emit-verilog or export-core"
                    .into(),
            );
        }
    }
    .map_err(|e| e.to_string())?;
    output
        .write_all(b"\n")
        .and_then(|()| output.flush())
        .map_err(|e| e.to_string())
}

pub fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let Some(status) = project_cli::run(&args) {
        return status;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bio2rtl-rs: {e}");
            ExitCode::FAILURE
        }
    }
}
