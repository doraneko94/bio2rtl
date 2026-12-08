//! Preserve traversal order when series of tests are visible, or reduce unordered Boolean path cubes.
use super::{Group, Label, Map, Result, Sequence, Set};
use crate::event_relation::quoted_name;
use indexmap::{IndexMap, IndexSet};
use serde::Serialize;
use std::collections::HashMap;
#[derive(Default)]
struct Branch {
    children: Map<Label, usize>,
    ends: Set<usize>,
}
pub(super) struct Trie {
    arena: Vec<Branch>,
}
impl Trie {
    pub fn new() -> Self {
        Self {
            arena: vec![Branch::default()],
        }
    }
    pub fn insert(&mut self, tests: impl IntoIterator<Item = Label>, outcome: usize) {
        let mut node = 0;
        for label in tests {
            if let Some(&child) = self.arena[node].children.get(&label) {
                node = child;
            } else {
                let child = self.arena.len();
                self.arena.push(Branch::default());
                self.arena[node].children.insert(label, child);
                node = child;
            }
        }
        self.arena[node].ends.insert(outcome);
    }
    pub fn len(&self) -> usize {
        self.arena.len()
    }
    pub fn reduce(&self, keys: &IndexSet<String>, dag: &mut Dag, strict: bool) -> Result<Ref> {
        fn descend(
            arena: &[Branch],
            at: usize,
            order: &[String],
            dag: &mut Dag,
            strict: bool,
        ) -> Result<Ref> {
            let b = &arena[at];
            let ends: Vec<_> = b.ends.iter().copied().collect();
            if b.children.is_empty() {
                if ends.len() != 1 {
                    if strict {
                        return Err(format!(
                            "dedicated transition leaf conflict: {} outcomes",
                            ends.len()
                        ));
                    }
                    dag.conflicts += 1;
                }
                return Ok(Ref::Leaf(dag.leaves.insert_full(ends).0));
            }
            let mut children: Vec<_> = b.children.iter().collect();
            children.sort_by(|((a, v), _), ((b, w), _)| (&order[*a], v).cmp(&(&order[*b], w)));
            let mut edges = Vec::new();
            for (&label, &child) in children {
                edges.push((label, descend(arena, child, order, dag, strict)?));
            }
            Ok(Ref::Node(
                dag.nodes
                    .insert_full((edges, if strict { Vec::new() } else { ends }))
                    .0,
            ))
        }
        let order: Vec<_> = keys.iter().map(|s| quoted_name(s)).collect();
        descend(&self.arena, 0, &order, dag, strict)
    }
}
#[derive(Clone, Copy, Eq, PartialEq, Hash, Debug)]
pub(super) enum Ref {
    Node(usize),
    Leaf(usize),
}
impl Ref {
    pub fn name(self) -> String {
        match self {
            Self::Leaf(i) => format!("L{i:03}"),
            Self::Node(i) => format!("N{i:03}"),
        }
    }
}
type Children = Vec<(Label, Ref)>;
#[derive(Default)]
pub(super) struct Dag {
    pub nodes: IndexSet<(Children, Vec<usize>)>,
    pub leaves: IndexSet<Vec<usize>>,
    pub conflicts: usize,
}
#[derive(Serialize)]
pub(super) struct Conflict {
    pub outcomes: usize,
    pub items: usize,
    pub common_assignments: Vec<(String, bool)>,
    pub remaining_predicates: Vec<String>,
}
type Cubes = Vec<(Sequence, usize)>;
#[derive(Default)]
pub(super) struct CubesDag {
    memo: HashMap<Cubes, Ref>,
    nodes: IndexSet<(usize, Ref, Ref)>,
    leaves: IndexSet<(bool, Vec<usize>)>,
    pub conflicts: usize,
    pub examples: Vec<Conflict>,
}
impl CubesDag {
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.nodes.len(), self.leaves.len(), self.conflicts)
    }
    pub fn new(
        group: &Group,
        constants: &Set<usize>,
        keys: &IndexSet<String>,
        consistent_only: bool,
    ) -> Self {
        let items = group
            .traces
            .iter()
            .filter_map(|(seq, outcome)| {
                let mut d = IndexMap::new();
                for &(p, v) in seq {
                    if !constants.contains(&p)
                        && d.insert(p, v).is_some_and(|old| old != v)
                        && consistent_only
                    {
                        return None;
                    }
                }
                Some((d.into_iter().collect(), *outcome))
            })
            .collect();
        let mut dag = Self::default();
        dag.reduce(items, keys);
        dag
    }
    fn reduce(&mut self, seq: Cubes, keys: &IndexSet<String>) -> Ref {
        let outs: Set<_> = seq.iter().map(|(_, o)| *o).collect();
        if outs.len() == 1 {
            return Ref::Leaf(
                self.leaves
                    .insert_full((false, outs.into_iter().collect()))
                    .0,
            );
        }
        let mut key = seq.clone();
        for (d, _) in &mut key {
            d.sort();
        }
        key.sort();
        if let Some(&v) = self.memo.get(&key) {
            return v;
        }
        let mut counts: IndexMap<usize, [usize; 2]> = IndexMap::new();
        for (tests, _) in &seq {
            for &(p, v) in tests {
                counts.entry(p).or_default()[usize::from(v)] += 1;
            }
        }
        let mut best = (0, 0);
        let mut split = None;
        for (p, [f, t]) in counts {
            let score = (t.min(f), t + f);
            if score.0 != 0 && score > best {
                best = score;
                split = Some(p);
            }
        }
        let result = if let Some(p) = split {
            let (mut yes, mut no) = (Vec::new(), Vec::new());
            for (mut d, o) in seq {
                let v = d.iter().position(|l| l.0 == p).map(|i| d.remove(i).1);
                match v {
                    Some(true) => yes.push((d, o)),
                    Some(false) => no.push((d, o)),
                    None => {
                        yes.push((d.clone(), o));
                        no.push((d, o));
                    }
                }
            }
            let a = self.reduce(yes, keys);
            let b = self.reduce(no, keys);
            if a == b {
                a
            } else {
                Ref::Node(self.nodes.insert_full((p, a, b)).0)
            }
        } else {
            self.conflicts += 1;
            if self.examples.len() < 12 {
                let mut common: Set<_> = seq
                    .first()
                    .into_iter()
                    .flat_map(|(d, _)| d.iter().copied())
                    .collect();
                let mut remaining = Set::new();
                for (d, _) in &seq {
                    common.retain(|l| d.contains(l));
                    remaining.extend(d.iter().map(|&(p, _)| keys[p].clone()));
                }
                let mut pairs: Vec<_> = common
                    .into_iter()
                    .map(|(p, v)| (keys[p].clone(), v))
                    .collect();
                pairs.sort();
                self.examples.push(Conflict {
                    outcomes: outs.len(),
                    items: seq.len(),
                    common_assignments: pairs,
                    remaining_predicates: remaining.into_iter().collect(),
                });
            }
            Ref::Leaf(
                self.leaves
                    .insert_full((true, outs.into_iter().collect()))
                    .0,
            )
        };
        self.memo.insert(key, result);
        result
    }
}
