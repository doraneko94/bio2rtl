//! Produce the eleven scheduler inputs from one disassembly without crossing a process boundary.
pub(crate) mod console;
use super::{Input, physical::FamilyInput, regions::Boundaries};
use crate::{cli, disassembly, semantic_ssa::Report, ssa};
use clap::{CommandFactory, FromArgMatches, Parser};
use std::{collections::BTreeMap, ffi::OsString, fs, path::PathBuf};

#[derive(Parser)]
#[command(
    about = "Convert Baochip BIO RISC-V disassembly into application-independent semantic RTL IR"
)]
pub(super) struct Outputs {
    /// BIO .dis file.
    disassembly: PathBuf,
    /// Export digital initialization metadata and semantic reports without rendering RTL.
    #[arg(long)]
    pub(super) startup_only: bool,
    /// Output SystemVerilog or initialization metadata path.
    #[arg(short, long)]
    pub(super) output: PathBuf,
    /// Write a generic physical-state semantic diagnostic report (and a JSON sidecar) without changing RTL generation.
    #[arg(long)]
    pub(super) state_report: Option<PathBuf>,
    /// Write a generic GPIO edge-event recovery diagnostic report (and a JSON sidecar) without changing RTL generation.
    #[arg(long)]
    pub(super) event_report: Option<PathBuf>,
    /// Write a read-only diagnostic that merges multiple CFG spellings of the same physical GPIO edge into canonical hardware events.
    #[arg(long)]
    pub(super) canonical_event_report: Option<PathBuf>,
    /// Prove semantic-boundary boolean/range invariants for persistent state.
    #[arg(long)]
    pub(super) boundary_range_report: Option<PathBuf>,
    /// Write a read-only diagnostic comparing original STATE_DEF sites with edge-expanded hardware update occurrences.
    #[arg(long)]
    pub(super) definition_site_report: Option<PathBuf>,
    /// Symbolically compare established edge-write state semantics with definition-site state semantics over every semantic-region path.
    #[arg(long)]
    pub(super) definition_site_equivalence_report: Option<PathBuf>,
    /// Measure dedicated-hardware enable predicates at original state definition sites, excluding downstream CPU-control branches.
    #[arg(long)]
    pub(super) definition_guard_report: Option<PathBuf>,
    /// Write a read-only diagnostic mapping physical next-state write guards to recovered GPIO edge events and residual control predicates.
    #[arg(long)]
    pub(super) write_guard_report: Option<PathBuf>,
    /// Write a read-only Dedicated Hardware IR report that attaches canonical physical events to grouped hardware update rules.
    #[arg(long)]
    pub(super) dedicated_hardware_report: Option<PathBuf>,
    /// Write a read-only diagnostic for common-source control snapshots and priority/phase guard chains.
    #[arg(long)]
    pub(super) control_phase_report: Option<PathBuf>,
    /// Write a read-only diagnostic that canonicalizes repeated snapshot/control guard prefixes into semantic phase predicates.
    #[arg(long)]
    pub(super) canonical_phase_report: Option<PathBuf>,
    /// Normalize residual CFG predicates into hardware-expression identities.
    #[arg(long)]
    pub(super) hardware_predicate_report: Option<PathBuf>,
    /// Write event-conditioned CFG-free hardware predicate diagnostic.
    #[arg(long)]
    pub(super) event_hardware_predicate_report: Option<PathBuf>,
    /// Write a diagnostic that collapses CPU CFG paths under each canonical event by identical final persistent-state transition expressions.
    #[arg(long)]
    pub(super) event_macro_transition_report: Option<PathBuf>,
    /// Write a diagnostic that classifies event-macro control outcomes as HOLD/CONST/COPY/complex transition templates.
    #[arg(long)]
    pub(super) control_automaton_report: Option<PathBuf>,
    /// Write an exact macro-step collapse diagnostic including physical/semantic state, next sample boundary, and GPIO effects.
    #[arg(long)]
    pub(super) event_macro_full_report: Option<PathBuf>,
    /// Write an event-boundary liveness diagnostic identifying physical states that truly require values from before a canonical event.
    #[arg(long)]
    pub(super) event_liveness_report: Option<PathBuf>,
    /// Symbolically fuse transparent GPIO sample barriers and report canonical-event-to-event-wait persistent-state transitions.
    #[arg(long)]
    pub(super) hardware_event_transition_report: Option<PathBuf>,
    /// Write simultaneous event-vector macro-transition diagnostic.
    #[arg(long)]
    pub(super) event_vector_transition_report: Option<PathBuf>,
    /// Write a read-only diagnostic recovering canonical hardware-event schedules at original STATE_DEF sites before exit-edge duplication.
    #[arg(long)]
    pub(super) definition_schedule_report: Option<PathBuf>,
    /// Write a read-only Event Transition IR report that groups original STATE_DEF operations under recovered physical events, before CFG-free lowering.
    #[arg(long)]
    pub(super) event_transition_report: Option<PathBuf>,
    /// Write a read-only diagnostic that classifies persistent state by recovered physical event domain.
    #[arg(long)]
    pub(super) event_domain_report: Option<PathBuf>,
    /// Write a read-only diagnostic that attributes externally visible GPIO effects and their state dependencies to recovered events.
    #[arg(long)]
    pub(super) event_effect_report: Option<PathBuf>,
    /// Write a read-only diagnostic for composing unobservable updates across complementary physical-event phases.
    #[arg(long)]
    pub(super) event_phase_report: Option<PathBuf>,
    /// Write a proof-oriented diagnostic for eliminating unobservable intermediate state between complementary physical-event phases.
    #[arg(long)]
    pub(super) event_phase_proof_report: Option<PathBuf>,
    /// Split duplicated state updates into original operations and boundary live-out retention, then exhaustively verify guarded hoists.
    #[arg(long)]
    pub(super) liveout_hoist_report: Option<PathBuf>,
    /// Diagnose hardware-update expressions that are carried across semantic GPIO-sampling regions before persistent commit.
    #[arg(long)]
    pub(super) sample_barrier_report: Option<PathBuf>,
    /// Test definition-site hoisting only for update forms with one original definition and multiple edge-exit copies.
    #[arg(long)]
    pub(super) selective_hoist_report: Option<PathBuf>,
    /// Retime pending state updates across proven-pure sample barriers and re-run exhaustive selective-hoist equivalence.
    #[arg(long)]
    pub(super) barrier_retime_report: Option<PathBuf>,
    /// Prove whether cross-sample pending updates may be retimed across input-only straight-line sampling regions.
    #[arg(long)]
    pub(super) sample_barrier_fusion_report: Option<PathBuf>,
    /// Write a read-only Behavioral Hardware IR report that groups identical CFG-selected state updates into hardware update rules.
    #[arg(long)]
    pub(super) behavior_report: Option<PathBuf>,
    /// Write a read-only diagnostic that measures how many CFG-selected state updates collapse into application-independent hardware objects.
    #[arg(long)]
    pub(super) hardware_object_report: Option<PathBuf>,
    /// Write a read-only diagnostic that ORs exact CFG path guards for identical hardware updates and measures Boolean path collapse.
    #[arg(long)]
    pub(super) hardware_enable_report: Option<PathBuf>,
    /// Re-partition GPIO_READ software sampling into canonical hardware-event time and report transparent/startup sample regions without changing RTL.
    #[arg(long)]
    pub(super) hardware_temporal_region_report: Option<PathBuf>,
    #[command(flatten)]
    pub(super) transitions: crate::semantic_ssa::TransitionOutputs,
    /// Physical-state backend for RTL generation.
    #[arg(long, value_parser=["edge", "boundary-pruned", "defsite", "event-local", "folded", "proven-hw"])]
    backend: Option<String>,
    #[arg(skip)]
    pub(super) verbose: bool,
}

