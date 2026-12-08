//! Compare the last edge and source assignment to every register on each region path.
use super::{DefinitionWrites, Design, Map, Set};
use crate::{edge_model::Expr, semantic_ssa::Report};
use indexmap::IndexSet;
use serde_json::json;
use std::{fmt::Write, path::Path};

/// Zero is the original value of the destination, including an explicit self-copy.
pub(super) struct PathValues<'f, 'e> {
    pub(super) indices: Map<&'f str, usize>,
    pub(super) expressions: IndexSet<&'e Expr>,
}
impl<'f, 'e> PathValues<'f, 'e> {
    pub(super) fn new(families: &[&'f str]) -> Self {
        Self {
            indices: families.iter().copied().zip(0..).collect(),
            expressions: IndexSet::new(),
        }
    }
    fn value(&mut self, family: &str, expr: &'e Expr) -> usize {
        if matches!(expr, Expr::State{state_family} if state_family == family) {
            0
        } else {
            self.expressions.insert_full(expr).0 + 1
        }
    }
    pub(super) fn edge_writes(
        &mut self,
        writes: &Map<(usize, usize), Vec<&'e super::Write>>,
    ) -> Map<(usize, usize), Vec<(usize, usize)>> {
        writes
            .iter()
            .filter_map(|(&edge, writes)| {
                let updates: Vec<_> = writes
                    .iter()
                    .filter_map(|w| {
                        let &index = self.indices.get(w.family.as_str())?;
                        Some((index, self.value(&w.family, w.expression.as_ref()?)))
                    })
                    .collect();
                (!updates.is_empty()).then_some((edge, updates))
            })
            .collect()
    }
}
impl Design<'_> {
    pub(crate) fn check_definitions<'a>(
        &'a self,
        definitions: &'a DefinitionWrites,
        path: &Path,
    ) -> Result<bool, String> {
        const NOTES: [&str; 3] = [
            "For each semantic-region control path, the established edge-write priority semantics and definition-site priority semantics are symbolically evaluated.",
            "All persistent registers are compared by structural expression identity at the end of the same combinational region execution.",
            "A PASS requires zero mismatches and no path-enumeration truncation.",
        ];
        let families: Vec<_> = self.widths.keys().map(String::as_str).collect();
        let mut values = PathValues::new(&families);
        let edges = values.edge_writes(&self.writes);
        let blocks: Map<_, Vec<_>> = definitions
            .iter()
            .map(|(&b, writes)| {
                (
                    b,
                    writes
                        .iter()
                        .map(|(f, e)| (values.indices[f.as_str()], values.value(f, e)))
                        .collect(),
                )
            })
            .collect();
        let mut by_edge = vec![(0, 0); families.len()];
        let mut by_block = by_edge.clone();
        let mut total_paths = 0;
        let mut total_mismatches = 0;
        let mut truncated = false;
        let mut regions = Vec::new();
        let mut details = String::new();
        for graph in &self.graphs {
            let depths = graph.return_depths();
            let edge_order = graph.boundary_priorities(depths.as_ref());
            let block_order: Map<_, _> = graph
                .boundary_blocks(depths.as_ref())
                .into_iter()
                .zip(0..)
                .collect();
            let mut leaves = Set::new();
            let (mut paths, mut mismatches) = (0, 0);
            let mut samples = Vec::new();
            let complete = graph.region.visit_paths(200_000, |nodes, path| {
                paths += 1;
                leaves.insert(*nodes.last().unwrap());
                by_edge.fill((0, 0));
                by_block.fill((0, 0));
                for e in path {
                    let key = (e.source, e.target);
                    if let Some(writes) = edges.get(&key) {
                        apply(&mut by_edge, edge_order[&key] + 1, writes);
                    }
                }
                for b in nodes {
                    if let Some(writes) = blocks.get(b) {
                        apply(&mut by_block, block_order[b] + 1, writes);
                    }
                }
                let mut bad = families
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| by_edge[*i].1 != by_block[*i].1)
                    .map(|(_, &name)| name)
                    .peekable();
                if bad.peek().is_some() {
                    mismatches += 1;
                    if samples.len() < 12 {
                        let path = crate::edge_model::regions::path_label(nodes);
                        samples.push(format!(
                            "path {path}: {}",
                            bad.collect::<Vec<_>>().join(", ")
                        ));
                    }
                }
            });
            let name = &graph.region.name;
            let leaf_blocks = leaves.len();
            writeln!(
                details,
                "{name}: paths={paths} leaves={leaf_blocks} mismatches={mismatches} truncated={}",
                if complete { "False" } else { "True" }
            )
            .unwrap();
            for s in &samples {
                writeln!(details, "  {s}").unwrap();
            }
            regions.push(json!({"region":name,"paths_checked":paths,"leaf_blocks":leaf_blocks,"mismatches":mismatches,"truncated":!complete,"first_mismatches":samples}));
            total_paths += paths;
            total_mismatches += mismatches;
            truncated |= !complete;
        }
        let equivalent = !truncated && total_mismatches == 0;
        let mut text = format!(
            "DEFINITION-SITE BACKEND SYMBOLIC EQUIVALENCE\n{}\nequivalent          : {}\ntotal paths checked : {total_paths}\ntotal mismatches    : {total_mismatches}\n\n{details}\nNotes\n{}\n",
            "=".repeat(78),
            if equivalent { "PASS" } else { "FAIL" },
            "-".repeat(78)
        );
        for note in NOTES {
            writeln!(text, "- {note}").unwrap();
        }
        Report::from_parts(text,json!({"equivalent":equivalent,"regions":regions,"total_paths_checked":total_paths,"total_mismatches":total_mismatches,"notes":NOTES})).write(path)?;
        Ok(equivalent)
    }
}

pub(super) fn apply(last: &mut [(usize, usize)], priority: usize, writes: &[(usize, usize)]) {
    for &(family, value) in writes {
        if priority >= last[family].0 {
            last[family] = (priority, value);
        }
    }
}
