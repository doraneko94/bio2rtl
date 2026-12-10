//! Locate source assignments under the control-flow edges required to reach them.
mod attribution;
mod dedicated;
mod definitions;
mod locations;
use crate::edge_model::Write;
use locations::{Facts, locations};
mod domains;
mod effects;
mod phase;
mod snapshot;
mod transitions;
use super::{Behavior, DefinitionSites, Map};
use crate::edge_model::gpio::Effects;
use crate::{
    edge_model::{
        frontend::Outputs,
        regions::{EdgeDominance, EdgeKind, ReachRegion},
    },
    semantic_ssa::{Report, events::Analysis},
};
use std::{collections::BTreeSet as Set, fmt::Write as _};

struct Location<'a> {
    block: usize,
    first: &'a Facts<'a>,
    scheduled: &'a Facts<'a>,
}
struct Update<'a> {
    register: &'a str,
    kind: &'static str,
    key: &'a str,
    occurrences: usize,
    sites: Vec<Location<'a>>,
}
fn common_event<'a>(events: impl Iterator<Item = &'a Set<&'a str>>) -> Option<&'a str> {
    let mut sets = events;
    let mut common = sets.next()?.clone();
    for s in sets {
        common.retain(|e| s.contains(e));
    }
    (common.len() == 1).then(|| *common.first().unwrap())
}
fn note_lines(text: &mut String, notes: &[&str]) {
    writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
    for n in notes {
        writeln!(text, "- {n}").unwrap();
    }
}
#[derive(Default)]
pub(in crate::edge_model) struct ScheduleReports {
    pub(in crate::edge_model) write_guards: Option<Report>,
    dedicated: Option<Report>,
    pub(in crate::edge_model) control_registers: Vec<String>,
    pub(in crate::edge_model) guard: Option<Report>,
    pub(in crate::edge_model) vector_sites: Vec<crate::semantic_ssa::predicates::GuardSite>,
    schedule: Option<Report>,
    transitions: Option<Report>,
    domains: Option<Report>,
    effects: Option<Report>,
    phase: Option<Report>,
    phase_proof: Option<Report>,
    control_phase: Option<Report>,
    canonical_phase: Option<Report>,
    predicates: Option<Report>,
    event_predicates: Option<Report>,
}
impl ScheduleReports {
    pub(in crate::edge_model) fn write_predicates(&self, files: &Outputs) -> Result<(), String> {
        for (report, path) in [
            (&self.predicates, &files.hardware_predicate_report),
            (
                &self.event_predicates,
                &files.event_hardware_predicate_report,
            ),
        ] {
            if let (Some(report), Some(path)) = (report, path) {
                report.write(path)?;
            }
        }
        Ok(())
    }
    pub(in crate::edge_model) fn write_snapshot(&self, files: &Outputs) -> Result<(), String> {
        for (report, path) in [
            (&self.control_phase, &files.control_phase_report),
            (&self.canonical_phase, &files.canonical_phase_report),
        ] {
            if let (Some(report), Some(path)) = (report, path) {
                report.write(path)?;
            }
        }
        Ok(())
    }
    pub(in crate::edge_model) fn write(&self, files: &Outputs) -> Result<(), String> {
        for (report, path) in [
            (&self.schedule, &files.definition_schedule_report),
            (&self.dedicated, &files.dedicated_hardware_report),
            (&self.transitions, &files.event_transition_report),
            (&self.domains, &files.event_domain_report),
            (&self.effects, &files.event_effect_report),
            (&self.phase, &files.event_phase_report),
            (&self.phase_proof, &files.event_phase_proof_report),
        ] {
            if let (Some(r), Some(p)) = (report, path) {
                r.write(p)?;
            }
        }
        Ok(())
    }
}

