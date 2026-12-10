//! Find paths where an update ceases to be live, then check its guarded move.
use super::{Edge, Hoists, Pair, ReachRegion, Serialize, Set};
use crate::{
    edge_model::{frontend::console::blocks, regions::path_label},
    event_relation::quoted_name,
    semantic_ssa::Report,
};
use serde_json::json;
use std::{fmt::Write, path::Path};

#[derive(Default)]
struct Observed {
    unsafe_count: usize,
    unsafe_leaves: Set<usize>,
    common_unsafe_edges: Option<Set<Pair>>,
    safe_nodes: Set<usize>,
    safe_edges: Set<Pair>,
}
impl Observed {
    fn intersect_unsafe_edges(&mut self, edges: Set<Pair>) {
        if let Some(common) = &mut self.common_unsafe_edges {
            common.retain(|p| edges.contains(p));
        } else {
            self.common_unsafe_edges = Some(edges);
        }
    }
    fn observe(&mut self, nodes: &[usize], edges: &[Edge], unsafe_move: bool) {
        let pairs = edges.iter().map(|e| (e.source, e.target));
        if unsafe_move {
            self.unsafe_count += 1;
            self.unsafe_leaves.insert(*nodes.last().unwrap());
            if self
                .common_unsafe_edges
                .as_ref()
                .is_none_or(|set| !set.is_empty())
            {
                self.intersect_unsafe_edges(pairs.collect());
            }
        } else {
            self.safe_nodes.extend(nodes);
            self.safe_edges.extend(pairs);
        }
    }
    fn include(&mut self, other: Self) {
        self.unsafe_count += other.unsafe_count;
        self.unsafe_leaves.extend(other.unsafe_leaves);
        if let Some(s) = other.common_unsafe_edges {
            self.intersect_unsafe_edges(s);
        }
        self.safe_nodes.extend(other.safe_nodes);
        self.safe_edges.extend(other.safe_edges);
    }
}

