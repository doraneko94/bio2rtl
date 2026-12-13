//! Exact modular differences on a simultaneous word transfer. Unknown operators
//! remain distinct hash-consed terms after substituting the proposed relation.
use super::expressions::{Expr, Graph};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
struct Offset {
    base: usize,
    offset: u32,
}

impl Offset {
    fn word(self, g: &mut Graph) -> usize {
        if self.offset == 0 {
            return self.base;
        }
        let off = g.constant(self.offset);
        g.op("add", self.base, off)
    }
}

/// Assume left = right + delta on entry; derive the next symbolic difference.
/// Only identical residual terms cancel. A failed certificate changes no state.
fn closed(g: &Graph, roots: &[usize], left: usize, right: usize, delta: u32) -> bool {
    let mut proof = Graph::default();
    let zero = proof.constant(0);
    let mut terms: Vec<Offset> = Vec::new();
    for n in &g.nodes {
        let (base, offset) = match *n {
            Expr::Constant(x) => (zero, x),
            Expr::Register(i) if usize::from(i) == left => {
                (proof.add(Expr::Register(right as u8)), delta)
            }
            Expr::Register(i) => (proof.add(Expr::Register(i)), 0),
            Expr::Binary(op, a, b) if matches!(op, "add" | "sub") => {
                let (a, b) = (terms[a], terms[b]);
                let base = if op == "add" {
                    proof.op(op, a.base.min(b.base), a.base.max(b.base))
                } else if a.base == b.base {
                    zero
                } else {
                    proof.op(op, a.base, b.base)
                };
                (
                    base,
                    if op == "add" {
                        a.offset.wrapping_add(b.offset)
                    } else {
                        a.offset.wrapping_sub(b.offset)
                    },
                )
            }
            Expr::Binary(op, a, b) => {
                let a = terms[a].word(&mut proof);
                let b = terms[b].word(&mut proof);
                (proof.op(op, a, b), 0)
            }
            Expr::Select(c, a, b) => {
                let c = terms[c].word(&mut proof);
                if terms[a].offset == terms[b].offset {
                    (
                        proof.select(c, terms[a].base, terms[b].base),
                        terms[a].offset,
                    )
                } else {
                    let a = terms[a].word(&mut proof);
                    let b = terms[b].word(&mut proof);
                    (proof.select(c, a, b), 0)
                }
            }
        };
        terms.push(Offset { base, offset });
    }
    let (a, b) = (terms[roots[left]], terms[roots[right]]);
    a.base == b.base && a.offset.wrapping_sub(b.offset) == delta
}

pub(super) fn differences(
    g: &Graph,
    roots: &[usize],
    initial: &[u32],
    live: &BTreeSet<usize>,
) -> Vec<Value> {
    let words: Vec<_> = live
        .iter()
        .copied()
        .filter(|w| *w < super::gpio::DATA)
        .collect();
    let mut found = Vec::new();
    for (index, &a) in words.iter().enumerate() {
        for &b in &words[..index] {
            let delta = initial[a].wrapping_sub(initial[b]);
            if closed(g, roots, a, b, delta) {
                found.push(json!({"left":a,"right":b,"difference_mod_2_32":delta,"relation":"left = right + difference (mod 2^32)","scope":"Initialized source transfer; storage and external outputs unchanged"}));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn difference_requires_the_same_external_addend() {
        let mut g = Graph::default();
        let a = g.add(Expr::Register(0));
        let b = g.add(Expr::Register(1));
        let x = g.add(Expr::Register(2));
        let y = g.add(Expr::Register(3));
        let da = g.op("add", a, x);
        let mut db = g.op("add", b, x);
        assert!(closed(&g, &[da, db], 0, 1, u32::MAX));
        db = g.op("add", b, y);
        assert!(!closed(&g, &[da, db], 0, 1, u32::MAX));
    }
}
