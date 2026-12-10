//! Intern guard expressions for mutually shared branch conditions within one sampling interval.
mod enables;
use super::{Design, Graph, Map, Result, Set, edge, reach, values};
use crate::edge_model::regions::{Edge, EdgeKind};
use indexmap::{IndexMap, IndexSet};
use std::fmt::Write;

type Id = usize;
type Pair = (usize, usize);

#[derive(Hash, Eq, PartialEq)]
enum Guard {
    Active,
    Predicate(usize),
    Not(Id),
    And(Vec<Id>),
    Or(Vec<Id>),
}
impl Guard {
    fn children(&self) -> &[Id] {
        match self {
            Self::Not(id) => std::slice::from_ref(id),
            Self::And(v) | Self::Or(v) => v,
            _ => &[],
        }
    }
}
#[derive(Default)]
pub(super) struct Guards {
    nodes: IndexSet<Guard>,
    edges: IndexMap<Pair, Id>,
    blocks: IndexMap<usize, Id>,
    names: Vec<String>,
    order: Vec<Id>,
}
impl Guards {
    fn intern(&mut self, node: Guard) -> Id {
        self.nodes.insert_full(node).0
    }
    fn combine(&mut self, conjunction: bool, items: &[Id]) -> Id {
        let mut unique = IndexSet::new();
        for &id in items {
            match (conjunction, &self.nodes[id]) {
                (true, Guard::And(parts)) | (false, Guard::Or(parts)) => {
                    unique.extend(parts.iter().copied())
                }
                _ => {
                    unique.insert(id);
                }
            }
        }
        if unique.len() == 1 {
            return unique[0];
        }
        let parts = unique.into_iter().collect();
        self.intern(if conjunction {
            Guard::And(parts)
        } else {
            Guard::Or(parts)
        })
    }
    fn branch(&mut self, e: &Edge) -> Id {
        let base = self.blocks[&e.source];
        if e.kind == EdgeKind::Goto {
            return base;
        }
        let p = self.intern(Guard::Predicate(e.source));
        let p = if e.kind == EdgeKind::False {
            self.intern(Guard::Not(p))
        } else {
            p
        };
        self.combine(true, &[base, p])
    }
    fn build(g: &Graph) -> Result<Self> {
        let mut ir = Self::default();
        let active = ir.intern(Guard::Active);
        ir.blocks.insert(g.entry, active);
        let mut incoming: Map<usize, Vec<_>> = Map::new();
        for e in &g.region.edges {
            incoming.entry(e.target).or_default().push(e);
        }
        // Retain the insertion order of the original sorted sweep without repeatedly
        // scanning pending blocks. A predecessor with a higher ID resolves next pass.
        let mut rounds = Map::new();
        let mut order = Vec::new();
        for &b in g.blocks.iter().filter(|&&b| b != g.entry) {
            let parents = incoming
                .get(&b)
                .ok_or_else(|| format!("{}: missing inputs to BB{b:03}", g.region.name))?;
            let mut round = 0;
            for e in parents.iter().filter(|e| e.source != g.entry) {
                let prior = rounds.get(&e.source).ok_or_else(|| {
                    format!(
                        "{}: unresolved folded guard BB{:03}",
                        g.region.name, e.source
                    )
                })?;
                round = round.max(prior + usize::from(e.source >= b));
            }
            rounds.insert(b, round);
            order.push((round, b));
        }
        order.sort_unstable();
        for (_, b) in order {
            let mut paths = Vec::new();
            for e in &incoming[&b] {
                let guard = ir.branch(e);
                ir.edges.insert((e.source, e.target), guard);
                paths.push(guard);
            }
            let guard = ir.combine(false, &paths);
            ir.blocks.insert(b, guard);
        }
        for e in &g.region.edges {
            let pair = (e.source, e.target);
            if !ir.edges.contains_key(&pair) {
                let guard = ir.branch(e);
                ir.edges.insert(pair, guard);
            }
        }
        Ok(ir)
    }
    fn name_signals(&mut self, g: &Graph, written: &Set<Pair>) {
        let active = self.blocks[&g.entry];
        // Number the DAG in postorder. Shared prefixes have already been emitted.
        let mut named = IndexSet::new();
        let mut stack = Vec::new();
        let guards = g
            .region
            .edges
            .iter()
            .map(|e| (e.source, e.target))
            .filter(|e| written.contains(e))
            .map(|e| &self.edges[&e])
            .chain(self.edges.values())
            .chain(self.blocks.values());
        for &id in guards {
            stack.push((id, false));
            while let Some((id, done)) = stack.pop() {
                if id == active || named.contains(&id) {
                    continue;
                }
                if done {
                    named.insert(id);
                } else {
                    stack.push((id, true));
                    stack.extend(
                        self.nodes[id]
                            .children()
                            .iter()
                            .rev()
                            .map(|&child| (child, false)),
                    );
                }
            }
        }
        self.names.resize(self.nodes.len(), String::new());
        self.names[active].clone_from(&g.active);
        for (i, id) in named.into_iter().enumerate() {
            self.names[id] = format!("fold_guard_{}_{i}", g.token);
            self.order.push(id);
        }
    }

