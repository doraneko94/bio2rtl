//! Include the destination sample, path-resolved semantic state and ordered pin effects in each outcome.
use super::{Design, Edge, IndexSet, Map, Outcomes, Report, Result, Set, notes};
use crate::{
    lower::OpKind,
    semantic_ssa::{Id, Model, Node},
};
use serde_json::json;
use std::{collections::HashSet, fmt::Write};
#[derive(Default)]
pub(super) struct Summary {
    outcomes: HashSet<usize>,
    targets: Set<Option<usize>>,
    sequences: HashSet<usize>,
}
#[derive(Clone, Copy)]
pub(super) struct Observed {
    outcome: usize,
    target: Option<usize>,
    sequence: usize,
}
impl Summary {
    pub(super) fn record(&mut self, k: Observed) {
        self.outcomes.insert(k.outcome);
        self.targets.insert(k.target);
        self.sequences.insert(k.sequence);
    }
}
#[derive(Hash, PartialEq, Eq)]
struct CompleteState {
    target: Option<usize>,
    physical: Vec<usize>,
    semantic: Vec<Id>,
    sequence: usize,
}
pub(super) struct Evaluator {
    keys: IndexSet<Node>,
    initial: Vec<Id>,
    writes: Map<Edge, Vec<(usize, Id)>>,
    sequences: IndexSet<Vec<(usize, OpKind, Id)>>,
    states: IndexSet<CompleteState>,
}
impl Evaluator {
    pub(super) fn new(ssa: &Model) -> Self {
        let mut keys = IndexSet::new();
        let mut writes: Map<Edge, Vec<(usize, Id)>> = Map::new();
        let mut initial = Vec::new();
        for (index, name) in ssa.semantic_states.iter().enumerate() {
            initial.push(
                keys.insert_full(Node::SemanticState {
                    semantic_state_name: name.clone(),
                })
                .0,
            );
            if let Some(def) = ssa.semantic_state_definitions.get(name) {
                for &(pred, id) in &def.incoming {
                    if let Ok(from) = usize::try_from(pred) {
                        writes
                            .entry((from, def.block_id))
                            .or_default()
                            .push((index, id));
                    }
                }
            }
        }
        Self {
            keys,
            initial,
            writes,
            sequences: IndexSet::new(),
            states: IndexSet::new(),
        }
    }
    pub(super) fn outcome(
        &mut self,
        design: &Design,
        path: &[Edge],
        blocks: &[usize],
        exits: &Set<usize>,
        last: &[(usize, usize)],
    ) -> Observed {
        let edges: Set<_> = path.iter().copied().collect();
        let mut memo = Map::new();
        let mut solve = |id| resolve(id, design.ssa, &edges, &mut self.keys, &mut memo);
        let mut semantic = self.initial.clone();
        let mut target = None;
        for edge in path {
            if let Some(writes) = self.writes.get(edge) {
                for &(name, id) in writes {
                    semantic[name] = solve(id);
                }
            }
            if exits.contains(&edge.1) {
                target = Some(edge.1);
            }
        }
        let mut pins = Vec::new();
        for b in blocks {
            if let Some(effects) = design.effects.get(b) {
                for &(kind, id) in effects {
                    pins.push((*b, kind, solve(id)));
                }
            }
        }
        let sequence = self.sequences.insert_full(pins).0;
        let physical = last.iter().map(|&(_, value)| value).collect();
        let outcome = self
            .states
            .insert_full(CompleteState {
                target,
                physical,
                semantic,
                sequence,
            })
            .0;
        Observed {
            outcome,
            target,
            sequence,
        }
    }
}
fn resolve(
    id: Id,
    ssa: &Model,
    edges: &Set<Edge>,
    keys: &mut IndexSet<Node>,
    memo: &mut Map<Id, Id>,
) -> Id {
    if let Some(&value) = memo.get(&id) {
        return value;
    }
    let node = match &ssa.nodes[id] {
        Node::Phi {
            phi_block,
            phi_inputs,
        } => {
            let matches: Vec<_> = phi_inputs
                .iter()
                .filter(|(p, _)| {
                    usize::try_from(*p).is_ok_and(|p| edges.contains(&(p, *phi_block)))
                })
                .map(|&(_, v)| v)
                .collect();
            match matches.as_slice() {
                [] => Node::Const { value: 0.into() },
                [v] => {
                    let value = resolve(*v, ssa, edges, keys, memo);
                    memo.insert(id, value);
                    return value;
                }
                // The complete-outcome key stores the alternative values in predecessor order.
                alternatives => Node::Phi {
                    phi_block: *phi_block,
                    phi_inputs: alternatives
                        .iter()
                        .map(|v| (0, resolve(*v, ssa, edges, keys, memo)))
                        .collect(),
                },
            }
        }
        Node::Op { operation, args } => Node::Op {
            operation: *operation,
            args: args
                .iter()
                .map(|a| resolve(*a, ssa, edges, keys, memo))
                .collect(),
        },
        leaf => leaf.clone(),
    };
    let value = keys.insert_full(node).0;
    memo.insert(id, value);
    value
}
impl Outcomes<'_> {
    pub(crate) fn complete_report(&self) -> Result<Report> {
        if let Some(id) = self.truncated_event(false) {
            return Err(format!("{id}: path enumeration truncated"));
        }
        const NOTES: [&str; 3] = [
            "Complete outcomes include physical persistent state, semantic persistent state, next semantic sample, and ordered GPIO effects.",
            "PHI expressions are resolved against each concrete CFG path before outcome comparison.",
            "Two CPU paths are merged only when every persistent/output-visible macro-step result is structurally identical.",
        ];
        let mut details = String::new();
        let mut rows = Vec::new();
        let (mut paths, mut outcomes) = (0, 0);
        for r in &self.rows {
            let p = r.paths;
            let n = r.complete.outcomes.len();
            let t = r.complete.targets.len();
            let seq = r.complete.sequences.len();
            let pct = if p == 0 {
                0.0
            } else {
                100.0 * (p - n) as f64 / p as f64
            };
            writeln!(details,"{}\n  CPU paths                  : {p}\n  complete macro outcomes    : {n}\n  exact path collapse        : {pct:.2}%\n  next-sample alternatives   : {t}\n  GPIO-effect sequences      : {seq}\n",r.event.event_id).unwrap();
            rows.push(json!({"event_id":r.event.event_id,"cpu_paths":p,"unique_complete_outcomes":n,"collapse_pct":pct,"unique_target_samples":t,"unique_gpio_effect_sequences":seq}));
            paths += p;
            outcomes += n;
        }
        let mut text = format!(
            "FULL EVENT MACRO-TRANSITION EQUIVALENCE DIAGNOSTIC\n{}\nevent CPU paths           : {paths}\nunique complete outcomes  : {outcomes}\n\n{details}",
            "=".repeat(78)
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"rows":rows,"total_event_cpu_paths":paths,"total_unique_complete_outcomes":outcomes,"notes":NOTES}),
        ))
    }
}
