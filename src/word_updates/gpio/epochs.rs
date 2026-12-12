//! A controller state selects the transfer from one parked wait to the next.
//! Each transfer sees one fresh snapshot. A self successor can wait indefinitely.
use super::*;

pub(super) struct Epochs {
    pub phase: usize,
    pub live: BTreeMap<u64, BTreeSet<usize>>,
}
impl Epochs {
    pub fn record(&self) -> serde_json::Value {
        json!({"phase_word":self.phase,"live_by_entry":self.live})
    }
}

fn append(dst: &mut Graph, src: &Graph) -> Vec<usize> {
    let mut ids = Vec::with_capacity(src.nodes.len());
    for node in &src.nodes {
        let id = match *node {
            Expr::Constant(x) => dst.constant(x),
            Expr::Register(r) => dst.add(Expr::Register(r)),
            Expr::Binary(op, a, b) => dst.op(op, ids[a], ids[b]),
            Expr::Select(c, a, b) => dst.select(ids[c], ids[a], ids[b]),
        };
        ids.push(id);
    }
    ids
}

pub(super) fn boundaries(p: &mut Program) -> Result<()> {
    let mut entries = BTreeSet::new();
    for wait in &p.barriers {
        let [entry] = p.code[wait].successors[..] else {
            return Err("UNSUPPORTED: ambiguous wait successor".into());
        };
        if !entries.insert(entry) {
            return Err("UNSUPPORTED: ambiguous wait before snapshot entry".into());
        }
    }
    if entries.contains(&0)
        || p.code.iter().any(|(pc, b)| {
            !p.barriers.contains(pc) && b.successors.iter().any(|to| entries.contains(to))
        })
    {
        return Err("UNSUPPORTED: control can enter a snapshot region without a wait".into());
    }
    p.reads = entries;
    Ok(())
}

pub(super) fn controller(p: &Program, boot: &mut Segment, first: u64) -> Result<(Segment, Epochs)> {
    // Use a vacant word port of the existing DAG ABI for the controller.
    // This state encodes only the next event region, never an instruction fetch.
    let phase = (1..16usize)
        .find(|&word| {
            !p.code.values().any(|block| {
                block.code.1.iter().any(|op| match op {
                    Operand::Reg(r) | Operand::Mem(_, r) => *r as usize == word,
                    _ => false,
                })
            })
        })
        .ok_or("UNSUPPORTED: no vacant state lane for the snapshot controller")?;
    let abi_live = protocol::live_at_reads(p);
    let live: BTreeMap<_, _> = p
        .reads
        .iter()
        .map(|&pc| (pc, abi_live[&pc].clone()))
        .collect();
    let zero = boot.graph.constant(0);
    for (r, word) in boot.end.words.iter_mut().enumerate().take(16).skip(1) {
        if !live[&first].contains(&r) {
            *word = zero;
        }
    }
    boot.end.words[phase] = boot.next;
    let mut step = segment(p, first)?;
    step.end.words[phase] = step.next;
    step.retirement_cuts.clear();
    let selector = step.graph.add(Expr::Register(phase as u8));
    let initial = step.graph.constant(first as u32);
    let selected_first = step.graph.op("eq", selector, initial);
    for (_, guard, _, _) in &mut step.writes {
        *guard = step.graph.op("both", selected_first, *guard);
    }
    for entry in p.reads.iter().filter(|&&pc| pc != first) {
        let arm = segment(p, *entry)?;
        let ids = append(&mut step.graph, &arm.graph);
        let addr = step.graph.constant(*entry as u32);
        let selected = step.graph.op("eq", selector, addr);
        for (pc, guard, data, oe) in arm.writes {
            let guard = step.graph.op("both", selected, ids[guard]);
            step.writes.push((pc, guard, ids[data], ids[oe]));
        }
        let mut words = arm.end.words.map(|node| ids[node]);
        words[phase] = ids[arm.next];
        for (dst, src) in step.end.words.iter_mut().zip(words) {
            *dst = step.graph.select(selected, src, *dst);
        }
        step.end.changes = step
            .graph
            .select(selected, ids[arm.end.changes], step.end.changes);
        step.end.enable = step
            .graph
            .select(selected, ids[arm.end.enable], step.end.enable);
        step.end.longest = step.end.longest.max(arm.end.longest);
        step.targets.extend(arm.targets);
    }
    step.next = step.end.words[phase];
    Ok((step, Epochs { phase, live }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operand_sites_and_wait_successors_have_different_roles() {
        let dis = crate::disassembly::parse(include_str!(
            "../../../tests/timing/multiple_gpio/listings/serial_parity.dis"
        ))
        .unwrap();
        let mut program = Program::sampled(&dis).unwrap();
        let operands = program.reads.clone();
        boundaries(&mut program).unwrap();
        assert_eq!(operands.len(), 2);
        assert_eq!(program.reads.len(), 1);
        let entry = *program.reads.first().unwrap();
        assert!(
            operands
                .iter()
                .all(|pc| program.sorted(entry).unwrap().contains(pc))
        );
    }

    #[test]
    fn a_path_into_a_new_epoch_without_waiting_is_rejected() {
        let dis = crate::disassembly::parse(include_str!(
            "../../../tests/timing/multiple_gpio/listings/two_epochs.dis"
        ))
        .unwrap();
        let mut program = Program::sampled(&dis).unwrap();
        let second_wait = *program.barriers.last().unwrap();
        let successor = program.code[&second_wait].successors[0];
        program.code.get_mut(&0).unwrap().successors.push(successor);
        assert!(
            boundaries(&mut program)
                .unwrap_err()
                .to_string()
                .contains("without a wait")
        );
    }
}
