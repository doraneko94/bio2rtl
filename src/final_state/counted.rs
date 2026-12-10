//! Check two inductive invariants over all inputs of the relevant SSA joins.
//! For a counter c guarded at L, c <= L. For a shift register receiving s bits
//! per increment, the occupied bit count is at most c * s. Both start at zero.
use crate::{
    bitwidth::stack,
    integer::eval,
    loop_bound::Analysis,
    lower::{IrBlock, IrOp, OpKind},
};
use num_bigint::BigUint;
use num_traits::ToPrimitive;
use std::collections::{BTreeMap as Map, BTreeSet as Set};

struct Graph<'a> {
    blocks: Map<usize, &'a IrBlock>,
    defs: Map<&'a str, (usize, &'a IrOp)>,
}

fn incoming(op: &IrOp) -> impl Iterator<Item = Option<(usize, &str)>> {
    op.args.iter().map(|a| {
        let (p, v) = a.split_once('=')?;
        Some((p.trim().strip_prefix("BB")?.parse().ok()?, v.trim()))
    })
}

impl<'a> Graph<'a> {
    fn new(blocks: &'a [IrBlock]) -> Self {
        Self {
            blocks: blocks.iter().map(|b| (b.id, b)).collect(),
            defs: blocks
                .iter()
                .flat_map(|b| {
                    b.ops
                        .iter()
                        .filter_map(move |o| Some((o.dst.as_deref()?, (b.id, o))))
                })
                .collect(),
        }
    }

    // A PHI fed by different names for the same constant is constant as well.
    fn constant(&self, v: &str, active: &mut Set<String>) -> Option<u32> {
        if v == "x0" {
            return Some(0);
        }
        if let Some(n) = eval(v) {
            return n.to_u32();
        }
        let (_, op) = self.defs.get(v)?;
        if !active.insert(v.into()) {
            return None;
        }
        let value = match op.kind {
            OpKind::Const | OpKind::Assign => {
                op.args.first().and_then(|a| self.constant(a, active))
            }
            OpKind::Phi => {
                let mut values = incoming(op).map(|edge| self.constant(edge?.1, active));
                values
                    .next()
                    .flatten()
                    .filter(|n| values.all(|v| v == Some(*n)))
            }
            _ => None,
        };
        active.remove(v);
        value
    }

    fn literal(&self, v: &str) -> Option<u32> {
        self.constant(v, &mut Set::new())
    }

