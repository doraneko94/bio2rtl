use crate::disassembly::{Control, Disassembly};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[derive(Debug)]
pub struct BasicBlock {
    pub instructions: Range<usize>,
    pub successors: Vec<usize>,
    pub predecessors: Vec<usize>,
}

pub fn build(dis: &Disassembly) -> Vec<BasicBlock> {
    let insns = &dis.instructions;
    let addresses: BTreeMap<_, _> = insns
        .iter()
        .enumerate()
        .map(|(i, insn)| (insn.address, i))
        .collect();
    let mut leaders = BTreeSet::from([0, insns.len()]);
    for insn in insns {
        if let Some(index) = insn.target().and_then(|a| addresses.get(&a)) {
            leaders.insert(*index);
        }
        if matches!(insn.control(), Control::Conditional | Control::Call)
            && let Some(index) = insn.next_address().and_then(|a| addresses.get(&a))
        {
            leaders.insert(*index);
        }
    }
    let mut blocks: Vec<_> = leaders
        .iter()
        .zip(leaders.iter().skip(1))
        .map(|(&start, &end)| BasicBlock {
            instructions: start..end,
            successors: Vec::new(),
            predecessors: Vec::new(),
        })
        .collect();
    let owners: BTreeMap<_, _> = blocks
        .iter()
        .enumerate()
        .flat_map(|(id, b)| {
            insns[b.instructions.clone()]
                .iter()
                .map(move |insn| (insn.address, id))
        })
        .collect();
    for id in 0..blocks.len() {
        let last = &insns[blocks[id].instructions.end - 1];
        let target = last.target().and_then(|a| owners.get(&a).copied());
        let next = last.next_address().and_then(|a| owners.get(&a).copied());
        let edges = match last.control() {
            Control::Conditional | Control::Call => [target, next],
            Control::Jump => [target, None],
            Control::IndirectOrReturn => [None, None],
            Control::Sequential => [Some(id + 1).filter(|&n| n < blocks.len()), None],
        };
        for edge in edges.into_iter().flatten() {
            if !blocks[id].successors.contains(&edge) {
                blocks[id].successors.push(edge);
                blocks[edge].predecessors.push(id);
            }
        }
    }
    blocks
}
