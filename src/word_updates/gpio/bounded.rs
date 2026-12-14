//! Specialize a register-only loop in a sampled region when every execution
//! takes the same branches. All other programs retain the ordinary CFG check.
use super::*;
use crate::disassembly::machine::Code;

type Constants = [Option<u32>; 16];

// Meet values from all predecessors, including the back edges of the BIO loop.
fn join_constants(dst: &mut Constants, src: &Constants) -> bool {
    let mut changed = false;
    for (d, s) in dst.iter_mut().zip(src) {
        if d.is_some() && d != s {
            *d = None;
            changed = true;
        }
    }
    changed
}

fn step(code: &Code, state: &mut Constants) -> Option<bool> {
    let mut graph = Graph::default();
    let regs: [usize; 32] = std::array::from_fn(|i| match state.get(i).copied().flatten() {
        Some(n) => graph.constant(n),
        None => graph.add(Expr::Register(i as u8)),
    });
    let action = evaluate(&mut graph, code, |r| Ok(regs[r as usize]));
    let literal = |id: usize| match graph.nodes[id] {
        Expr::Constant(n) => Some(n),
        _ => None,
    };
    match action {
        Ok(Action::Branch(c)) => return literal(c).map(|n| n != 0),
        Ok(Action::Write(r @ 1..=15, v)) => state[r as usize] = literal(v),
        Err(_) => {
            // Unknown instruction effects cannot establish a constant.
            *state = [None; 16];
            state[0] = Some(0);
        }
        _ => (),
    }
    None
}

fn exit_constants(p: &Program) -> BTreeMap<u64, Constants> {
    let mut initial = [None; 16];
    initial[0] = Some(0);
    let mut inputs = BTreeMap::from([(0, initial)]);
    let mut outputs = BTreeMap::new();
    let mut todo = VecDeque::from([0]);
    while let Some(pc) = todo.pop_front() {
        let mut state = inputs[&pc];
        let block = &p.code[&pc];
        step(&block.code, &mut state);
        if outputs.insert(pc, state) == Some(state) {
            continue;
        }
        for &to in &block.successors {
            let changed = match inputs.get_mut(&to) {
                Some(prev) => join_constants(prev, &state),
                None => {
                    inputs.insert(to, state);
                    true
                }
            };
            if changed {
                todo.push_back(to);
            }
        }
    }
    outputs
}

fn repetitions(
    p: &Program,
    body: &[u64],
    end: &BTreeMap<u64, Constants>,
    budget: usize,
) -> Option<usize> {
    let head = *body.first()?;
    let tail = *body.last()?;
    // Only the header may have external predecessors. The body neither
    // observes GPIO nor writes peripheral state, waits, or accesses memory.
    if head == 0
        || body.iter().any(|pc| {
            p.reads.contains(pc)
                || p.barriers.contains(pc)
                || p.implicit_waits.contains(pc)
                || p.code[pc]
                    .code
                    .1
                    .iter()
                    .any(|a| matches!(a, Operand::Reg(16..) | Operand::Mem(..)))
        })
        || body.windows(2).any(|w| p.code[&w[0]].successors != [w[1]])
    {
        return None;
    }
    let mut initial = None;
    for (&pc, b) in &p.code {
        if (head..=tail).contains(&pc) {
            continue;
        }
        for &to in &b.successors {
            if to == head {
                if let Some(ref mut seed) = initial {
                    join_constants(seed, &end[&pc]);
                } else {
                    initial = Some(end[&pc]);
                }
            } else if (head..=tail).contains(&to) {
                return None;
            }
        }
    }
    let mut state = initial?;
    for round in 1..=budget / body.len() {
        for &pc in &body[..body.len() - 1] {
            step(&p.code[&pc].code, &mut state);
        }
        if !step(&p.code[&tail].code, &mut state)? {
            return Some(round);
        }
    }
    None
}