pub(crate) fn run(args: &[OsString]) -> Result<String, String> {
    let mut output = String::new();
    compile(args, &mut output)?;
    Ok(output)
}

pub(crate) fn standalone(args: &[OsString]) -> std::process::ExitCode {
    let mut output = String::new();
    let result = compile(args, &mut output);
    print!("{output}");
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            if e.starts_with("KeyError: ") {
                eprintln!("{e}");
            } else {
                eprintln!("RuntimeError: {e}");
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn compile(args: &[OsString], output: &mut String) -> Result<(), String> {
    let verbose = args.first().is_some_and(|cmd| cmd == "semantic-frontend");
    let mut command = Outputs::command();
    if verbose {
        command = command
            .infer_long_args(true)
            .args_override_self(true)
            .mut_arg("output", |a| {
                a.default_value("generated/bio2rtl_generated.sv")
                    .required(false)
            });
    } else {
        for field in [
            "state_report",
            "canonical_event_report",
            "polling_phase_event_report",
            "feasible_symbolic_executor_report",
            "semantic_state_role_report",
        ] {
            command = command.mut_arg(field, |a| a.required(true));
        }
    }
    let mut files =
        Outputs::from_arg_matches(&command.get_matches_from(args)).map_err(|e| e.to_string())?;
    files.verbose = verbose;
    let bytes = fs::read(&files.disassembly)
        .map_err(|e| format!("{}: {e}", files.disassembly.display()))?;
    let dis = disassembly::parse(&String::from_utf8_lossy(&bytes))?;
    let result = cli::analyze(&dis, cli::Analysis::RecoverWithWidths)?;
    let widths = result.widths.ok_or("missing retained-state widths")?;
    if !widths.inferred.unknown_families.is_empty() {
        return Err(format!(
            "unknown DFF widths: {}",
            widths.inferred.unknown_families.join(", ")
        ));
    }
    let final_state = widths.final_state;
    if !final_state.unproven.is_empty() {
        return Err(format!(
            "unproven persistent state: {}",
            final_state.unproven.join(", ")
        ));
    }
    let recovery = result.recovery.ok_or("missing logical states")?;
    let logical: BTreeMap<_, _> = recovery
        .families
        .iter()
        .filter(|f| f.source_kind == ssa::Namespace::State)
        .map(|f| (f.base_name.as_str(), f))
        .collect();
    let mut register_widths = BTreeMap::new();
    let mut metadata = BTreeMap::new();
    for (name, state) in final_state.states {
        register_widths.insert(
            name.clone(),
            state
                .width
                .to_string()
                .parse()
                .map_err(|e| format!("{name}: {e}"))?,
        );
        let family = logical.get(name.as_str()).copied();
        metadata.insert(name, FamilyInput::from_state(state, family));
    }
    let boundaries = result.boundaries.ok_or("missing I/O boundaries")?;
    if verbose {
        console::boundaries(output, &boundaries);
    }
    let input = Input {
        blocks: result.optimized.blocks,
        families: register_widths.keys().cloned().collect(),
        sampling_regions: Some(Boundaries::from_blocks(&boundaries)),
        register_widths: Some(register_widths),
        physical_state: Some(metadata),
        semantic_verilog: true,
    };
    super::recover_with(input, Some((result.state_ssa, &files, output)))?;
    if files.startup_only {
        *output = String::from("SEMANTIC REPORTS: PASS\n");
    } else if !verbose {
        *output = format!(
            "file                  : {}\nSystemVerilog         : {}\nSYSTEMVERILOG       : PASS\n",
            files.disassembly.display(),
            files.output.display()
        );
    }
    Ok(())
}

impl Outputs {
    pub(super) fn folded(&self) -> bool {
        self.backend.as_deref() == Some("folded")
    }
    pub(super) fn emit_definitions(&self) -> bool {
        self.backend.as_deref() == Some("defsite")
    }
    pub(super) fn proven(&self) -> bool {
        self.backend.as_deref() == Some("proven-hw")
    }
    pub(super) fn retime_requested(&self) -> bool {
        self.proven() || self.barrier_retime_report.is_some()
    }
    pub(super) fn barriers_requested(&self) -> bool {
        self.retime_requested()
            || self.sample_barrier_report.is_some()
            || self.sample_barrier_fusion_report.is_some()
    }
    pub(super) fn definition_sites_requested(&self) -> bool {
        self.emit_definitions()
            || self.transitions.decisions()
            || self.event_liveness_report.is_some()
            || self.schedules_requested()
            || self.selective_hoist_report.is_some()
            || self.liveout_hoist_report.is_some()
            || self.definition_site_equivalence_report.is_some()
            || self.barriers_requested()
            || self.definition_site_report.is_some()
            || self.transitions.feasible_symbolic_executor_report.is_some()
    }
    pub(super) fn boundary_proof_requested(&self) -> bool {
        self.transform_boundaries() || self.boundary_range_report.is_some()
    }
    pub(super) fn transform_boundaries(&self) -> bool {
        self.event_local() || self.prune_boundaries()
    }
    pub(super) fn event_local(&self) -> bool {
        self.backend.as_deref() == Some("event-local")
    }
    pub(super) fn prune_boundaries(&self) -> bool {
        self.backend.as_deref() == Some("boundary-pruned")
    }

    pub(super) fn fused_events_requested(&self) -> bool {
        self.hardware_event_transition_report.is_some()
            || self.event_vector_transition_report.is_some()
    }
    pub(super) fn history_requested(&self) -> bool {
        self.event_report.is_some()
            || self.transitions.decisions()
            || self.fused_events_requested()
            || self.transitions.class_reports()
            || self.transitions.event_vector_report.is_some()
            || self.event_macro_full_report.is_some()
            || self.event_liveness_report.is_some()
            || self.schedule_reports_requested()
            || self.hardware_temporal_region_report.is_some()
            || self.canonical_event_report.is_some()
            || self.transitions.feasible_symbolic_executor_report.is_some()
    }
    pub(super) fn schedule_reports_requested(&self) -> bool {
        self.schedules_requested()
            || self.event_effect_report.is_some()
            || self.write_guard_report.is_some()
            || self.snapshot_requested()
    }
    pub(super) fn snapshot_requested(&self) -> bool {
        self.control_phase_report.is_some() || self.canonical_phase_report.is_some()
    }
    pub(super) fn schedules_requested(&self) -> bool {
        self.dedicated_hardware_report.is_some() || self.assignment_block_reports_requested()
    }
    pub(super) fn assignment_block_reports_requested(&self) -> bool {
        self.macro_transitions_requested()
            || self.predicates_requested()
            || self.definition_guard_report.is_some()
            || self.definition_schedule_report.is_some()
            || self.event_transition_report.is_some()
            || self.event_domain_report.is_some()
            || self.phases_requested()
    }

    pub(super) fn macro_transitions_requested(&self) -> bool {
        self.event_macro_transition_report.is_some() || self.control_automaton_report.is_some()
    }
    pub(super) fn predicates_requested(&self) -> bool {
        self.hardware_predicate_report.is_some()
            || self.event_hardware_predicate_report.is_some()
            || self.transitions.event_vector_predicate_report.is_some()
    }
    pub(super) fn phases_requested(&self) -> bool {
        self.event_phase_report.is_some() || self.event_phase_proof_report.is_some()
    }

    pub(super) fn write_history(
        &self,
        physical: Option<&super::physical::Physical>,
        history: Option<&crate::semantic_ssa::events::Analysis>,
    ) -> Result<(), String> {
        if let Some(path) = &self.state_report {
            Report::write_value(&physical.ok_or("missing physical state")?.report(), path)?;
        }
        if let Some(path) = &self.event_report {
            Report::write_value(&history.ok_or("missing edge events")?.edge_report(), path)?;
        }
        if let Some(path) = &self.canonical_event_report {
            Report::write_value(
                &history
                    .ok_or("missing canonical events")?
                    .canonical_report(),
                path,
            )?;
        }
        Ok(())
    }
}
