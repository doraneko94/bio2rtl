//! Compose state updates in the established edge priority with simultaneous writes per edge.
use super::{Design, Map};
use crate::{
    edge_model::Expr, event_relation::quoted_name, lower::OpKind, semantic_literal::tuple,
};
use indexmap::IndexSet;
type Edge = (usize, usize);
#[derive(Hash, PartialEq, Eq)]
enum Term<'a> {
    State(&'a str),
    Leaf(&'a Expr),
    Op(OpKind, Vec<usize>),
}
pub(crate) struct Composition<'a> {
    regs: Vec<&'a str>,
    positions: Map<&'a str, usize>,
    terms: IndexSet<Term<'a>>,
    writes: Map<Edge, Vec<(usize, &'a Expr)>>,
}
impl Design<'_> {
    pub(crate) fn write_order(&self, region: &str) -> Option<Map<Edge, usize>> {
        let graph = self.graphs.iter().find(|g| g.region.name == region)?;
        Some(graph.boundary_priorities(graph.return_depths().as_ref()))
    }
    pub(crate) fn composition(&self) -> Composition<'_> {
        let regs: Vec<_> = self.widths.keys().map(String::as_str).collect();
        let positions: Map<_, _> = regs.iter().copied().zip(0..).collect();
        let writes = self
            .writes
            .iter()
            .map(|(&edge, writes)| {
                (
                    edge,
                    writes
                        .iter()
                        .filter_map(|w| {
                            Some((positions[w.family.as_str()], w.expression.as_ref()?))
                        })
                        .collect(),
                )
            })
            .collect();
        let terms = regs.iter().map(|&n| Term::State(n)).collect();
        Composition {
            regs,
            positions,
            terms,
            writes,
        }
    }
}
impl<'a> Composition<'a> {
    pub(crate) fn initial(&self) -> Vec<usize> {
        (0..self.regs.len()).collect()
    }
    pub(crate) fn changed<'b>(&'b self, state: &'b [usize]) -> impl Iterator<Item = &'a str> + 'b {
        state
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| (i != id).then_some(self.regs[i]))
    }
    pub(crate) fn ordered_writes(&self, path: &[Edge], priority: &Map<Edge, usize>) -> Vec<Edge> {
        let mut edges: Vec<_> = path
            .iter()
            .copied()
            .filter(|e| self.writes.contains_key(e))
            .collect();
        edges.sort_by_key(|e| priority[e]);
        edges
    }
    pub(crate) fn apply(&mut self, state: &mut [usize], edges: &[Edge]) {
        let mut updates = Vec::new();
        for edge in edges {
            for &(reg, expr) in &self.writes[edge] {
                updates.push((
                    reg,
                    substitute(expr, state, &self.positions, &mut self.terms),
                ));
            }
            for (r, v) in updates.drain(..) {
                state[r] = v;
            }
        }
    }
    pub(crate) fn signature(&self, state: &[usize]) -> String {
        fn key(id: usize, terms: &IndexSet<Term>) -> String {
            match &terms[id] {
                Term::Leaf(expr) => expr.python_key(),
                Term::State(n) => format!("('STATE', {})", quoted_name(n)),
                Term::Op(op, args) => format!(
                    "('OP', '{}', {})",
                    op.name(),
                    tuple(args.iter().map(|&i| key(i, terms)).collect())
                ),
            }
        }
        tuple(
            self.regs
                .iter()
                .zip(state)
                .map(|(r, &id)| format!("({}, {})", quoted_name(r), key(id, &self.terms)))
                .collect(),
        )
    }
}
fn substitute<'a>(
    expr: &'a Expr,
    state: &[usize],
    positions: &Map<&str, usize>,
    terms: &mut IndexSet<Term<'a>>,
) -> usize {
    let term = match expr {
        Expr::State { state_family } => {
            if let Some(&pos) = positions.get(state_family.as_str()) {
                return state[pos];
            }
            Term::State(state_family)
        }
        Expr::Op { operation, args } => Term::Op(
            *operation,
            args.iter()
                .map(|v| substitute(v, state, positions, terms))
                .collect(),
        ),
        leaf => Term::Leaf(leaf),
    };
    terms.insert_full(term).0
}
