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
impl Range {
    fn intersect(self, other: Range) -> Option<Range> {
        let r = Range(self.0.max(other.0), self.1.min(other.1));
        (r.0 <= r.1).then_some(r)
    }
}
fn hull(a: Option<Range>, b: Option<Range>) -> Option<Range> {
    match (a, b) {
        (Some(a), Some(b)) => Some(Range(a.0.min(b.0), a.1.max(b.1))),
        (a, b) => a.or(b),
    }
}

// Project a comparison onto one operand. Splitting signed words at the sign
// boundary keeps a negative lower endpoint from becoming an unsigned bound.
fn compare_range(op: &str, x: Range, y: Range, left: bool, truth: bool) -> Option<Range> {
    if matches!(op, "eq" | "ne") {
        if truth == (op == "eq") {
            return x.intersect(y);
        }
        if y.0 != y.1 {
            return Some(x);
        }
        return match (x.0 == y.0, x.1 == y.0) {
            (true, true) => None,
            (true, false) => Some(Range(x.0 + 1, x.1)),
            (false, true) => Some(Range(x.0, x.1 - 1)),
            _ => Some(x),
        };
    }
    let (sign, parts) = if op == "lts" {
        (
            1u32 << 31,
            &[Range(0, 0x7fff_ffff), Range(0x8000_0000, u32::MAX)][..],
        )
    } else {
        (0, &[TOP][..])
    };
    let mut result = None;
    for a in parts.iter().filter_map(|&p| x.intersect(p)) {
        for b in parts.iter().filter_map(|&p| y.intersect(p)) {
            let b = Range(b.0 ^ sign, b.1 ^ sign);
            let candidate = match (left, truth) {
                (true, true) => b.1.checked_sub(1).map(|v| Range(0, v)),
                (false, true) => b.0.checked_add(1).map(|v| Range(v, u32::MAX)),
                (true, false) => Some(Range(b.0, u32::MAX)),
                (false, false) => Some(Range(0, b.1)),
            };
            let clipped = candidate.and_then(|r| Range(a.0 ^ sign, a.1 ^ sign).intersect(r));
            result = hull(result, clipped.map(|r| Range(r.0 ^ sign, r.1 ^ sign)));
        }
    }
    result
}

fn under(
    g: &Graph,
    v: &[Range],
    c: usize,
    truth: bool,
    x: usize,
    depth: u8,
    path: &[(usize, bool)],
) -> Option<Range> {
    if path.contains(&(c, !truth)) {
        return None;
    }
    let base = v[x];
    if depth == 0 {
        return Some(base);
    }
    if c == x {
        return if truth {
            base.intersect(Range(1, u32::MAX))
        } else {
            base.intersect(Range(0, 0))
        };
    }
    if (v[c].1 == 0 && truth) || (v[c].0 > 0 && !truth) {
        return None;
    }
    let Expr::Binary(op, a, b) = g.nodes[c] else {
        return Some(base);
    };
    if matches!(op, "eq" | "ne") {
        for (zero, other) in [(a, b), (b, a)] {
            if v[zero] == Range(0, 0) {
                return under(g, v, other, truth == (op == "ne"), x, depth - 1, path);
            }
        }
    }
    if matches!(op, "eq" | "ne" | "ltu" | "lts") && (a == x || b == x) {
        return compare_range(op, base, v[if a == x { b } else { a }], a == x, truth);
    }
    let logical = matches!(op, "both" | "either")
        || (matches!(op, "and" | "or") && v[a].1 <= 1 && v[b].1 <= 1);
    if logical {
        let l = under(g, v, a, truth, x, depth - 1, path);
        let r = under(g, v, b, truth, x, depth - 1, path);
        return if truth == matches!(op, "both" | "and") {
            l?.intersect(r?)
        } else {
            hull(l, r)
        };
    }
    Some(base)
}

fn selected(g: &Graph, v: &[Range], c: usize, truth: bool, x: usize) -> Option<Range> {
    selected_path(g, v, x, &[(c, truth)])
}

fn selected_path(g: &Graph, v: &[Range], x: usize, path: &[(usize, bool)]) -> Option<Range> {
    let bound = |value| {
        path.iter().try_fold(v[value], |r: Range, &(c, on)| {
            r.intersect(under(g, v, c, on, value, 8, path)?)
        })
    };
    let direct = bound(x)?;
    match g.nodes[x] {
        // Nested control-flow joins may put a value under (a || b)
        // and !b. Use both path predicates to constrain its operands.
        Expr::Select(c, t, f) if path.len() < 3 => {
            let mut conditions = path.to_vec();
            conditions.push((c, true));
            let yes = selected_path(g, v, t, &conditions);
            conditions.last_mut()?.1 = false;
            let no = selected_path(g, v, f, &conditions);
            direct.intersect(hull(yes, no)?)
        }
        Expr::Binary(op @ ("add" | "sub"), a, b) => {
            let l = bound(a)?;
            let r = bound(b)?;
            let (lo, hi) = if op == "add" {
                (
                    i64::from(l.0) + i64::from(r.0),
                    i64::from(l.1) + i64::from(r.1),
                )
            } else {
                (
                    i64::from(l.0) - i64::from(r.1),
                    i64::from(l.1) - i64::from(r.0),
                )
            };
            direct.intersect(modular(lo, hi, direct))
        }
        _ => Some(direct),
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
                _ => hull(
                    selected(g, &values, c, true, t),
                    selected(g, &values, c, false, f),
                )
                .unwrap_or(bit_range),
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
    fn nested_join_refines_only_the_arm_where_the_guard_holds() {
        let mut g = Graph::default();
        let x = g.add(Expr::Register(0));
        let go = g.add(Expr::Register(1));
        let top = g.constant(15);
        let one = g.constant(1);
        let zero = g.constant(0);
        let small = g.op("ltu", x, top);
        let not_small = g.op("eq", small, zero);
        let a = g.op("both", go, small);
        let b = g.op("both", go, not_small);
        let used = g.op("either", a, b);
        let plus = g.op("add", x, one);
        let pending = g.select(b, zero, plus);
        let next = g.select(used, pending, x);
        let (range, _) = evaluate(
            &g,
            &[
                Bits {
                    ones: 0,
                    possible: 15,
                },
                Bits {
                    ones: 0,
                    possible: 1,
                },
            ],
        );
        assert_eq!(range[next], Range(0, 15));
        // Outside the combined path the inner false arm can still be 16.
        assert_eq!(range[pending].1, 16);
    }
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
                (le, Some(limit)),
                (and, Some(limit)),
                (bounded_or, Some(limit)),
            ] {
                assert_eq!(
                    under(&g, &ranges, guard, true, x, 8, &[]).map(|r| r.1),
                    expected
                );
            }
            for guard in [lt, gt, le, ge, and, bounded_or, unbounded_or, signed] {
                for a in [0, 1, 254, 255, 256, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
                    let concrete = invariant::evaluate(&g, &[Bits::exact(a)]);
                    let truth = concrete[guard].ones != 0;
                    let r = under(&g, &ranges, guard, truth, x, 8, &[]).unwrap();
                    assert!(r.0 <= a && a <= r.1);
                }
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