    fn joins(&self, family: &str) -> Option<Map<usize, &'a IrOp>> {
        let mut joins = Map::new();
        for (&v, &(b, op)) in &self.defs {
            if stack(v) == Some(family) && (op.kind != OpKind::Phi || joins.insert(b, op).is_some())
            {
                return None;
            }
        }
        (!joins.is_empty()).then_some(joins)
    }

    fn increment(&self, v: &'a str, family: &str) -> Option<(usize, &'a str)> {
        let &(block, op) = self.defs.get(v)?;
        let [a, b] = op.args.as_slice() else {
            return None;
        };
        if op.kind != OpKind::Add {
            return None;
        }
        [(a, b), (b, a)].into_iter().find_map(|(base, step)| {
            (stack(base) == Some(family) && self.literal(step) == Some(1))
                .then_some((block, base.as_str()))
        })
    }

    fn reaches_without(&self, start: usize, goal: usize, excluded: (usize, usize)) -> bool {
        let mut pending = vec![start];
        let mut seen = Set::new();
        while let Some(b) = pending.pop() {
            if b == goal {
                return true;
            }
            if seen.insert(b) {
                pending.extend(
                    self.blocks[&b]
                        .successors
                        .iter()
                        .copied()
                        .filter(|&s| (b, s) != excluded),
                )
            }
        }
        false
    }

    // Removing the qualifying branch edge must disconnect the counter definition
    // from the increment. A guard before an intervening redefinition is insufficient.
    fn guard(&self, base: &str, update: usize) -> Option<u32> {
        let start = self.defs.get(base)?.0;
        self.blocks
            .values()
            .filter_map(|b| {
                let [yes, no] = b.successors.as_slice() else {
                    return None;
                };
                if yes == no {
                    return None;
                }
                let test = &b
                    .ops
                    .iter()
                    .rev()
                    .find(|o| o.kind == OpKind::Branch)?
                    .comment;
                let (op, left, right) = crate::semantic_ssa::branch(test).ok()?;
                let (target, limit) = match (op, left == base, right == base) {
                    ("ULT", true, false) => (*yes, self.literal(right)?),
                    ("UGE", true, false) => (*no, self.literal(right)?),
                    ("ULT", false, true) => (*no, self.literal(left)?.checked_add(1)?),
                    ("UGE", false, true) => (*yes, self.literal(left)?.checked_add(1)?),
                    _ => return None,
                };
                (!self.reaches_without(start, update, (b.id, target))).then_some(limit)
            })
            .min()
    }

    fn counter(&self, family: &str) -> Option<Counter<'a>> {
        let joins = self.joins(family)?;
        let mut updates = Map::new();
        let mut initial_max = None;
        for join in joins.values() {
            for edge in incoming(join) {
                let (_, v) = edge?;
                if let Some(n) = self.literal(v) {
                    initial_max = Some(initial_max.unwrap_or(0).max(n));
                } else if stack(v) != Some(family) && !updates.contains_key(v) {
                    let (b, base) = self.increment(v, family)?;
                    updates.insert(v, (b, base, self.guard(base, b)?));
                }
            }
        }
        let limit = updates.values().map(|v| v.2).max()?;
        (initial_max? <= limit && limit > 0).then_some(Counter {
            joins,
            updates,
            limit,
        })
    }

    fn possible_bits(&self, v: &str) -> u32 {
        if let Some(n) = self.literal(v) {
            return n;
        }
        let Some((_, op)) = self.defs.get(v) else {
            return u32::MAX;
        };
        let [a, b] = op.args.as_slice() else {
            return u32::MAX;
        };
        // PHIs, backedges and unknown reads end the recursion. Ordinary SSA
        // definitions between joins form a DAG.
        match op.kind {
            OpKind::And => self.possible_bits(a) & self.possible_bits(b),
            OpKind::Ult => 1,
            OpKind::Or | OpKind::Xor => self.possible_bits(a) | self.possible_bits(b),
            OpKind::Shr => self
                .literal(b)
                .map_or(u32::MAX, |n| self.possible_bits(a) >> (n & 31)),
            OpKind::Shl => self
                .literal(b)
                .map_or(u32::MAX, |n| self.possible_bits(a) << (n & 31)),
            _ => u32::MAX,
        }
    }

    fn shifted(&self, v: &str, family: &str, stride: u32) -> Option<(usize, &'a str)> {
        let &(block, op) = self.defs.get(v)?;
        let shift = |op: &'a IrOp| {
            let [base, k] = op.args.as_slice() else {
                return None;
            };
            (op.kind == OpKind::Shl
                && stack(base) == Some(family)
                && self.literal(k) == Some(stride))
            .then_some(base.as_str())
        };
        if let Some(base) = shift(op) {
            return Some((block, base));
        }
        let [a, b] = op.args.as_slice() else {
            return None;
        };
        if op.kind != OpKind::Or {
            return None;
        }
        [(a, b), (b, a)].into_iter().find_map(|(v, insert)| {
            let &(b, op) = self.defs.get(v.as_str())?;
            (b == block && self.possible_bits(insert) < (1u32 << stride)).then_some(())?;
            Some((block, shift(op)?))
        })
    }

    fn shift_register(&self, family: &str, stride: u32, counter: &Counter<'a>) -> Option<u32> {
        let width = counter.limit.checked_mul(stride)?;
        if !(1..32).contains(&width) {
            return None;
        }
        let mut changed = false;
        for (b, join) in self.joins(family)? {
            let c = counter.joins.get(&b)?;
            let counts = incoming(c).collect::<Option<Map<_, _>>>()?;
            for edge in incoming(join) {
                let (pred, v) = edge?;
                let count = *counts.get(&pred)?;
                let c_lit = self.literal(count);
                if let Some(n) = self.literal(v) {
                    if n == 0 || c_lit.is_some_and(|c| 32 - n.leading_zeros() <= c * stride) {
                        continue;
                    }
                    return None;
                }
                if stack(v) == Some(family) {
                    let origin = self.defs.get(v)?.0;
                    if c_lit == Some(counter.limit)
                        || counter.joins.get(&origin)?.dst.as_deref() == Some(count)
                    {
                        continue;
                    }
                    return None;
                }
                let (update, base) = self.shifted(v, family, stride)?;
                let origin = self.defs.get(base)?.0;
                let prior = counter.joins.get(&origin)?.dst.as_deref()?;
                // A shift and increment in the same guarded block can be
                // retained together or the counter can be set to its ceiling.
                let in_step = |&(b, old, limit): &(usize, &str, u32)| {
                    b == update && old == prior && limit <= counter.limit
                };
                if !(counter.updates.get(count).is_some_and(in_step)
                    || (c_lit == Some(counter.limit) && counter.updates.values().any(in_step)))
                {
                    return None;
                }
                changed = true;
            }
        }
        changed.then_some(width)
    }
}

