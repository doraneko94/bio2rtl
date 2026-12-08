//! Summarize simultaneous events and paths that only poll the inputs.
pub(super) mod labels;
mod reports;
use super::{Map, Model, Node, Report, Result, Set, events::CanonicalEvent, systemverilog::Design};
use crate::edge_model::regions::ReachRegion;
use indexmap::IndexMap;
use labels::Labels;
type Edge = (usize, usize);
#[derive(Default)]
pub(super) struct Vector {
    pub(super) blocks: Set<usize>,
    paths: usize,
    pub(super) predecessors: Map<usize, Set<usize>>,
}
#[derive(Default)]
struct Class {
    paths: usize,
    first: Vec<usize>,
}
#[derive(Default)]
struct Waits {
    paths: usize,
    holds: usize,
    effect_free: usize,
    removable: usize,
    changes: IndexMap<String, usize>,
    signatures: IndexMap<String, usize>,
}
pub(super) struct Classes<'a> {
    region: &'a str,
    pub(super) complete: bool,
    paths: usize,
    phi: Set<usize>,
    pub(super) vectors: Map<Vec<&'a str>, Vector>,
    classes: Map<Vec<&'a str>, Class>,
    waits: Waits,
}
pub(super) struct Inspect<'a> {
    pub(super) region: &'a str,
    pub(super) original: &'a Model,
    pub(super) design: &'a Design<'a>,
    pub(super) regions: &'a [ReachRegion],
    pub(super) events: &'a [CanonicalEvent],
    pub(super) outputs: &'a super::TransitionOutputs,
}
impl<'a> Inspect<'a> {
    pub(super) fn visit(&self, model: &Model, polling: Option<&Report>) -> Result<Classes<'a>> {
        let r = self
            .regions
            .iter()
            .find(|r| r.name == self.region)
            .ok_or_else(|| format!("KeyError: '{}'", self.region))?;
        let labels = Labels::new(
            model,
            r,
            self.events
                .iter()
                .map(|e| (e.event_id.as_str(), &e.detector_blocks, &e.success_targets)),
            polling,
        );
        let include_vectors = self.outputs.vectors_requested();
        let predicates = self.outputs.event_vector_predicate_report.is_some();
        let include_epsilon = self.outputs.epsilon_transition_report.is_some();
        let include_wait = self.outputs.wait_poll_elimination_report.is_some();
        let include_partition = self.outputs.hardware_event_partition_report.is_some();
        let mut physical = (include_epsilon || include_wait).then(|| {
            (
                self.design.composition(),
                self.design
                    .write_order(self.region)
                    .expect("reach region has a design graph"),
            )
        });
        let mut outcomes: IndexMap<Vec<usize>, usize> = IndexMap::new();
        let phi = if include_vectors {
            self.original
                .expressions
                .values()
                .filter_map(|&i| match self.original.nodes[i] {
                    Node::Phi { phi_block, .. } => Some(phi_block),
                    _ => None,
                })
                .collect()
        } else {
            Set::new()
        };
        let mut result = Classes {
            region: &r.name,
            complete: false,
            paths: 0,
            phi,
            vectors: Map::new(),
            classes: Map::new(),
            waits: Waits::default(),
        };
        result.complete = r.visit_paths(200_000, |nodes, path| {
            result.paths += 1;
            let edges: Vec<Edge> = path.iter().map(|e| (e.source, e.target)).collect();
            let (mut events, phase) = labels.classify(&edges);
            if include_vectors && !events.is_empty() {
                let v = result.vectors.entry(events.clone()).or_default();
                v.paths += 1;
                if predicates {
                    v.blocks.extend(nodes);
                }
                for &(a, b) in &edges {
                    if predicates || result.phi.contains(&b) {
                        v.predecessors.entry(b).or_default().insert(a);
                    }
                }
            }
            if let Some(name) = phase {
                events.push(name);
                events.sort();
            }
            if include_partition {
                let class = result.classes.entry(events.clone()).or_default();
                if class.paths == 0 {
                    class.first.extend_from_slice(nodes);
                }
                class.paths += 1;
            }
            if !events.is_empty() {
                return;
            }
            let Some((writes, order)) = physical.as_mut() else {
                return;
            };
            let mut state = writes.initial();
            writes.apply(&mut state, &writes.ordered_writes(&edges, order));
            let waits = &mut result.waits;
            waits.paths += 1;
            let mut hold = true;
            for r in writes.changed(&state) {
                hold = false;
                *waits.changes.entry(r.to_string()).or_default() += 1;
            }
            waits.holds += usize::from(hold);
            if include_wait && !nodes.iter().any(|&b| self.design.has_effects(b)) {
                waits.effect_free += 1;
                waits.removable += usize::from(hold);
            }
            if include_epsilon {
                *outcomes.entry(state).or_default() += 1;
            }
        });
        if let Some((physical, _)) = physical {
            result.waits.signatures = outcomes
                .into_iter()
                .map(|(state, n)| (physical.signature(&state), n))
                .collect();
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests;
