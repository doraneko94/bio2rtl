//! Measure exact register enable conditions from the same guard DAG used for folded RTL.
mod report;
use super::{Design, Graph, Guard, Guards, Map, Pair, Result, Set};
use crate::truth_minimize::{STAR, merge_complements};
use std::path::Path;

type Cube = Vec<u8>;
type Cover = Set<Cube>;

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
enum Atom<'a> {
    Active(&'a str),
    Predicate(usize),
}
impl Atom<'_> {
    fn ordering(&self) -> String {
        match self {
            Self::Active(region) => format!("ACTIVE {region}"),
            Self::Predicate(b) => format!("PRED {b}"),
        }
    }
    fn label(&self) -> String {
        match self {
            Self::Active(region) => format!("ACTIVE({region})"),
            Self::Predicate(b) => format!("PRED(BB{b:03})"),
        }
    }
}
fn literals(cube: &[u8]) -> usize {
    cube.iter().filter(|&&v| v != STAR).count()
}
fn absorb(cubes: Cover) -> Cover {
    let mut ranked: Vec<_> = cubes.into_iter().map(|c| (literals(&c), c)).collect();
    ranked.sort_unstable_by_key(|(n, _)| *n);
    let mut kept: Vec<(usize, Cube)> = Vec::new();
    for (n, c) in ranked {
        // Distinct cubes of the same length cannot absorb one another.
        if !kept
            .iter()
            .take_while(|(m, _)| *m < n)
            .any(|(_, k)| k.iter().zip(&c).all(|(&a, &b)| a == STAR || a == b))
        {
            kept.push((n, c));
        }
    }
    kept.into_iter().map(|(_, c)| c).collect()
}
fn simplify(mut cover: Cover) -> Cover {
    loop {
        let (used, joined) = merge_complements(&cover);
        if joined.is_empty() {
            return cover;
        }
        cover.retain(|c| !used.contains(c));
        cover.extend(joined);
        cover = absorb(cover);
    }
}
fn conjunction(left: &Cover, right: &Cover) -> Cover {
    let mut products = Cover::new();
    for a in left {
        for b in right {
            let merged: Option<Cube> = a
                .iter()
                .zip(b)
                .map(|(&x, &y)| match (x, y) {
                    (STAR, v) | (v, STAR) => Some(v),
                    _ if x == y => Some(x),
                    _ => None,
                })
                .collect();
            if let Some(c) = merged {
                products.insert(c);
            }
        }
    }
    products
}
impl Guards {
    fn covers(&self, graph: &Graph, atoms: &Map<Atom, usize>) -> Result<Vec<Cover>> {
        let literal = |atom: Atom, value| {
            let mut c = vec![STAR; atoms.len()];
            c[atoms[&atom]] = value;
            Set::from([c])
        };
        let mut covers: Vec<Cover> = Vec::with_capacity(self.nodes.len());
        for guard in &self.nodes {
            let terms = match guard {
                Guard::Active => literal(Atom::Active(&graph.region.name), 1),
                Guard::Predicate(b) => literal(Atom::Predicate(*b), 1),
                Guard::Not(id) => {
                    let Guard::Predicate(b) = self.nodes[*id] else {
                        return Err("expected a negated branch predicate".into());
                    };
                    literal(Atom::Predicate(b), 0)
                }
                Guard::Or(parts) => parts
                    .iter()
                    .flat_map(|&id| covers[id].iter().cloned())
                    .collect(),
                Guard::And(parts) => {
                    let mut iter = parts.iter();
                    let mut term = iter.next().map_or_else(
                        || Set::from([vec![STAR; atoms.len()]]),
                        |&i| covers[i].clone(),
                    );
                    for &id in iter {
                        term = conjunction(&term, &covers[id]);
                    }
                    term
                }
            };
            covers.push(terms);
        }
        Ok(covers)
    }
}

#[derive(Default)]
struct EdgeCover {
    instances: usize,
    cubes: Cover,
}
impl Design<'_> {
    pub(crate) fn write_enables<'s>(
        &self,
        rules: impl Iterator<Item = (&'s str, &'static str, &'s [Pair])>,
        path: &Path,
    ) -> Result<()> {
        let mut atoms = Set::new();
        for g in &self.graphs {
            atoms.insert(Atom::Active(&g.region.name));
            for edge in &g.region.edges {
                if edge.kind != super::EdgeKind::Goto {
                    atoms.insert(Atom::Predicate(edge.source));
                }
            }
        }
        let mut atoms: Vec<_> = atoms.into_iter().collect();
        atoms.sort_by_cached_key(Atom::ordering);
        let indices = atoms.iter().copied().zip(0..).collect();
        let mut by_edge: Map<Pair, EdgeCover> = Map::new();
        for g in &self.graphs {
            let fresh;
            let guards = if let Some(guards) = &g.folded {
                guards
            } else {
                fresh = Guards::build(g)?;
                &fresh
            };
            let covers = guards.covers(g, &indices)?;
            for e in &g.region.edges {
                let pair = (e.source, e.target);
                if self.writes.contains_key(&pair) {
                    let row = by_edge.entry(pair).or_default();
                    row.instances += 1;
                    row.cubes
                        .extend(covers[guards.edges[&pair]].iter().cloned());
                }
            }
        }
        let mut rows = Vec::new();
        for (family, kind, edges) in rules {
            let mut cubes = Cover::new();
            let mut instances = 0;
            for pair in edges {
                if let Some(row) = by_edge.get(pair) {
                    instances += row.instances;
                    cubes.extend(row.cubes.iter().cloned());
                }
            }
            if instances > 0 {
                rows.push(report::Rule::new(
                    family,
                    kind,
                    edges.len(),
                    instances,
                    &atoms,
                    absorb(cubes),
                ));
            }
        }
        report::write(rows, path)
    }
}
