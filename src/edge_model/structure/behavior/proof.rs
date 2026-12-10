//! Check single and combined source-assignment hoists on the full reference path domain.
pub(super) mod liveout;
mod report;
use super::{
    Behavior, DefinitionSites,
    barriers::{Barriers, Fusion},
};
use crate::edge_model::{
    Expr, Write,
    regions::{Edge, ReachRegion},
};
use indexmap::IndexMap;
use serde::Serialize;
use std::collections::{BTreeMap as Map, BTreeSet as Set, HashMap};

type Pair = (usize, usize);
type Edges = IndexMap<Pair, Vec<usize>>;
type Assign<'a> = (&'a str, &'a Expr);

pub(crate) struct ProvenWrites<'a> {
    pub(crate) blocks: Map<usize, Vec<Assign<'a>>>,
    pub(crate) edges: Map<Pair, Vec<Assign<'a>>>,
}

struct Rule<'a> {
    register: &'a str,
    family: usize,
    kind: &'static str,
    expr: &'a Expr,
    key: String,
    count: usize,
    site: Option<usize>,
    value: Option<usize>,
}
pub(in crate::edge_model) struct Hoists<'a> {
    rules: Vec<Rule<'a>>,
    original: Edges,
    num_families: usize,
}
impl<'a> Behavior<'a> {
    pub(in crate::edge_model) fn hoists(
        &self,
        sites: &DefinitionSites,
        writes: &'a [Write],
    ) -> Hoists<'a> {
        let mut rules = Vec::new();
        let mut ids = HashMap::new();
        for (family, (name, group)) in self.rules.iter().enumerate() {
            for r in group {
                let id = rules.len();
                let def = sites.for_expression(name, r.expression);
                let site = if let [b] = def
                    && r.edges.len() > 1
                {
                    Some(*b)
                } else {
                    None
                };
                let value =
                    (!matches!(r.expression,Expr::State{state_family} if state_family==name))
                        .then_some(id);
                rules.push(Rule {
                    register: name,
                    family,
                    kind: r.kind(),
                    expr: r.expression,
                    key: r.key.clone(),
                    count: r.edges.len(),
                    site,
                    value,
                });
                ids.insert((*name, r.expression), id);
            }
        }
        let mut original: Edges = IndexMap::new();
        for w in writes {
            if let Some(expr) = &w.expression {
                original
                    .entry((w.source_block, w.target_block))
                    .or_default()
                    .push(ids[&(w.family.as_str(), expr)]);
            }
        }
        Hoists {
            rules,
            original,
            num_families: self.rules.len(),
        }
    }
}
#[derive(Serialize)]
struct Candidate<'a> {
    register: &'a str,
    operation_kind: &'static str,
    expression_key: String,
    definition_block: usize,
    edge_occurrences: usize,
    equivalent: bool,
    paths_checked: usize,
    mismatches: usize,
    removable_edge_writes: usize,
    mismatch_samples: Vec<String>,
    #[serde(skip)]
    id: usize,
}
#[derive(Serialize)]
pub(in crate::edge_model) struct Proof<'a> {
    candidates: Vec<Candidate<'a>>,
    tested_candidates: usize,
    equivalent_candidates: usize,
    removable_edge_writes: usize,
    pub(in crate::edge_model) jointly_equivalent: bool,
    joint_paths_checked: usize,
    joint_mismatches: usize,
    notes: [&'static str; 3],
}
enum Step {
    Block(usize),
    Write(usize),
}
#[derive(Default)]
struct Tally {
    mismatches: usize,
    samples: Vec<String>,
}