pub(super) fn expand(p: &mut Program) {
    // Synthetic keys are private to this sampled DAG; retirement/timing
    // evidence continues to use the original disassembly and physical PCs.
    let mut key = 4096;
    let end = exit_constants(p);
    let loops: Vec<_> = p
        .code
        .iter()
        .filter_map(|(&tail, b)| match b.successors[..] {
            [head, exit] if head <= tail && tail < exit => Some((head, tail, exit)),
            _ => None,
        })
        .collect();
    let mut budget = 4096;
    let mut plans = Vec::new();
    for (head, tail, exit) in loops {
        let body: Vec<_> = p.code.range(head..=tail).map(|(&pc, _)| pc).collect();
        let Some(rounds) = repetitions(p, &body, &end, budget) else {
            continue;
        };
        budget -= rounds * body.len();
        plans.push((body, tail, exit, rounds));
    }
    for (body, tail, exit, rounds) in plans {
        let mut prev = tail;
        for _ in 1..rounds {
            for &pc in &body {
                p.code.get_mut(&prev).unwrap().successors = vec![key];
                let code = p.code[&pc].code.clone();
                p.code.insert(
                    key,
                    Block {
                        code,
                        successors: Vec::new(),
                    },
                );
                prev = key;
                key += 1;
            }
        }
        p.code.get_mut(&prev).unwrap().successors = vec![exit];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Operand::{Address, Imm, Reg};

    fn counter_loop(limit: Operand, increment: i32) -> Program {
        let blocks = [
            (Code("addi", vec![Reg(1), Reg(0), Imm(0)]), vec![4]),
            (Code("addi", vec![Reg(2), limit, Imm(4)]), vec![8]),
            (Code("addi", vec![Reg(1), Reg(1), Imm(increment)]), vec![12]),
            (Code("bltu", vec![Reg(1), Reg(2), Address(8)]), vec![8, 16]),
            (Code("jal", vec![Reg(0), Address(0)]), vec![0]),
        ];
        Program {
            code: blocks
                .into_iter()
                .enumerate()
                .map(|(i, (code, successors))| (4 * i as u64, Block { code, successors }))
                .collect(),
            reads: BTreeSet::from([0]),
            barriers: BTreeSet::new(),
            implicit_waits: BTreeSet::new(),
            code_end: 20,
        }
    }

    #[test]
    fn only_proven_register_loops_are_expanded() {
        let mut p = counter_loop(Reg(0), 1);
        assert!(p.sorted(0).is_err());
        expand(&mut p);
        assert_eq!(p.sorted(0).unwrap().len(), 11);
        for mut p in [counter_loop(Reg(21), 1), counter_loop(Reg(0), 0)] {
            expand(&mut p);
            assert!(p.sorted(0).is_err());
        }
        let mut waited = counter_loop(Reg(0), 1);
        waited.implicit_waits.insert(8);
        expand(&mut waited);
        assert!(waited.sorted(0).is_err());
    }

    #[test]
    fn inconsistent_entry_values_cannot_prove_a_trip_count() {
        let mut p = counter_loop(Reg(0), 1);
        p.code.insert(
            0,
            Block {
                code: Code("beq", vec![Reg(3), Reg(4), Address(4)]),
                successors: vec![4, 8],
            },
        );
        expand(&mut p);
        assert!(p.sorted(0).is_err());
    }
}

#[cfg(test)]
mod boot_tests {
    use super::*;
    use Operand::{Imm, Mem, Reg};

    #[test]
    fn boot_word_reload_requires_a_dominating_store_to_the_same_private_word() {
        let mut p = Program {
            code: BTreeMap::new(),
            reads: BTreeSet::from([16]),
            barriers: BTreeSet::new(),
            implicit_waits: BTreeSet::new(),
            code_end: 20,
        };
        for (i, code) in [
            Code("lui", vec![Reg(2), Imm(1)]),
            Code("sw", vec![Reg(5), Mem(-4, 2)]),
            Code("addi", vec![Reg(5), Reg(0), Imm(9)]),
            Code("lw", vec![Reg(5), Mem(-4, 2)]),
        ]
        .into_iter()
        .enumerate()
        {
            p.code.insert(
                i as u64 * 4,
                Block {
                    code,
                    successors: vec![(i + 1) as u64 * 4],
                },
            );
        }
        let restored = segment(&p, 0).unwrap();
        assert!(matches!(
            restored.graph.nodes[restored.end.words[5]],
            Expr::Register(5)
        ));
        for offset in [-8, -3, -4096, 0] {
            p.code.get_mut(&12).unwrap().code.1[1] = Mem(offset, 2);
            assert!(segment(&p, 0).is_err());
        }
        p.code.get_mut(&12).unwrap().code.1[1] = Mem(-4, 2);
        p.code.get_mut(&0).unwrap().successors.push(8);
        assert!(segment(&p, 0).is_err());
    }
}
