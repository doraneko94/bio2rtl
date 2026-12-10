//! Unsigned enclosures of fixed-width word transfers. A candidate is used only
//! after the rounded bit boxes contain the seed and are closed under one
//! simultaneous transfer. Values outside a sound arithmetic bound return top.
use super::{
    expressions::{Expr, Graph},
    invariant::{self, Bits},
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range(u32, u32);
const TOP: Range = Range(0, u32::MAX);
fn mask(max: u32) -> u32 {
    u32::MAX.checked_shr(max.leading_zeros()).unwrap_or(0)
}

/// If this Boolean factor is true, x is below the returned exclusive bound.
/// Only conjunctions with a necessary comparison admit this refinement.
fn below(g: &Graph, ranges: &[Range], guard: usize, x: usize, depth: u8) -> Option<u32> {
    match g.nodes[guard] {
        Expr::Binary("ltu", a, b) if a == x => Some(ranges[b].1),
        Expr::Binary("both" | "and", a, b) if depth > 0 => below(g, ranges, a, x, depth - 1)
            .into_iter()
            .chain(below(g, ranges, b, x, depth - 1))
            .min(),
        _ => None,
    }
}
fn evaluate(g: &Graph, state: &[Bits]) -> (Vec<Range>, Vec<Bits>) {
    let mut bits = invariant::evaluate(g, state);
    let mut values = Vec::<Range>::with_capacity(g.nodes.len());
    for (i, node) in g.nodes.iter().enumerate() {
        let bit_range = Range(bits[i].ones, bits[i].possible);
        let r = match *node {
            Expr::Select(c, t, f) => match values[c] {
                Range(0, 0) => values[f],
                Range(1.., _) => values[t],
                _ => Range(values[t].0.min(values[f].0), values[t].1.max(values[f].1)),
            },
            Expr::Binary(op, l, r) => {
                let (a, b) = (values[l], values[r]);
                match op {
                    "add" => {
                        let limited = |(x, p): (usize, usize)| {
                            (values[p].1 <= 1)
                                .then(|| below(g, &values, p, x, 8))
                                .flatten()
                                .map(|limit| Range(values[x].0, values[x].1.max(limit)))
                        };
                        limited((l, r))
                            .or_else(|| limited((r, l)))
                            .unwrap_or_else(|| {
                                a.1.checked_add(b.1).map_or(TOP, |hi| Range(a.0 + b.0, hi))
                            })
                    }
                    "sub" if a.0 >= b.1 => Range(a.0 - b.1, a.1 - b.0),
                    "and" => Range(0, a.1.min(b.1)),
                    "shr" | "sar" | "shl" if b.0 == b.1 => {
                        let n = b.0 & 31;
                        match op {
                            "shl" if a.1 <= u32::MAX >> n => Range(a.0 << n, a.1 << n),
                            "shr" => Range(a.0 >> n, a.1 >> n),
                            "sar" if (a.0 ^ a.1) >> 31 == 0 => {
                                Range(((a.0 as i32) >> n) as u32, ((a.1 as i32) >> n) as u32)
                            }
                            _ => TOP,
                        }
                    }
                    "eq" | "ne" if a.1 < b.0 || b.1 < a.0 => {
                        let v = u32::from(op == "ne");
                        Range(v, v)
                    }
                    "ltu" if a.1 < b.0 => Range(1, 1),
                    "ltu" if a.0 >= b.1 => Range(0, 0),
                    _ => TOP,
                }
            }
            _ => bit_range,
        };
        let r = Range(r.0.max(bit_range.0), r.1.min(bit_range.1));
        bits[i].possible &= mask(r.1);
        if r.0 == r.1 {
            bits[i] = Bits::exact(r.0);
        }
        values.push(r);
    }
    (values, bits)
}

/// Each increasing component admits at most 32 changes. Every iteration
/// observes the entire old bank; the final iteration is the closure check.
pub(super) fn refine(
    g: &Graph,
    roots: &[usize],
    seed: &[u32],
    live: &BTreeSet<usize>,
    original: &[Bits],
) -> (Vec<Bits>, Vec<Bits>) {
    let mut box_state = original.to_vec();
    for &r in live {
        box_state[r].possible &= mask(seed[r]);
    }
    for _ in 0..=32 * live.len() {
        let (values, bits) = evaluate(g, &box_state);
        let mut next = box_state.clone();
        for &r in live {
            let high = mask(values[roots[r]].1);
            next[r].possible |= original[r].possible & high;
        }
        if next == box_state {
            return (box_state, bits);
        }
        box_state = next;
    }
    (original.to_vec(), invariant::evaluate(g, original))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::word_updates::invariant::ANY;
    #[test]
    fn modular_ranges_contain_all_transfers() {
        let mut g = Graph::default();
        let x = g.add(Expr::Register(0));
        let y = g.add(Expr::Register(1));
        for op in [
            "add", "sub", "shl", "shr", "sar", "eq", "ne", "lts", "ltu", "and", "or", "xor",
        ] {
            g.op(op, x, y);
        }
        for hi in [0, 7, 255, 0x80000000, u32::MAX] {
            for k in [0, 1, 2, 31, 32, 255, u32::MAX] {
                let (ranges, _) = evaluate(
                    &g,
                    &[
                        Bits {
                            ones: 0,
                            possible: mask(hi),
                        },
                        Bits::exact(k),
                    ],
                );
                for (i, n) in g.nodes.iter().enumerate() {
                    if let Expr::Binary(op, _, _) = n {
                        for a in [0, hi / 2, hi] {
                            let v = super::super::expressions::constant_binary(op, a, k);
                            assert!((ranges[i].0..=ranges[i].1).contains(&v));
                        }
                    }
                }
            }
        }
        let one = g.constant(1);
        let inc = g.op("add", x, one);
        let (bank, _) = refine(
            &g,
            &[inc, x],
            &[0, 256],
            &BTreeSet::from([0, 1]),
            &[ANY, ANY],
        );
        assert_eq!(bank[0].possible, u32::MAX);
        assert!(bank[1].possible >= 256);
    }
}
