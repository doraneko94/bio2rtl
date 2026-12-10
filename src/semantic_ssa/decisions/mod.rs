//! Build hardware decision graphs from the ordered tests and register updates on each path.
mod feasibility;
mod reduce;
mod reports;
mod trace;
use super::{
    Id, Map, Model, Report, Result, Set, TransitionInputs, TransitionOutputs,
    event_classes::labels::Labels, executor::expression::Symbol,
};
use crate::edge_model::regions::Edge;
use indexmap::IndexSet;
use std::cell::OnceCell;
use trace::{Branches, Env, Sequence};
type Label = (usize, bool);
#[derive(Default)]
struct Group {
    software: usize,
    traces: Vec<(Sequence, usize)>,
    constants: OnceCell<Set<usize>>,
}
impl Group {
    fn constants(&self) -> &Set<usize> {
        self.constants.get_or_init(|| {
            let mut values: Map<usize, (usize, u8)> = Map::new();
            for (seq, _) in &self.traces {
                let mut seen = Set::new();
                for &(p, v) in seq {
                    let row = values.entry(p).or_default();
                    row.0 += usize::from(seen.insert(p));
                    row.1 |= if v { 2 } else { 1 };
                }
            }
            values
                .into_iter()
                .filter_map(|(k, (count, mask))| {
                    (count == self.traces.len() && mask != 3).then_some(k)
                })
                .collect()
        })
    }
}
struct Path {
    nodes: Vec<usize>,
    edges: Vec<Edge>,
    pairs: Vec<(usize, usize)>,
    writes: Vec<(usize, usize)>,
}
pub(super) struct Decisions<'a> {
    keys: IndexSet<String>,
    physical: Vec<String>,
    vectors: Map<Vec<&'a str>, Group>,
    core: Map<Vec<&'a str>, Group>,
    pub root_paths: usize,
    pub fused_paths: usize,
    pub contradictions: Vec<(Vec<&'a str>, Vec<String>)>,
    root_truncated: bool,
    continuation_truncated: Option<String>,
}
fn pairs(edges: &[Edge]) -> Vec<(usize, usize)> {
    edges.iter().map(|e| (e.source, e.target)).collect()
}
fn ordered<'a>(groups: &'a Map<Vec<&str>, Group>) -> Vec<(&'a Vec<&'a str>, &'a Group)> {
    let mut list: Vec<_> = groups.iter().collect();
    list.sort_by(|(a, g), (b, h)| h.software.cmp(&g.software).then(a.cmp(b)));
    list
}
impl<'a> Decisions<'a> {
    pub(super) fn gather(
        region_name: &str,
        input: &TransitionInputs<'a>,
        model: &Model,
        regs: &Set<String>,
        out: &TransitionOutputs,
        polling: Option<&Report>,
    ) -> Result<Self> {
        let region = input
            .regions
            .iter()
            .find(|r| r.name == region_name)
            .ok_or_else(|| format!("KeyError: '{region_name}'"))?;
        let want_vector = out.vector_dags();
        let want_core = out.core_dags();
        let labels = Labels::new(
            model,
            region,
            input
                .events
                .iter()
                .map(|e| (e.event_id.as_str(), &e.detector_blocks, &e.success_targets)),
            polling,
        );
        let mut comp = input.design.composition();
        let prio = input
            .design
            .write_order(region_name)
            .ok_or("missing root region")?;
        let mut cache = Map::new();
        let mut continuation_truncated = None;
        for &sample in &input.transparent_samples {
            let name = format!("SAMPLE_BB{sample:03}");
            let r = input
                .regions
                .iter()
                .find(|r| r.name == name)
                .ok_or_else(|| format!("KeyError: '{name}'"))?;
            let order = input
                .design
                .write_order(&name)
                .ok_or("missing continuation graph")?;
            let mut paths = Vec::new();
            if !r.visit_paths(200_000, |nodes, edges| {
                let pairs = pairs(edges);
                let writes = comp.ordered_writes(&pairs, &order);
                paths.push(Path {
                    nodes: nodes.to_vec(),
                    edges: edges.to_vec(),
                    pairs,
                    writes,
                });
            }) && continuation_truncated.is_none()
            {
                continuation_truncated = Some(name);
            }
            cache.insert(sample, paths);
        }
        let mut branch = Branches::new(
            model,
            input.definitions.ok_or("missing original assignments")?,
            regs,
            want_core,
        );
        let mut states = IndexSet::new();
        let mut complete: IndexSet<(usize, Vec<(String, Symbol)>)> = IndexSet::new();
        let mut vectors: Map<Vec<&str>, Group> = Map::new();
        let mut core: Map<Vec<&str>, Group> = Map::new();
        let mut root_paths = 0;
        let mut fused_paths = 0;
        let mut contradictions = Vec::new();
        let finished = region.visit_paths(200_000, |nodes, edges| {
            root_paths += 1;
            let path = pairs(edges);
            let (history, phase) = labels.classify(&path);
            let vector = want_vector && !history.is_empty();
            if !vector && !want_core {
                return;
            }
            if vector {
                vectors.entry(history.clone()).or_default().software += 1;
            }
            let mut class = history.clone();
            if let Some(p) = phase {
                class.push(p);
                class.sort();
            }
            let prefix: Map<_, _> = path.iter().map(|&(a, b)| (b, a)).collect();
            let (tests, env) = branch.trace(nodes, edges, &prefix, Env::new());
            let mut initial = comp.initial();
            comp.apply(&mut initial, &comp.ordered_writes(&path, &prio));
            let target = region.path_target(nodes, &path);
            let mut finish = |tail: Option<&Path>| {
                fused_paths += 1;
                let mut state = initial.clone();
                let mut preds = prefix.clone();
                let mut vector_tests = tests.clone();
                let mut core_tests = tests.clone();
                let mut combined: Set<_> = path.iter().copied().collect();
                if let Some(tail) = tail {
                    let local: Map<_, _> = tail.pairs.iter().map(|&(a, b)| (b, a)).collect();
                    preds.extend(local.iter().map(|(&k, &v)| (k, v)));
                    combined.extend(&tail.pairs);
                    comp.apply(&mut state, &tail.writes);
                    if vector {
                        let (seq, _) = branch.trace(&tail.nodes, &tail.edges, &local, env.clone());
                        vector_tests.extend(seq);
                    }
                    if want_core {
                        let (seq, _) = branch.trace(&tail.nodes, &tail.edges, &preds, env.clone());
                        core_tests.extend(seq);
                    }
                }
                let id = states.insert_full(state).0;
                if vector {
                    let semantic = branch.resolver.semantic_outcome(&preds, &combined);
                    let outcome = complete.insert_full((id, semantic)).0;
                    vectors
                        .get_mut(&history)
                        .unwrap()
                        .traces
                        .push((vector_tests, outcome));
                }
                if let Some(bounds) = &branch.bounds {
                    let bad = bounds.contradiction(&core_tests, &branch.keys);
                    if bad.is_empty() {
                        let group = core.entry(class.clone()).or_default();
                        group.software += 1;
                        group.traces.push((core_tests, id));
                    } else if contradictions.len() < 12 {
                        contradictions.push((class.clone(), bad.into_iter().take(8).collect()));
                    }
                }
            };
            if let Some(tails) = target.and_then(|t| cache.get(&t)) {
                for tail in tails {
                    finish(Some(tail));
                }
            } else {
                finish(None);
            }
        });
        let physical = if out.dedicated_transition_core_ir.is_some() {
            states.iter().map(|state| comp.signature(state)).collect()
        } else {
            Vec::new()
        };
        Ok(Self {
            keys: branch.keys,
            physical,
            vectors,
            core,
            root_paths,
            fused_paths,
            contradictions,
            root_truncated: !finished,
            continuation_truncated,
        })
    }
    fn complete(&self, root_message: &str, tail_message: &str) -> Result<()> {
        if self.root_truncated {
            return Err(root_message.into());
        }
        if let Some(region) = &self.continuation_truncated {
            return Err(format!("{region}: {tail_message}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