struct Counter<'a> {
    joins: Map<usize, &'a IrOp>,
    updates: Map<&'a str, (usize, &'a str, u32)>,
    limit: u32,
}

pub(super) fn prove(blocks: &[IrBlock], analysis: &Analysis) -> Map<String, (BigUint, String)> {
    let mut proven = Map::new();
    let mut counters = analysis
        .families
        .values()
        .filter(|f| {
            !f.increment_constants.is_empty()
                && f.decrement_constants.is_empty()
                && f.shift_left_amounts.is_empty()
                && f.shift_right_amounts.is_empty()
        })
        .peekable();
    if counters.peek().is_none() {
        return proven;
    }
    let graph = Graph::new(blocks);
    for family in counters {
        let Some(c) = graph.counter(&family.family) else {
            continue;
        };
        proven.insert(
            family.family.clone(),
            (
                (32 - c.limit.leading_zeros()).into(),
                format!("legacy proof: counter guarded at {}", c.limit),
            ),
        );
        for s in analysis
            .families
            .values()
            .filter(|s| s.shift_left_amounts.len() == 1 && s.shift_right_amounts.is_empty())
        {
            let Some(stride) = s.shift_left_amounts.first().and_then(ToPrimitive::to_u32) else {
                continue;
            };
            if let Some(w) = graph.shift_register(&s.family, stride, &c) {
                proven.insert(
                    s.family.clone(),
                    (
                        w.into(),
                        format!("legacy proof: {}-cycle shift register", c.limit),
                    ),
                );
            }
        }
    }
    proven
}

#[cfg(test)]
mod tests {
    use super::*;
    fn op(kind: OpKind, name: Option<&str>, args: &[&str], comment: &str) -> IrOp {
        IrOp {
            kind,
            address: None,
            dst: name.map(Into::into),
            args: args.iter().map(|&s| s.into()).collect(),
            target: None,
            comment: comment.into(),
        }
    }
    fn block(id: usize, successors: &[usize], ops: Vec<IrOp>) -> IrBlock {
        IrBlock {
            id,
            start: id as u64,
            ops,
            successors: successors.to_vec(),
            predecessors: vec![],
        }
    }
    const COUNT: &str = "stack_test_sp_p12";
    const SHIFT: &str = "stack_test_sp_m996";
    fn program() -> Vec<IrBlock> {
        use OpKind::*;
        vec![
            block(0, &[1], vec![]),
            block(
                1,
                &[2, 3],
                vec![
                    op(
                        Phi,
                        Some("stack_test_sp_p12_1"),
                        &["BB0=x0", "BB2=x4_1"],
                        "",
                    ),
                    op(
                        Phi,
                        Some("stack_test_sp_m996_1"),
                        &["BB0=x0", "BB2=x6_1"],
                        "",
                    ),
                    op(Branch, None, &[], "stack_test_sp_p12_1 <u 5"),
                ],
            ),
            block(
                2,
                &[1],
                vec![
                    op(Add, Some("x4_1"), &["stack_test_sp_p12_1", "1"], ""),
                    op(Shl, Some("x5_1"), &["stack_test_sp_m996_1", "2"], ""),
                    op(Or, Some("x6_1"), &["x5_1", "3"], ""),
                ],
            ),
            block(3, &[], vec![]),
        ]
    }
    #[test]
    fn bounds_follow_the_guard_and_inserted_bits() {
        let mut blocks = program();
        let graph = Graph::new(&blocks);
        let c = graph.counter(COUNT).unwrap();
        assert_eq!(c.limit, 5);
        assert_eq!(graph.shift_register(SHIFT, 2, &c), Some(10));
        blocks[2].ops[2].args[1] = "4".into();
        let graph = Graph::new(&blocks);
        assert_eq!(
            graph.shift_register(SHIFT, 2, &graph.counter(COUNT).unwrap()),
            None
        );
    }
    #[test]
    fn a_bypass_or_an_independent_counter_reset_invalidates_the_bound() {
        let mut blocks = program();
        blocks[3].successors.push(2);
        assert!(Graph::new(&blocks).counter(COUNT).is_none());
        let mut blocks = program();
        blocks[3].successors.push(1);
        blocks[1].ops[0].args.push("BB3=x0".into());
        blocks[1].ops[1]
            .args
            .push("BB3=stack_test_sp_m996_1".into());
        let graph = Graph::new(&blocks);
        assert!(
            graph
                .shift_register(SHIFT, 2, &graph.counter(COUNT).unwrap())
                .is_none()
        );
    }
}