#[derive(Serialize)]
struct Candidate<'a> {
    #[serde(skip)]
    id: usize,
    register: &'a str,
    operation_kind: &'static str,
    definition_block: usize,
    edge_occurrences: usize,
    unsafe_paths: usize,
    kill_blocks: Set<usize>,
    kill_edges: Set<Pair>,
    guarded_equivalent: bool,
    paths_checked: usize,
    mismatches: usize,
    removable_edge_writes: usize,
    mismatch_samples: Vec<String>,
}
pub(in crate::edge_model) struct Liveouts<'a>(Vec<Candidate<'a>>);
impl<'a> Hoists<'a> {
    pub(in crate::edge_model) fn liveout(&self, regions: &[ReachRegion]) -> Liveouts<'a> {
        let ids: Vec<_> = self
            .rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.site.map(|b| (i, b)))
            .collect();
        if ids.is_empty() {
            return Liveouts(Vec::new());
        }
        let observations = || {
            (0..ids.len())
                .map(|_| Observed::default())
                .collect::<Vec<_>>()
        };
        let mut observed = observations();
        let mut complete_regions = Vec::new();
        let mut base = vec![None; self.num_families];
        let mut steps = Vec::new();
        for region in regions {
            let mut local = observations();
            let complete = region.visit_paths(200_000, |nodes, edges| {
                self.steps(nodes, edges, &self.original, &mut steps, &mut base);
                for (&(id, site), obs) in ids.iter().zip(&mut local) {
                    if nodes.contains(&site) {
                        obs.observe(
                            nodes,
                            edges,
                            self.single_value(&steps, id, Some(site))
                                != base[self.rules[id].family],
                        );
                    }
                }
            });
            if complete {
                complete_regions.push(region);
                for (all, part) in observed.iter_mut().zip(local) {
                    all.include(part);
                }
            }
        }
        let mut candidates: Vec<_> = ids
            .into_iter()
            .zip(observed)
            .map(|((id, site), obs)| {
                let rule = &self.rules[id];
                Candidate {
                    id,
                    register: rule.register,
                    operation_kind: rule.kind,
                    definition_block: site,
                    edge_occurrences: rule.count,
                    unsafe_paths: obs.unsafe_count,
                    kill_blocks: obs
                        .unsafe_leaves
                        .difference(&obs.safe_nodes)
                        .copied()
                        .collect(),
                    kill_edges: obs
                        .common_unsafe_edges
                        .unwrap_or_default()
                        .difference(&obs.safe_edges)
                        .copied()
                        .collect(),
                    guarded_equivalent: false,
                    paths_checked: 0,
                    mismatches: regions.len() - complete_regions.len(),
                    removable_edge_writes: 0,
                    mismatch_samples: Vec::new(),
                }
            })
            .collect();
        for region in complete_regions {
            region.visit_paths(200_000, |nodes, edges| {
                self.steps(nodes, edges, &self.original, &mut steps, &mut base);
                for c in &mut candidates {
                    c.paths_checked += 1;
                    let skip = nodes.iter().any(|b| c.kill_blocks.contains(b))
                        || edges
                            .iter()
                            .any(|e| c.kill_edges.contains(&(e.source, e.target)));
                    let at = (!skip).then_some(c.definition_block);
                    if self.single_value(&steps, c.id, at) != base[self.rules[c.id].family] {
                        c.mismatches += 1;
                        if c.mismatch_samples.len() < 10 {
                            let pairs: Vec<_> =
                                edges.iter().map(|e| (e.source, e.target)).collect();
                            c.mismatch_samples.push(format!(
                                "{}: {} edges={pairs:?} bad=[{}]",
                                region.name,
                                path_label(nodes),
                                quoted_name(c.register)
                            ));
                        }
                    }
                }
            });
        }
        for c in &mut candidates {
            c.guarded_equivalent =
                c.mismatches == 0 && (!c.kill_blocks.is_empty() || c.unsafe_paths == 0);
            if c.guarded_equivalent {
                c.removable_edge_writes = c.edge_occurrences - 1;
            }
        }
        Liveouts(candidates)
    }
}
impl Liveouts<'_> {
    pub(in crate::edge_model) fn write(&self, path: &Path) -> Result<(), String> {
        const NOTES: [&str; 3] = [
            "A definition is split into operation and live-out retention. Hoisting is suppressed on recovered kill paths where the computed value is not persistent at the next semantic boundary.",
            "Kill blocks are inferred only from exhaustive path comparison and then re-verified against all persistent registers.",
            "This is still a CFG-level diagnostic; kill blocks must later be lowered to semantic phase/state conditions before the dedicated backend is finalized.",
        ];
        let recovered = self.0.iter().filter(|c| c.guarded_equivalent).count();
        let removed: usize = self.0.iter().map(|c| c.removable_edge_writes).sum();
        let mut text = format!(
            "OPERATION / LIVE-OUT RECOVERY DIAGNOSTIC\n{}\ncandidates recovered : {recovered}\nremovable edge writes: {removed}\n\n",
            "=".repeat(78)
        );
        for c in &self.0 {
            let edges = c
                .kill_edges
                .iter()
                .map(|(a, b)| format!("BB{a:03}->BB{b:03}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(text,"{}: {}\n  definition       : BB{:03}\n  edge occurrences : {}\n  unsafe paths     : {}\n  kill blocks      : {}\n  kill edges       : {}\n  guarded equivalence: {} ({}/{})\n  removable writes: {}", c.register,c.operation_kind,c.definition_block,c.edge_occurrences,c.unsafe_paths,blocks(&c.kill_blocks),if edges.is_empty() {"-"} else {&edges},super::report::status(c.guarded_equivalent),c.mismatches,c.paths_checked,c.removable_edge_writes).unwrap();
            for s in &c.mismatch_samples {
                writeln!(text, "    mismatch: {s}").unwrap();
            }
            text.push('\n');
        }
        super::report::notes(&mut text, &NOTES);
        Report::from_parts(text,json!({"candidates":self.0,"recovered_candidates":recovered,"removable_edge_writes":removed,"notes":NOTES})).write(path)
    }
}
