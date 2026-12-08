//! Evaluate all events crossed by a control path together, in the original write priority.
mod complete;
mod control;
mod liveness;
use super::{DefinitionWrites, Design, Map, Result, Set, Widths};
use crate::{
    edge_model::Expr,
    semantic_ssa::{Report, events::CanonicalEvent},
};
use indexmap::IndexSet;
use serde_json::json;
use std::{collections::HashSet, fmt::Write};

type Edge = (usize, usize);
pub(crate) struct EventReports<'a> {
    pub(crate) macro_transitions: bool,
    pub(crate) control: bool,
    pub(crate) complete: bool,
    pub(crate) liveness: Option<&'a DefinitionWrites>,
}
struct Event<'a> {
    complete: complete::Summary,
    liveness: liveness::Summary,
    truncated: bool,
    event: &'a CanonicalEvent,
    edges: Set<Edge>,
    paths: usize,
    full: HashSet<Vec<usize>>,
    control: Map<Vec<usize>, usize>,
}
pub(crate) struct Outcomes<'a> {
    registers: &'a [String],
    control_bits: usize,
    expressions: IndexSet<&'a Expr>,
    rows: Vec<Event<'a>>,
    widths: &'a Widths,
}
impl Design<'_> {
    pub(crate) fn event_outcomes<'a>(
        &'a self,
        events: &'a [CanonicalEvent],
        controls: &'a [String],
        request: EventReports,
    ) -> Outcomes<'a> {
        let mut rows: Vec<_> = events
            .iter()
            .map(|event| Event {
                event,
                edges: Set::new(),
                paths: 0,
                full: HashSet::new(),
                complete: Default::default(),
                liveness: Default::default(),
                truncated: false,
                control: Map::new(),
            })
            .collect();
        let regs: Vec<_> = if request.macro_transitions || request.complete {
            self.widths.keys().map(String::as_str).collect()
        } else {
            controls.iter().map(String::as_str).collect()
        };
        let mut values = super::equivalence::PathValues::new(&regs);
        let writes = values.edge_writes(&self.writes);
        let indices: Vec<_> = controls
            .iter()
            .map(|reg| values.indices[reg.as_str()])
            .collect();
        let mut last = vec![(0usize, 0usize); regs.len()];
        let mut complete_states = request.complete.then(|| complete::Evaluator::new(self.ssa));
        let reads = request
            .liveness
            .map(|defs| liveness::Reads::new(self, defs));
        let detailed = request.complete || reads.is_some();
        for graph in &self.graphs {
            let mut index: Map<Edge, Vec<usize>> = Map::new();
            let mut region_events = Vec::new();
            for (i, row) in rows
                .iter_mut()
                .enumerate()
                .filter(|(_, r)| r.event.region == graph.region.name)
            {
                region_events.push(i);
                for &edge in &graph.pairs {
                    if row.event.detector_blocks.contains(&edge.0)
                        && row.event.success_targets.contains(&edge.1)
                    {
                        index.entry(edge).or_default().push(i);
                        row.edges.insert(edge);
                    }
                }
            }
            if region_events.is_empty() || (index.is_empty() && !detailed) {
                continue;
            }
            let depths = graph.return_depths();
            let priorities = graph.boundary_priorities(depths.as_ref());
            let blocks = detailed.then(|| graph.boundary_blocks(depths.as_ref()));
            let complete = graph.region.visit_paths(200_000, |nodes, path| {
                let active: Set<_> = path
                    .iter()
                    .filter_map(|e| index.get(&(e.source, e.target)))
                    .flatten()
                    .copied()
                    .collect();
                if active.is_empty() {
                    return;
                }
                last.fill((0, 0));
                for e in path {
                    let edge = (e.source, e.target);
                    if let Some(updates) = writes.get(&edge) {
                        super::equivalence::apply(&mut last, priorities[&edge] + 1, updates);
                    }
                }
                let ordered_blocks = blocks
                    .as_ref()
                    .map(|order| {
                        let visited: Set<_> = nodes.iter().copied().collect();
                        order
                            .iter()
                            .copied()
                            .filter(|b| visited.contains(b))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let observed = complete_states.as_mut().map(|eval| {
                    let mut ordered: Vec<_> = path.iter().map(|e| (e.source, e.target)).collect();
                    ordered.sort_by_key(|e| priorities[e]);
                    eval.outcome(
                        self,
                        &ordered,
                        &ordered_blocks,
                        &graph.region.exit_samples,
                        &last,
                    )
                });
                let live = reads.as_ref().map(|r| r.path(&ordered_blocks));
                for i in active {
                    let row = &mut rows[i];
                    row.paths += 1;
                    if request.macro_transitions {
                        row.full.insert(last.iter().map(|(_, v)| *v).collect());
                    }
                    if let Some(key) = observed {
                        row.complete.record(key);
                    }
                    if let Some(path) = &live {
                        row.liveness.record(path);
                    }
                    if request.control || request.macro_transitions {
                        *row.control
                            .entry(indices.iter().map(|&i| last[i].1).collect())
                            .or_default() += 1;
                    }
                }
            });
            if !complete {
                for i in region_events {
                    rows[i].truncated = true;
                }
            }
        }
        let control_bits = controls
            .iter()
            .map(|f| usize::try_from(&self.widths[f]).expect("control widths are at most two"))
            .sum();
        Outcomes {
            registers: controls,
            control_bits,
            expressions: values.expressions,
            rows,
            widths: &self.widths,
        }
    }
}
impl Outcomes<'_> {
    fn truncated_event(&self, require_success: bool) -> Option<&str> {
        self.rows
            .iter()
            .find(|r| r.truncated && (!require_success || !r.edges.is_empty()))
            .map(|r| r.event.event_id.as_str())
    }
    pub(crate) fn macro_report(&self) -> Result<Report> {
        if let Some(id) = self.truncated_event(true) {
            return Err(format!("{id}: path enumeration truncated at 200000"));
        }
        const NOTES: [&str; 4] = [
            "Each canonical event selects concrete CFG paths containing one of its recovered success edges.",
            "For every selected CPU path, established edge-write priority semantics are evaluated symbolically to the semantic-region boundary.",
            "Paths with identical final persistent-state expression vectors are one macro-transition outcome even if the CPU took different downstream branches.",
            "The control projection is diagnostic only; it does not change or merge storage.",
        ];
        let (mut paths, mut full, mut control) = (0, 0, 0);
        let mut details = String::new();
        let mut rows = Vec::new();
        for r in self.rows.iter().filter(|r| !r.edges.is_empty()) {
            let (p, f, c) = (r.paths, r.full.len(), r.control.len());
            let collapse = |n| {
                if p == 0 {
                    0.0
                } else {
                    100.0 * (p - n) as f64 / p as f64
                }
            };
            let (a, b) = (collapse(f), collapse(c));
            let edges = r
                .edges
                .iter()
                .map(|(s, t)| format!("BB{s:03}->BB{t:03}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(details,"{} ({})\n  CPU paths                  : {p}\n  unique full-state outcomes : {f}\n  unique control outcomes    : {c}\n  full-state path collapse   : {a:.2}%\n  control path collapse      : {b:.2}%\n  success edges              : {edges}\n",r.event.event_id,r.event.region).unwrap();
            rows.push(json!({"event_id":r.event.event_id,"region":r.event.region,"cpu_paths":p,"unique_full_state_outcomes":f,"unique_control_outcomes":c,"full_state_collapse_pct":a,"control_collapse_pct":b,"source_success_edges":r.edges}));
            paths += p;
            full += f;
            control += c;
        }
        let regs = self.registers.join(", ");
        let mut text = format!(
            "EVENT MACRO-TRANSITION / CPU-PATH COLLAPSE DIAGNOSTIC\n{}\ncontrol projection : {}\nevent CPU paths    : {paths}\nunique full outcomes: {full}\nunique control outcomes: {control}\n\n{details}",
            "=".repeat(78),
            if regs.is_empty() { "-" } else { &regs }
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"rows":rows,"control_registers":self.registers,"total_event_cpu_paths":paths,"total_unique_full_state_outcomes":full,"total_unique_control_outcomes":control,"notes":NOTES}),
        ))
    }
}
fn notes(text: &mut String, notes: &[&str]) {
    writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
    for n in notes {
        writeln!(text, "- {n}").unwrap();
    }
}

#[cfg(test)]
mod tests;