impl<'a> Hoists<'a> {
    // Suppressing all copies of a single update can only affect its own register.
    fn single_value(
        &self,
        sequence: &[Step],
        candidate: usize,
        hoist_at: Option<usize>,
    ) -> Option<usize> {
        let rule = &self.rules[candidate];
        let mut value = None;
        for step in sequence {
            match *step {
                Step::Block(b) if Some(b) == hoist_at => value = rule.value,
                Step::Write(id) if id != candidate && self.rules[id].family == rule.family => {
                    value = self.rules[id].value;
                }
                _ => {}
            }
        }
        value
    }
    fn steps(
        &self,
        nodes: &[usize],
        path: &[Edge],
        edges: &Edges,
        sequence: &mut Vec<Step>,
        base: &mut [Option<usize>],
    ) {
        sequence.clear();
        base.fill(None);
        for (i, &b) in nodes.iter().enumerate() {
            sequence.push(Step::Block(b));
            if let Some(e) = path.get(i) {
                debug_assert_eq!(e.source, b);
                if let Some(writes) = edges.get(&(e.source, e.target)) {
                    for &id in writes {
                        base[self.rules[id].family] = self.rules[id].value;
                        sequence.push(Step::Write(id));
                    }
                }
            }
        }
    }
    pub(in crate::edge_model) fn original_proof(&self, regions: &[ReachRegion]) -> Proof<'a> {
        self.prove(&self.original, regions)
    }
    fn prove(&self, edges: &Edges, regions: &[ReachRegion]) -> Proof<'a> {
        let mut candidates: Vec<_> = self
            .rules
            .iter()
            .enumerate()
            .filter_map(|(id, r)| {
                Some(Candidate {
                    register: r.register,
                    operation_kind: r.kind,
                    expression_key: r.key.clone(),
                    definition_block: r.site?,
                    edge_occurrences: r.count,
                    equivalent: false,
                    paths_checked: 0,
                    mismatches: 0,
                    removable_edge_writes: 0,
                    mismatch_samples: Vec::new(),
                    id,
                })
            })
            .collect();
        let mut sequence = Vec::new();
        let mut base = vec![None; self.num_families];
        if !candidates.is_empty() {
            for region in regions {
                let mut local: Vec<_> = (0..candidates.len()).map(|_| Tally::default()).collect();
                let mut n = 0;
                let complete = region.visit_paths(200_000, |nodes, path| {
                    n += 1;
                    self.steps(nodes, path, edges, &mut sequence, &mut base);
                    for (c, tally) in candidates.iter().zip(&mut local) {
                        let rule = &self.rules[c.id];
                        let value = self.single_value(&sequence, c.id, Some(c.definition_block));
                        if value != base[rule.family] {
                            tally.mismatches += 1;
                            if c.mismatch_samples.len() + tally.samples.len() < 20 {
                                let path = crate::edge_model::regions::path_label(nodes);
                                tally
                                    .samples
                                    .push(format!("{}: {path} :: {}", region.name, c.register));
                            }
                        }
                    }
                });
                if !complete {
                    for c in &mut candidates {
                        c.mismatches += 1;
                    }
                    break;
                }
                for (c, t) in candidates.iter_mut().zip(local) {
                    c.paths_checked += n;
                    c.mismatches += t.mismatches;
                    c.mismatch_samples.extend(t.samples);
                }
            }
        }
        let mut passing = Set::new();
        let mut hoisted: Map<_, Vec<_>> = Map::new();
        let mut removable = 0;
        for c in &mut candidates {
            c.equivalent = c.mismatches == 0;
            if c.equivalent {
                c.removable_edge_writes = c.edge_occurrences - 1;
                removable += c.removable_edge_writes;
                passing.insert(c.id);
                hoisted.entry(c.definition_block).or_default().push(c.id);
            }
        }
        let mut joint_paths = 0;
        let mut joint_bad = 0;
        if !passing.is_empty() {
            let mut hybrid = vec![None; self.num_families];
            for region in regions {
                let (mut n, mut bad) = (0, 0);
                let complete = region.visit_paths(200_000, |nodes, path| {
                    n += 1;
                    self.steps(nodes, path, edges, &mut sequence, &mut base);
                    hybrid.fill(None);
                    for s in &sequence {
                        match *s {
                            Step::Block(b) => {
                                if let Some(ids) = hoisted.get(&b) {
                                    for &id in ids {
                                        let r = &self.rules[id];
                                        hybrid[r.family] = r.value;
                                    }
                                }
                            }
                            Step::Write(id) if !passing.contains(&id) => {
                                let r = &self.rules[id];
                                hybrid[r.family] = r.value;
                            }
                            _ => {}
                        }
                    }
                    bad += usize::from(base != hybrid);
                });
                if !complete {
                    joint_bad += 1;
                    break;
                }
                joint_paths += n;
                joint_bad += bad;
            }
        }
        Proof {
            tested_candidates: candidates.len(),
            equivalent_candidates: passing.len(),
            removable_edge_writes: removable,
            candidates,
            jointly_equivalent: joint_bad == 0,
            joint_paths_checked: joint_paths,
            joint_mismatches: joint_bad,
            notes: [
                "Only update forms with exactly one original STATE_DEF and multiple edge-exit copies are candidates.",
                "Each candidate is checked over every enumerated semantic-region CFG path against the established edge-write final-state semantics.",
                "Passing candidates are then checked jointly; no candidate is enabled merely because it looks like a shift/counter pattern.",
            ],
        }
    }
}
#[derive(Serialize)]
struct Moved<'a> {
    register: &'a str,
    operation_kind: &'static str,
    old_edge: Pair,
    new_edges: Vec<Pair>,
}
#[derive(Serialize)]
pub(in crate::edge_model) struct Retime<'a> {
    retimed_writes: Vec<Moved<'a>>,
    retimed_count: usize,
    post_retime_hoist: Proof<'a>,
    notes: [&'static str; 3],
    #[serde(skip)]
    pub(in crate::edge_model) plan: ProvenWrites<'a>,
}
impl<'a> Hoists<'a> {
    pub(in crate::edge_model) fn retime(
        &self,
        regions: &[ReachRegion],
        barriers: &Barriers,
        fusion: &Fusion,
    ) -> Retime<'a> {
        let mut moving = Set::new();
        for b in &barriers.0 {
            if b.sample_barriers.is_disjoint(&fusion.fusable) {
                continue;
            }
            for (&(source, _), ids) in &self.original {
                if b.sample_barriers.contains(&source) {
                    moving.extend(
                        ids.iter()
                            .copied()
                            .filter(|&id| self.rules[id].register == b.register),
                    );
                }
            }
        }
        let mut incoming: Map<usize, Vec<Pair>> = Map::new();
        let mut old = Set::new();
        for r in regions {
            for e in &r.edges {
                let pair = (e.source, e.target);
                if r.start_sample == Some(e.source) && fusion.fusable.contains(&e.source) {
                    old.insert(pair);
                }
                if fusion.fusable.contains(&e.target) && r.start_sample != Some(e.target) {
                    incoming.entry(e.target).or_default().push(pair);
                }
            }
        }
        let mut edges = Edges::new();
        let mut moved = Vec::new();
        for (&pair, ids) in &self.original {
            for &id in ids {
                let r = &self.rules[id];
                if moving.contains(&id) && old.contains(&pair) {
                    let dests = incoming.get(&pair.0).map_or(&[][..], Vec::as_slice);
                    for &dest in dests {
                        edges.entry(dest).or_default().push(id);
                    }
                    moved.push(Moved {
                        register: r.register,
                        operation_kind: r.kind,
                        old_edge: pair,
                        new_edges: dests.to_vec(),
                    });
                } else {
                    edges.entry(pair).or_default().push(id);
                }
            }
        }
        let proof = self.prove(&edges, regions);
        let mut blocks: Map<_, Vec<_>> = Map::new();
        let mut passing = Set::new();
        for c in proof.candidates.iter().filter(|c| c.equivalent) {
            passing.insert(c.id);
            let r = &self.rules[c.id];
            blocks
                .entry(c.definition_block)
                .or_default()
                .push((r.register, r.expr));
        }
        let mut retained = Map::new();
        for (e, ids) in edges {
            let rows: Vec<_> = ids
                .into_iter()
                .filter(|id| !passing.contains(id))
                .map(|id| (self.rules[id].register, self.rules[id].expr))
                .collect();
            if !rows.is_empty() {
                retained.insert(e, rows);
            }
        }
        Retime {
            retimed_count: moved.len(),
            retimed_writes: moved,
            post_retime_hoist: proof,
            plan: ProvenWrites {
                blocks,
                edges: retained,
            },
            notes: [
                "Only writes crossing a barrier already proven fusable are retimed to incoming barrier edges.",
                "The post-retime selective-hoist analysis is again exhaustive over all semantic-region paths of the retimed state semantics.",
                "Observational equivalence of the retime relies on the pure-barrier proof: the crossing states are neither read nor externally observed inside the barrier region.",
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edge_model::regions::EdgeKind;

    #[test]
    fn two_individually_valid_moves_can_reverse_the_last_write() {
        let a = Expr::Const { value: 2.into() };
        let b = Expr::Const { value: 3.into() };
        let rules = [(0, &a, 2), (1, &b, 1)].map(|(id, expr, site)| Rule {
            register: "counter",
            family: 0,
            kind: "LOAD_CONST",
            expr,
            key: expr.python_key(),
            count: 2,
            site: Some(site),
            value: Some(id),
        });
        let hoists = Hoists {
            rules: rules.into(),
            num_families: 1,
            original: IndexMap::from([((0, 1), vec![0, 0]), ((3, 4), vec![1, 1])]),
        };
        let region = ReachRegion {
            name: "ENTRY".into(),
            start_sample: None,
            blocks: (0..=4).collect(),
            edges: (0..4)
                .map(|b| Edge {
                    source: b,
                    target: b + 1,
                    kind: EdgeKind::Goto,
                })
                .collect(),
            terminal_blocks: Set::from([4]),
            exit_samples: Set::new(),
        };
        let proof = hoists.original_proof(&[region]);
        assert_eq!(proof.equivalent_candidates, 2);
        assert_eq!(proof.joint_paths_checked, 1);
        assert_eq!(proof.joint_mismatches, 1);
        assert!(!proof.jointly_equivalent);
    }
}
