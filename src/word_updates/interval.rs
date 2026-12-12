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
/// Unsigned upper bound on the selected value when a MUX guard is true.
fn selected_max(g: &Graph, values: &[Range], guard: usize, value: usize, depth: u8) -> Option<u32> {
    match g.nodes[guard] {
        Expr::Binary("ltu", x, limit) if x == value => values[limit].1.checked_sub(1),
        Expr::Binary("eq", a, b) => {
            [(a, b), (b, a)]
                .into_iter()
                .find_map(|(zero, cmp)| match g.nodes[cmp] {
                    Expr::Binary("ltu", limit, x) if x == value && values[zero] == Range(0, 0) => {
                        Some(values[limit].1)
                    }
                    _ => None,
                })
        }
        Expr::Binary("both" | "and", a, b) if depth > 0 => {
            selected_max(g, values, a, value, depth - 1)
                .into_iter()
                .chain(selected_max(g, values, b, value, depth - 1))
                .min()
        }
        Expr::Binary("either" | "or", a, b) if depth > 0 => Some(
            selected_max(g, values, a, value, depth - 1)?.max(selected_max(
                g,
                values,
                b,
                value,
                depth - 1,
            )?),
        ),
        _ => None,
    }
}
// Intersect a (possibly wrapped) modular interval with the independent
// known-bit enclosure before taking its unsigned hull. i64 fits both u32
// operands and the two extreme sums or differences.
fn modular(low: i64, high: i64, known: Range) -> Range {
    const MOD: i64 = 1 << 32;
    if high - low >= MOD - 1 {
        return known;
    }
    let lo = low.rem_euclid(MOD) as u32;
    let hi = high.rem_euclid(MOD) as u32;
    if lo <= hi {
        return Range(lo, hi);
    }
    match (known.0 <= hi, known.1 >= lo) {
        (true, false) => Range(known.0, hi.min(known.1)),
        (false, true) => Range(known.0.max(lo), known.1),
        _ => known,
    }
}

// A shared operand denotes the same evaluated old word, including its carry
// bits. These identities hold modulo 2^32 for every independent register bank.
fn cancelled(g: &Graph, op: &str, l: usize, r: usize) -> Option<usize> {
    let remove = |sum, term| match g.nodes[sum] {
        Expr::Binary("add", x, y) if x == term => Some(y),
        Expr::Binary("add", x, y) if y == term => Some(x),
        _ => None,
    };
    let restore = |difference, term| match g.nodes[difference] {
        Expr::Binary("sub", x, y) if y == term => Some(x),
        _ => None,
    };
    match op {
        "sub" => remove(l, r),
        "add" => restore(l, r).or_else(|| restore(r, l)),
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
                _ => {
                    let high = selected_max(g, &values, c, t, 8)
                        .unwrap_or(u32::MAX)
                        .min(values[t].1);
                    if high < values[t].0 {
                        values[f]
                    } else {
                        Range(values[t].0.min(values[f].0), high.max(values[f].1))
                    }
                }
            },
            Expr::Binary(op, l, r) => {
                let (a, b) = (values[l], values[r]);
                match op {
                    _ if let Some(k) = cancelled(g, op, l, r) => values[k],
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
                                modular(
                                    i64::from(a.0) + i64::from(b.0),
                                    i64::from(a.1) + i64::from(b.1),
                                    bit_range,
                                )
                            })
                    }
                    "sub" => modular(
                        i64::from(a.0) - i64::from(b.1),
                        i64::from(a.1) - i64::from(b.0),
                        bit_range,
                    ),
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
    fn selected_max_distinguishes_unsigned_comparison_polarity() {
        for limit in [0, 1, 255, 256, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
            let mut g = Graph::default();
            let x = g.add(Expr::Register(0));
            let k = g.constant(limit);
            let zero = g.constant(0);
            let lt = g.op("ltu", x, k);
            let gt = g.op("ltu", k, x);
            let le = g.op("eq", gt, zero);
            let ge = g.op("eq", zero, lt);
            let signed = g.op("lts", x, k);
            let and = g.op("both", ge, le);
            let bounded_or = g.op("either", lt, le);
            let unbounded_or = g.op("or", lt, gt);
            let (ranges, _) = evaluate(&g, &[ANY]);
            for (guard, expected) in [
                (lt, limit.checked_sub(1)),
                (gt, None),
                (le, Some(limit)),
                (ge, None),
                (and, Some(limit)),
                (bounded_or, limit.checked_sub(1).map(|_| limit)),
                (unbounded_or, None),
                (signed, None),
            ] {
                assert_eq!(selected_max(&g, &ranges, guard, x, 8), expected);
            }
        }
    }

    #[test]
    fn conditional_range_contains_every_selected_modular_value() {
        let mut g = Graph::default();
        let x = g.add(Expr::Register(0));
        let y = g.add(Expr::Register(1));
        let z = g.constant(0);
        let limit = g.constant(7);
        let one = g.constant(1);
        let max = g.constant(u32::MAX);
        let a = g.op("ltu", x, limit);
        let b = g.op("ltu", y, x);
        let le = g.op("eq", z, b);
        let either = g.op("either", a, le);
        let both = g.op("and", a, le);
        let wrapped = g.op("add", x, max);
        let incr = g.op("add", wrapped, one);
        let selection = [a, b, le, either, both].map(|cond| g.select(cond, incr, y));
        let nibble = Bits {
            ones: 0,
            possible: 15,
        };
        let (hulls, _) = evaluate(&g, &[nibble, nibble]);
        for xv in 0u32..16 {
            for yv in 0u32..16 {
                let cases = [
                    xv < 7,
                    yv < xv,
                    xv <= yv,
                    xv < 7 || xv <= yv,
                    xv < 7 && xv <= yv,
                ];
                for (&root, guard) in selection.iter().zip(cases) {
                    let value = if guard {
                        xv.wrapping_add(u32::MAX).wrapping_add(1)
                    } else {
                        yv
                    };
                    assert!((hulls[root].0..=hulls[root].1).contains(&value));
                }
            }
        }
    }
    #[test]
    fn wrapped_arcs_and_shared_operands() {
        assert_eq!(modular(-2, 3, Range(0, 31)), Range(0, 3));
        assert_eq!(modular(-2, 3, TOP), TOP);
        assert_eq!(modular(-8, -2, TOP), Range(u32::MAX - 7, u32::MAX - 1));
        let mut g = Graph::default();
        let small = g.add(Expr::Register(0));
        let independent = g.add(Expr::Register(1));
        let other = g.add(Expr::Register(2));
        let delta = g.op("sub", small, independent);
        let restored = g.op("add", independent, delta);
        let different = g.op("add", other, delta);
        let (ranges, _) = evaluate(
            &g,
            &[
                Bits {
                    ones: 0,
                    possible: 255,
                },
                ANY,
                ANY,
            ],
        );
        assert_eq!(ranges[restored], Range(0, 255));
        assert_eq!(ranges[different], TOP);
    }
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