    pub(super) fn block(&self, b: usize) -> &str {
        &self.names[self.blocks[&b]]
    }
    pub(super) fn edge(&self, a: usize, b: usize) -> &str {
        &self.names[self.edges[&(a, b)]]
    }

    fn signals(&self, text: &mut String, g: &Graph, design: &Design) -> Result<()> {
        for &id in &self.order {
            writeln!(text, "logic {};", self.names[id]).unwrap();
        }
        for &id in &self.order {
            let expr = match &self.nodes[id] {
                Guard::Active => g.active.clone(),
                Guard::Predicate(b) => values::condition(design.ssa, *b, &design.widths, g)?,
                Guard::Not(c) => format!("!({})", self.names[*c]),
                Guard::And(v) | Guard::Or(v) => {
                    let op = if matches!(self.nodes[id], Guard::And(_)) {
                        " & "
                    } else {
                        " | "
                    };
                    format!(
                        "({})",
                        v.iter()
                            .map(|&c| self.names[c].as_str())
                            .collect::<Vec<_>>()
                            .join(op)
                    )
                }
            };
            writeln!(text, "assign {} = {expr};", self.names[id]).unwrap();
        }
        Ok(())
    }
    fn aliases(&self, text: &mut String, g: &Graph) {
        for &b in &g.region.blocks {
            let alias = reach(&g.token, b);
            writeln!(text, "logic {alias};\nassign {alias} = {};", self.block(b)).unwrap();
        }
        for e in &g.region.edges {
            let alias = edge(&g.token, e.source, e.target);
            writeln!(
                text,
                "logic {alias};\nassign {alias} = {};",
                self.edge(e.source, e.target)
            )
            .unwrap();
        }
    }
}
impl Design<'_> {
    pub(crate) fn fold(&mut self, out: &mut String) -> Result<()> {
        let written: Set<_> = self.writes.keys().copied().collect();
        let mut unique = Set::new();
        let mut count = 0;
        for g in &mut self.graphs {
            let mut guards = Guards::build(g)?;
            guards.name_signals(g, &written);
            g.folded = Some(guards);
            for e in &g.region.edges {
                let key = (e.source, e.target);
                if let Some(writes) = self.writes.get(&key) {
                    unique.insert(key);
                    count += writes.len();
                }
            }
        }
        crate::edge_model::frontend::console::heading(out, "SEMANTIC NEXT-STATE FOLDING");
        writeln!(out,"state-write edges       : {}\nfolded state writes     : {count}\nregions                 : {}\nSEMANTIC NEXT-STATE: PASS",unique.len(),self.graphs.len()).unwrap();
        Ok(())
    }
    pub(super) fn folded_connections(&self, text: &mut String) -> Result<()> {
        for g in &self.graphs {
            g.folded
                .as_ref()
                .expect("folded graph")
                .signals(text, g, self)?;
        }
        text.push('\n');
        for g in &self.graphs {
            g.folded.as_ref().expect("folded graph").aliases(text, g);
        }
        text.push('\n');
        Ok(())
    }
}