impl ScheduleReports {
    pub(super) fn recover(
        regions: &[ReachRegion],
        history: crate::edge_model::RecoveredEvents,
        gpio: &Effects,
        updates: &[Write],
        assignments: Option<(&Behavior, &DefinitionSites)>,
        files: &Outputs,
    ) -> Self {
        let events = history.events;
        let attribution = files.snapshot_requested()
            || files.write_guard_report.is_some()
            || files.dedicated_hardware_report.is_some();
        let mut families: Map<_, Vec<_>> = Map::new();
        if attribution {
            for w in updates.iter().filter(|w| w.expression.is_some()) {
                families
                    .entry((w.source_block, w.target_block))
                    .or_default()
                    .push(w.family.as_str());
            }
        }
        let writes = (files.event_effect_report.is_some() || files.phases_requested())
            .then(|| gpio.effect_state_reads());
        let need_guards = files.macro_transitions_requested()
            || files.predicates_requested()
            || attribution
            || writes.is_some()
            || files.definition_guard_report.is_some()
            || files.event_transition_report.is_some()
            || files.event_domain_report.is_some();
        let literals = if need_guards {
            history.model.guard_literals()
        } else {
            Map::new()
        };
        let mut targets: Set<_> = assignments
            .filter(|_| files.assignment_block_reports_requested())
            .into_iter()
            .flat_map(|(_, defs)| defs.by_form.values())
            .flat_map(|forms| forms.values().flatten().copied())
            .collect();
        targets.extend(writes.iter().flatten().map(|e| e.0));
        let facts = locations(&targets, &families, regions, events, &literals);
        let effects = writes.map(|writes| effects::Scheduled::new(writes, &facts.blocks));
        let mut reports = Self {
            effects: effects
                .as_ref()
                .filter(|_| files.event_effect_report.is_some())
                .map(|e| e.report()),
            write_guards: files
                .write_guard_report
                .as_ref()
                .map(|_| attribution::report(&facts.edges, &families)),
            ..Self::default()
        };
        if files.snapshot_requested() {
            let snapshots = snapshot::Snapshots::new(history.physical, updates, &facts.edges);
            if files.control_phase_report.is_some() {
                reports.control_phase = Some(snapshots.report());
            }
            if files.canonical_phase_report.is_some() {
                reports.canonical_phase = Some(snapshots.canonical());
            }
        }
        let Some((behavior, defs)) = assignments else {
            return reports;
        };
        if files.dedicated_hardware_report.is_some() {
            reports.dedicated = Some(dedicated::report(
                behavior,
                defs,
                &events.canonical,
                &facts.edges,
            ));
        }
        if !files.assignment_block_reports_requested() {
            return reports;
        }
        let empty = Facts::default();
        let mut rows = Vec::new();
        for (&register, rules) in &behavior.rules {
            for rule in rules {
                let sites = defs
                    .for_expression(register, rule.expression)
                    .iter()
                    .map(|&block| {
                        let regions = facts.blocks.get(&block).map_or(&[][..], Vec::as_slice);
                        let first = regions.first().unwrap_or(&empty);
                        let scheduled = regions
                            .iter()
                            .find(|f| !f.events.is_empty())
                            .unwrap_or(first);
                        Location {
                            block,
                            first,
                            scheduled,
                        }
                    })
                    .collect();
                rows.push(Update {
                    register,
                    kind: rule.kind(),
                    key: &rule.key,
                    occurrences: rule.edges.len(),
                    sites,
                });
            }
        }
        if files.transitions.event_vector_predicate_report.is_some() {
            use crate::semantic_ssa::predicates::GuardSite;
            for row in &rows {
                for site in &row.sites {
                    let facts = site.first;
                    if facts.region == Some(crate::semantic_ssa::DIAGNOSTIC_REGION) {
                        reports.vector_sites.push(GuardSite {
                            register: row.register.to_string(),
                            expression: row.key.to_string(),
                            block: site.block,
                            events: facts.events.iter().map(|n| n.to_string()).collect(),
                            literals: facts.residual.iter().map(|n| n.to_string()).collect(),
                        });
                    }
                }
            }
        }
        if files.hardware_predicate_report.is_some()
            || files.event_hardware_predicate_report.is_some()
        {
            let mut raw = Map::new();
            let mut by_event: Map<_, crate::semantic_ssa::predicates::Uses> = Map::new();
            for site in rows.iter().flat_map(|r| &r.sites) {
                let f = site.first;
                for &label in &f.residual {
                    if files.hardware_predicate_report.is_some() {
                        *raw.entry(label).or_default() += 1;
                    }
                    if files.event_hardware_predicate_report.is_some() && f.events.len() == 1 {
                        *by_event
                            .entry(*f.events.first().unwrap())
                            .or_default()
                            .entry(label)
                            .or_default() += 1;
                    }
                }
            }
            reports.predicates = files
                .hardware_predicate_report
                .as_ref()
                .map(|_| history.model.hardware_predicates(&raw));
            reports.event_predicates = files.event_hardware_predicate_report.as_ref().map(|_| {
                history
                    .model
                    .event_hardware_predicates(&by_event, &events.canonical, regions)
            });
        }
        reports.guard = files
            .definition_guard_report
            .as_ref()
            .map(|_| definitions::guards(&rows));
        reports.schedule = files
            .definition_schedule_report
            .as_ref()
            .map(|_| definitions::schedule(&rows));
        if files.macro_transitions_requested()
            || files.event_transition_report.is_some()
            || files.event_domain_report.is_some()
            || files.phases_requested()
        {
            let transitions = transitions::Transitions::new(&events.canonical, &rows);
            if files.macro_transitions_requested()
                || files.event_domain_report.is_some()
                || files.phases_requested()
            {
                let domains = transitions.domains(behavior.registers);
                if files.macro_transitions_requested() {
                    reports.control_registers = domains
                        .rows
                        .iter()
                        .filter(|r| r.active.len() > 1 && r.width.as_u64().is_some_and(|w| w <= 2))
                        .map(|r| r.register.to_owned())
                        .collect();
                }
                if files.phases_requested() {
                    let phases = phase::Phases::new(
                        &events.canonical,
                        &domains,
                        &effects.as_ref().unwrap().dependencies,
                    );
                    if files.event_phase_proof_report.is_some() {
                        reports.phase_proof =
                            Some(phases.proof(&events.canonical, domains.multi_bits()));
                    }
                    if files.event_phase_report.is_some() {
                        reports.phase = Some(phases.report());
                    }
                }
                if files.event_domain_report.is_some() {
                    reports.domains = Some(domains.report());
                }
            }
            if files.event_transition_report.is_some() {
                reports.transitions = Some(transitions.report());
            }
        }
        reports
    }
}
