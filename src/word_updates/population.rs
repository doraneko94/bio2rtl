//! Induction over a shared MUX tree for a shifted history and its population.
//! Guards are treated as arbitrary Booleans. Neither the count range nor the
//! reachable combinations of guard inputs are premises of the step check.
use super::expressions::{Expr, Graph};
use super::invariant::{self, Bits};
use std::collections::{BTreeMap, BTreeSet};

fn terms(g: &Graph, n: usize, sign: i32, depth: u8, out: &mut BTreeMap<usize, i32>) {
    if depth > 0
        && let Expr::Binary(op @ ("add" | "sub"), a, b) = g.nodes[n]
    {
        terms(g, a, sign, depth - 1, out);
        terms(g, b, if op == "add" { sign } else { -sign }, depth - 1, out);
    } else {
        *out.entry(n).or_default() += sign;
    }
}

struct Obligation<'a> {
    graph: &'a Graph,
    bits: &'a [Bits],
    history: usize,
    count: usize,
    mask: u32,
}
impl Obligation<'_> {
    fn step(&self, h: usize, c: usize, depth: u8) -> bool {
        let g = self.graph;
        if let (Expr::Select(a, t, f), Expr::Select(b, u, v)) = (&g.nodes[h], &g.nodes[c]) {
            return depth > 0
                && a == b
                && self.step(*t, *u, depth - 1)
                && self.step(*f, *v, depth - 1);
        }
        if let (Expr::Constant(v), Expr::Constant(n)) = (&g.nodes[h], &g.nodes[c]) {
            return v.count_ones() == *n && *v & !self.mask == 0;
        }
        let reg = |i: usize, r| matches!(g.nodes[i],Expr::Register(x) if usize::from(x)==r);
        if reg(h, self.history) && reg(c, self.count) {
            return true;
        }
        let Expr::Binary("and", a, b) = g.nodes[h] else {
            return false;
        };
        let Some(bits) = [(a, b), (b, a)]
            .into_iter()
            .find_map(|(n, k)| matches!(g.nodes[k],Expr::Constant(v) if v==self.mask).then_some(n))
        else {
            return false;
        };
        let Expr::Binary("or" | "add" | "xor", a, b) = g.nodes[bits] else {
            return false;
        };
        let Some(incoming) = [(a, b), (b, a)].into_iter().find_map(|(n, i)| {
            let Expr::Binary("shl", old, k) = g.nodes[n] else {
                return None;
            };
            (reg(old, self.history)
                && matches!(g.nodes[k], Expr::Constant(1))
                && self.bits[i].possible <= 1)
                .then_some(i)
        }) else {
            return false;
        };
        // For an unsigned w-bit history shifted by one: population changes
        // by the new low bit less the discarded high bit. Check the original
        // modular expression, allowing reassociation and either evaluation order.
        let mut expr = BTreeMap::new();
        terms(g, c, 1, 4, &mut expr);
        *expr.entry(incoming).or_default() -= 1;
        let mut counts = 0;
        let mut dropped = 0;
        for (node, k) in expr {
            if k == 0 {
                continue;
            }
            if reg(node, self.count) {
                counts += k;
                continue;
            }
            if let Expr::Binary("shr", old, n) = g.nodes[node]
                && reg(old, self.history)
                && matches!(g.nodes[n],Expr::Constant(v) if v==self.mask.count_ones()-1)
            {
                dropped += k;
            } else {
                return false;
            }
        }
        counts == 1 && dropped == -1
    }
}

pub(super) fn bounds(
    g: &Graph,
    roots: &[usize],
    seed: &[u32],
    live: &BTreeSet<usize>,
    original: &[Bits],
) -> Vec<(usize, usize, u32)> {
    let node_bits = invariant::evaluate(g, original);
    let mut result = Vec::new();
    for &history in live {
        let mask = original[history].possible;
        if mask == 0 || mask == u32::MAX || mask & mask.wrapping_add(1) != 0 {
            continue;
        }
        for &count in live {
            if count == history || seed[count] != seed[history].count_ones() {
                continue;
            }
            let proof = Obligation {
                graph: g,
                bits: &node_bits,
                history,
                count,
                mask,
            };
            if proof.step(roots[history], roots[count], 12) {
                result.push((count, history, mask.count_ones()));
            }
        }
    }
    result
}
