//! Visit simple paths in the reference order, with external exits after internal successors.
use super::{Edge, Map, ReachRegion, Set};

struct Frame {
    node: usize,
    next: usize,
    has_successor: bool,
}

impl ReachRegion {
    /// A path ending before a back edge returns to the starting sample.
    pub(crate) fn path_target(&self, nodes: &[usize], edges: &[(usize, usize)]) -> Option<usize> {
        edges
            .iter()
            .rev()
            .find_map(|e| self.exit_samples.contains(&e.1).then_some(e.1))
            .or_else(|| {
                self.start_sample.filter(|b| {
                    nodes.last().is_some_and(|last| {
                        self.edges
                            .range(
                                Edge {
                                    source: *last,
                                    target: *b,
                                    kind: super::EdgeKind::False,
                                }..=Edge {
                                    source: *last,
                                    target: *b,
                                    kind: super::EdgeKind::True,
                                },
                            )
                            .next()
                            .is_some()
                    })
                })
            })
    }
    fn roots(&self) -> Set<usize> {
        if let Some(start) = self.start_sample {
            return Set::from([start]);
        }
        let mut roots = self.blocks.clone();
        for e in &self.edges {
            if self.blocks.contains(&e.source) {
                roots.remove(&e.target);
            }
        }
        roots
    }
    pub(crate) fn visit_paths(
        &self,
        limit: usize,
        mut visit: impl FnMut(&[usize], &[Edge]),
    ) -> bool {
        let entry = self.start_sample.or_else(|| {
            let roots = self.roots();
            (roots.len() == 1).then(|| *roots.first().unwrap())
        });
        let Some(entry) = entry else { return true };
        let internal = |b| self.start_sample == Some(b) || self.blocks.contains(&b);
        let mut graph: Map<usize, Vec<Edge>> = Map::new();
        for &e in &self.edges {
            graph.entry(e.source).or_default().push(e);
        }
        for successors in graph.values_mut() {
            successors.sort_by_key(|e| !internal(e.target));
        }
        let mut stack = vec![Frame {
            node: entry,
            next: 0,
            has_successor: false,
        }];
        let mut nodes = vec![entry];
        let mut edges = Vec::new();
        let mut seen = Set::from([entry]);
        let mut count = 0;
        let mut emit = |nodes: &[usize], edges: &[Edge]| {
            if count == limit {
                return false;
            }
            visit(nodes, edges);
            count += 1;
            true
        };
        while let Some(frame) = stack.last_mut() {
            if let Some(edge) = graph.get(&frame.node).and_then(|v| v.get(frame.next)) {
                frame.next += 1;
                if seen.contains(&edge.target) {
                    continue;
                }
                frame.has_successor = true;
                edges.push(*edge);
                if internal(edge.target) {
                    nodes.push(edge.target);
                    seen.insert(edge.target);
                    stack.push(Frame {
                        node: edge.target,
                        next: 0,
                        has_successor: false,
                    });
                } else {
                    if !emit(&nodes, &edges) {
                        return false;
                    }
                    edges.pop();
                }
            } else {
                if !frame.has_successor && !emit(&nodes, &edges) {
                    return false;
                }
                seen.remove(&frame.node);
                stack.pop();
                nodes.pop();
                edges.pop();
            }
        }
        true
    }
}

/// Blocks that become unreachable when a particular directed edge is removed.
pub(crate) struct EdgeDominance {
    pub(crate) outgoing: Map<usize, Vec<Edge>>,
    roots: Set<usize>,
    reachable: Set<usize>,
    dominated: Map<(usize, usize), Set<usize>>,
}
impl EdgeDominance {
    pub(crate) fn new(region: &ReachRegion) -> Self {
        let mut outgoing: Map<_, Vec<_>> = Map::new();
        for &e in &region.edges {
            outgoing.entry(e.source).or_default().push(e);
        }
        let roots = region.roots();
        let reachable = Self::visit(&outgoing, &roots, None);
        Self {
            outgoing,
            roots,
            reachable,
            dominated: Map::new(),
        }
    }
    fn visit(
        outgoing: &Map<usize, Vec<Edge>>,
        roots: &Set<usize>,
        omitted: Option<(usize, usize)>,
    ) -> Set<usize> {
        let mut todo: Vec<_> = roots.iter().copied().collect();
        let mut seen = Set::new();
        while let Some(b) = todo.pop() {
            if seen.insert(b) {
                todo.extend(
                    outgoing
                        .get(&b)
                        .into_iter()
                        .flatten()
                        .filter(|e| Some((b, e.target)) != omitted)
                        .map(|e| e.target),
                );
            }
        }
        seen
    }
    pub(crate) fn blocks(&mut self, edge: (usize, usize)) -> &Set<usize> {
        self.dominated.entry(edge).or_insert_with(|| {
            let without = Self::visit(&self.outgoing, &self.roots, Some(edge));
            self.reachable.difference(&without).copied().collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge_model::regions::EdgeKind;

    #[test]
    fn path_exits_follow_internal_branches_and_the_limit_is_inclusive() {
        let region = ReachRegion {
            name: "region".into(),
            start_sample: Some(4),
            blocks: Set::from([6, 8]),
            terminal_blocks: Set::new(),
            exit_samples: Set::from([1, 3]),
            edges: [(4, 1), (4, 6), (6, 4), (6, 8), (8, 3), (8, 6)]
                .into_iter()
                .map(|(source, target)| Edge {
                    source,
                    target,
                    kind: EdgeKind::Goto,
                })
                .collect(),
        };
        let mut paths = Vec::new();
        assert!(region.visit_paths(2, |nodes, edges| {
            paths.push((nodes.to_vec(), edges.last().unwrap().target));
        }));
        assert_eq!(paths, [(vec![4, 6, 8], 3), (vec![4], 1)]);
        assert!(!region.visit_paths(1, |_, _| {}));
    }
}
