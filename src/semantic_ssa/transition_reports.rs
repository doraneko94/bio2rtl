//! Emit the transition diagnostics in command order from one semantic state model.
use super::*;
use std::{
    fmt::Write,
    path::{Path, PathBuf},
};
pub(crate) struct TransitionInputs<'a> {
    pub roles: Vec<(&'a str, &'static str)>,
    pub vector_sites: &'a [predicates::GuardSite],
    pub original: &'a Model,
    pub design: &'a systemverilog::Design<'a>,
    pub definitions: Option<&'a crate::edge_model::DefinitionWrites>,
    pub regions: &'a [crate::edge_model::regions::ReachRegion],
    pub writes: &'a [crate::edge_model::Write],
    pub events: &'a [events::CanonicalEvent],
    pub transparent_samples: Set<usize>,
    pub effects: Map<usize, Vec<(String, String)>>,
}
#[derive(Default, clap::Args)]
pub(crate) struct TransitionOutputs {
    /// Write event-free epsilon transition diagnostic.
    #[arg(long)]
    pub epsilon_transition_report: Option<PathBuf>,
    /// Write reduced CFG-free hardware decision DAG diagnostic per event vector.
    #[arg(long)]
    pub event_vector_decision_dag_report: Option<PathBuf>,
    /// Write ordered CFG-free hardware decision DAG diagnostic per event vector.
    #[arg(long)]
    pub event_vector_sequence_dag_report: Option<PathBuf>,
    /// Write feasibility-pruned CFG-free dedicated hardware transition-core diagnostic.
    #[arg(long)]
    pub feasible_transition_core_report: Option<PathBuf>,
    /// Write feasibility-pruned CFG-free dedicated transition core IR JSON.
    #[arg(long)]
    pub dedicated_transition_core_ir: Option<PathBuf>,
    /// Prove wait-only polling paths are removable from dedicated hardware.
    #[arg(long)]
    pub wait_poll_elimination_report: Option<PathBuf>,
    /// Write unified history-edge/polling-phase hardware event partition diagnostic.
    #[arg(long)]
    pub hardware_event_partition_report: Option<PathBuf>,
    /// Write simultaneous recovered hardware event-vector diagnostic.
    #[arg(long)]
    pub event_vector_report: Option<PathBuf>,
    /// Write event-vector-conditioned CFG-free hardware predicate diagnostic.
    #[arg(long)]
    pub event_vector_predicate_report: Option<PathBuf>,
    /// Write polling-phase edge-event recovery diagnostic.
    #[arg(long)]
    pub polling_phase_event_report: Option<PathBuf>,
    /// Write feasibility-aware symbolic hardware executor diagnostic.
    #[arg(long)]
    pub feasible_symbolic_executor_report: Option<PathBuf>,
    /// Write transition-local semantic state role diagnostic.
    #[arg(long)]
    pub semantic_state_role_report: Option<PathBuf>,
}
impl TransitionOutputs {
    pub(crate) fn vector_dags(&self) -> bool {
        self.event_vector_decision_dag_report.is_some()
            || self.event_vector_sequence_dag_report.is_some()
    }
    pub(crate) fn core_dags(&self) -> bool {
        self.feasible_transition_core_report.is_some()
            || self.dedicated_transition_core_ir.is_some()
    }
    pub(crate) fn decisions(&self) -> bool {
        self.vector_dags() || self.core_dags()
    }
    pub(crate) fn vectors_requested(&self) -> bool {
        self.event_vector_report.is_some() || self.event_vector_predicate_report.is_some()
    }
    pub(crate) fn class_reports(&self) -> bool {
        self.epsilon_transition_report.is_some()
            || self.wait_poll_elimination_report.is_some()
            || self.hardware_event_partition_report.is_some()
    }
    fn needs_polling(&self) -> bool {
        self.class_reports()
            || self.core_dags()
            || self.feasible_symbolic_executor_report.is_some()
            || self.polling_phase_event_report.is_some()
    }
    pub(crate) fn requested(&self) -> bool {
        self.needs_polling()
            || self.vector_dags()
            || self.semantic_state_role_report.is_some()
            || self.vectors_requested()
    }
}
struct Writer<'a>(Option<&'a mut String>);
impl Writer<'_> {
    fn announce(&mut self, path: &Path, name: &str) {
        if let Some(out) = self.0.as_deref_mut() {
            writeln!(out, "{name}: {}", path.display()).unwrap();
        }
    }
    fn save(&mut self, path: &Path, name: &str, report: &Report) -> Result<()> {
        report.write(path)?;
        self.announce(path, name);
        Ok(())
    }
}
impl Input {
    pub(crate) fn write_transition_reports(
        mut self,
        state_blocks: Vec<crate::lower::IrBlock>,
        input: TransitionInputs,
        outputs: &TransitionOutputs,
        console: Option<&mut String>,
    ) -> Result<()> {
        let mut writer = Writer(console);
        let transition = if outputs.needs_polling()
            || outputs.vector_dags()
            || outputs.semantic_state_role_report.is_some()
        {
            self.blocks = state_blocks;
            self.extra_roots.clear();
            self.control_widths = None;
            self.collapse_state_versions = false;
            Some(build(&self)?)
        } else {
            None
        };
        let model = transition.as_ref().unwrap_or(input.original);
        let polling = if outputs.needs_polling() {
            let writes = input
                .writes
                .iter()
                .filter(|w| w.expression.is_some())
                .map(|w| (w.source_block, w.target_block))
                .collect();
            Some(polling::recover(model, input.regions, &writes, None)?)
        } else {
            None
        };
        // The standalone diagnostics historically inspect this named sampling region.
        // The analysis itself accepts any region; this default belongs to the command.
        let classes = (outputs.class_reports() || outputs.vectors_requested()).then(|| {
            event_classes::Inspect {
                region: DIAGNOSTIC_REGION,
                original: input.original,
                design: input.design,
                regions: input.regions,
                events: input.events,
                outputs,
            }
            .visit(model, polling.as_ref())
        });
        let classes = || {
            classes
                .as_ref()
                .expect("event class report requested")
                .as_ref()
                .map_err(Clone::clone)
        };
        let decisions = outputs.decisions().then(|| {
            decisions::Decisions::gather(
                DIAGNOSTIC_REGION,
                &input,
                model,
                &self.state_nodes,
                outputs,
                polling.as_ref(),
            )
        });
        let decisions = || {
            decisions
                .as_ref()
                .expect("decision report requested")
                .as_ref()
                .map_err(Clone::clone)
        };
        if let Some(p) = &outputs.event_vector_predicate_report {
            writer.save(
                p,
                "event-vector-predicate diagnostic",
                &classes()?.predicates(input.original, input.vector_sites)?,
            )?;
        }
        if let Some(p) = &outputs.event_vector_decision_dag_report {
            writer.save(
                p,
                "event-vector-decision-dag diagnostic",
                &decisions()?.decision_report()?,
            )?;
        }
        if let Some(p) = &outputs.epsilon_transition_report {
            writer.save(p, "epsilon-transition diagnostic", &classes()?.epsilon()?)?;
        }
        if let Some(p) = &outputs.wait_poll_elimination_report {
            writer.save(p, "wait-poll-elimination diagnostic", &classes()?.waits()?)?;
        }
        if let Some(p) = &outputs.hardware_event_partition_report {
            writer.save(
                p,
                "hardware-event-partition diagnostic",
                &classes()?.partition()?,
            )?;
        }
        if let Some(p) = &outputs.polling_phase_event_report {
            let report = polling.as_ref().expect("polling report requested");
            writer.save(p, "polling-phase-event diagnostic", report)?;
        }
        if let Some(p) = &outputs.event_vector_sequence_dag_report {
            writer.save(
                p,
                "event-vector-sequence-dag diagnostic",
                &decisions()?.sequence_report(&input.roles)?,
            )?;
        }
        if let Some(p) = &outputs.dedicated_transition_core_ir {
            crate::event_relation::write_json(p, &decisions()?.dedicated_ir(&self.state_nodes)?)?;
            writer.announce(p, "dedicated-transition-core IR");
        }
        if let Some(p) = &outputs.feasible_transition_core_report {
            writer.save(
                p,
                "feasible-transition-core diagnostic",
                &decisions()?.feasible_report()?,
            )?;
        }
        if let Some(p) = &outputs.feasible_symbolic_executor_report {
            let request =
                executor::Input::production(input.events, input.transparent_samples, input.effects);
            let report = executor::run(
                model,
                input.regions,
                input
                    .definitions
                    .ok_or("missing state writes for symbolic execution")?,
                &self.state_nodes,
                &request,
                polling
                    .as_ref()
                    .expect("symbolic execution requires polling"),
            )?;
            writer.save(p, "feasible-symbolic-executor diagnostic", &report)?;
        }
        if let Some(p) = &outputs.semantic_state_role_report {
            writer.save(p, "semantic-state-role diagnostic", &roles::analyze(model))?;
        }
        if let Some(p) = &outputs.event_vector_report {
            writer.save(p, "event-vector diagnostic", &classes()?.vectors()?)?;
        }
        Ok(())
    }
}
