//! A conservative control-flow analysis of the disassembly text. Distances are
//! retired instructions, never CPU cycles. Any unresolved path prevents a bound.
use crate::disassembly::{Control, Disassembly, Instruction};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Serialize)]
pub(crate) struct Site {
    address: u64,
    opcode: String,
    reads: BTreeSet<u8>,
    writes: Option<u8>,
    effects: BTreeSet<&'static str>,
    successors: Vec<u64>,
    unresolved: bool,
}

#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct Gap {
    pub address: u64,
    pub min_to_next_read_instructions: Option<usize>,
    pub max_to_next_read_instructions: Option<usize>,
    pub unbounded_or_unresolved: bool,
}

#[derive(Serialize)]
pub(crate) struct Analysis {
    pub scope: &'static str,
    pub sites: Vec<Site>,
    pub gpio_read_gaps: Vec<Gap>,
    pub(super) consecutive_gpio_change_branches: Option<Vec<super::sample_changes::Change>>,
    pub time_or_resource_dependencies: BTreeSet<&'static str>,
}

fn register(s: &str) -> Option<u8> {
    let operand = s.split('#').next()?.trim();
    let name = operand
        .split_once('(')
        .map_or(operand, |(_, base)| base.trim_end_matches(')'));
    crate::lower::reg(name)
        .strip_prefix('x')?
        .parse()
        .ok()
        .filter(|i| *i < 32)
}

fn site(i: &Instruction) -> Site {
    use Control::*;
    let control = i.control();
    let op = i.opcode.as_str();
    let mut effects = BTreeSet::new();
    let mut reads = BTreeSet::new();
    let mut writes = None;
    // (has explicit destination, number of register-source/address operands).
    // Immediate and jump-target operands must never be interpreted as registers.
    let operands = match op {
        "li" | "lui" | "auipc" => Some((true, 0)),
        "mv" | "not" | "neg" | "zext.b" | "seqz" | "snez" | "addi" | "andi" | "ori" | "xori"
        | "slli" | "srli" | "srai" | "slti" | "sltiu" => Some((true, 1)),
        "add" | "sub" | "and" | "or" | "xor" | "sll" | "srl" | "sra" | "slt" | "sltu" | "mul" => {
            Some((true, 2))
        }
        "lw" | "lh" | "lhu" | "lb" | "lbu" => {
            effects.insert("memory_read");
            Some((true, 1))
        }
        "sw" | "sh" | "sb" => {
            effects.insert("memory_write");
            Some((false, 2))
        }
        "j" | "nop" => Some((false, 0)),
        _ if control == Conditional => Some((false, i.operands.len().saturating_sub(1))),
        _ => None,
    };
    let mut unresolved = operands.is_none();
    if let Some((dest, count)) = operands {
        if dest {
            writes = i.operands.first().and_then(|s| register(s));
            unresolved |= writes.is_none();
        }
        for n in 0..count {
            match i
                .operands
                .get(usize::from(dest) + n)
                .and_then(|s| register(s))
            {
                Some(r) => {
                    reads.insert(r);
                }
                None => unresolved = true,
            }
        }
    }
    for &reg in &reads {
        match reg {
            16..=19 => {
                effects.insert("fifo_read_wait");
            }
            20 => {
                effects.insert("quantum_wait");
            }
            21 => {
                effects.insert("gpio_read");
            }
            30 => {
                effects.insert("event_wait");
            }
            31 => {
                effects.insert("cycle_counter_or_core_id");
            }
            _ => (),
        }
    }
    match writes {
        Some(16..=19) => {
            effects.insert("fifo_write_wait");
        }
        Some(20) => {
            effects.insert("quantum_wait");
        }
        Some(21..=23) => {
            effects.insert("gpio_data_write");
        }
        Some(24..=25) => {
            effects.insert("gpio_direction_write");
        }
        Some(26) => {
            effects.insert("gpio_mask_write");
        }
        Some(27..=29) => {
            effects.insert("event_control_write");
        }
        _ => (),
    }
    if i.raw_bytes.len() == 8
        && let Ok(word) = u32::from_str_radix(&i.raw_bytes, 16)
    {
        let op = word & 0x7f;
        if matches!(op, 0x17 | 0x37 | 0x6f) {
            match (word >> 15) & 31 {
                16..=19 => {
                    effects.insert("phantom_fifo_read");
                }
                20 => {
                    effects.insert("phantom_quantum_wait");
                }
                30 => {
                    effects.insert("phantom_event_wait");
                }
                _ => (),
            }
        }
        if matches!(op, 0x03 | 0x0f | 0x13 | 0x17 | 0x37 | 0x67 | 0x6f | 0x73)
            && (word >> 20) & 31 == 20
        {
            effects.insert("phantom_quantum_wait");
        }
    }
    if i.raw_bytes.len() == 4
        && matches!(op, "slli" | "srli" | "srai")
        && let Ok(half) = u16::from_str_radix(&i.raw_bytes, 16)
        && (half >> 2) & 31 == 20
    {
        // In the pinned compressed decoder the shift amount drives decoded_rs2.
        // BIO's x20 read requests Quantum even with register read-enable Low.
        effects.insert("phantom_quantum_wait");
    }
    let mut successors = BTreeSet::new();
    if matches!(control, Sequential | Conditional) {
        successors.extend(i.next_address());
    }
    if matches!(control, Jump | Conditional | Call) {
        successors.extend(i.target());
        unresolved |= i.target().is_none();
    }
    Site {
        address: i.address,
        opcode: op.to_owned(),
        reads,
        writes,
        effects,
        successors: successors.into_iter().collect(),
        unresolved,
    }
}

/// On the closed single-core image the BIO event mask resets to zero and
/// can only change on a core write to x27. Inspect encoded destinations,
/// including link and special registers, independently of the listing alias.
pub(crate) fn reset_event_mask_preserved(dis: &crate::disassembly::Disassembly) -> bool {
    use crate::disassembly::machine::{Operand::Reg, decode};
    dis.instructions.iter().all(|i| {
        let word = u32::from_str_radix(&i.raw_bytes, 16)
            .ok()
            .and_then(|raw| decode(raw, i.raw_bytes.len() / 2, i.address as u32));
        word.is_some_and(|c| {
            matches!(
                c.0,
                "beq" | "bne" | "blt" | "bge" | "bltu" | "bgeu" | "sb" | "sh" | "sw"
            ) || c.1.first() != Some(&Reg(27))
        })
    })
}

/// The current event frontend has explicit IR effects only for these GPIO
/// transfers. Do not silently give a FIFO, a wait, or a GPIO port ordinary
/// register semantics, including when it is used as a memory base.
pub(crate) fn validate_event_timing(
    i: &Instruction,
    reset_event_mask_preserved: bool,
) -> Result<(), String> {
    check_effects(i, &site(i), reset_event_mask_preserved)
}
pub(crate) fn writes_pad(i: &Instruction) -> bool {
    pad_update(i).is_some()
}
pub(crate) fn pad_update(i: &Instruction) -> Option<&'static str> {
    site(i)
        .effects
        .into_iter()
        .find(|s| matches!(*s, "gpio_data_write" | "gpio_direction_write"))
}
/// A phantom read of x20 stalls retirement but does not replace the
/// instruction's architectural operation. All other effects still apply.
pub(crate) fn sampled_implicit_wait(i: &Instruction, unchanged_mask: bool) -> Result<bool, String> {
    let mut decoded = site(i);
    let waits = decoded.effects.remove("phantom_quantum_wait");
    check_effects(i, &decoded, unchanged_mask)?;
    Ok(waits)
}
fn check_effects(
    i: &Instruction,
    site: &Site,
    reset_event_mask_preserved: bool,
) -> Result<(), String> {
    for &effect in &site.effects {
        if matches!(
            effect,
            "quantum_wait"
                | "phantom_quantum_wait"
                | "cycle_counter_or_core_id"
                | "fifo_read_wait"
                | "fifo_write_wait"
                | "event_wait"
                | "event_control_write"
                | "phantom_fifo_read"
        ) || effect == "phantom_event_wait" && !reset_event_mask_preserved
        {
            return Err(format!(
                "UNSUPPORTED: {effect} needs timing analysis before an event-only circuit can be generated at {:#x}",
                i.address
            ));
        }
    }
    Ok(())
}
pub(crate) fn validate_event_instruction(
    i: &Instruction,
    reset_event_mask_preserved: bool,
) -> Result<(), String> {
    let site = site(i);
    check_effects(i, &site, reset_event_mask_preserved)?;
    if i.opcode == "jal" && i.operands.len() != 1 {
        return Err(format!(
            "unsupported event call link destination at {:#x}",
            i.address
        ));
    }
    let ordinary = |reg: u8| reg < 16;
    if site.reads.iter().copied().all(ordinary) && site.writes.is_none_or(ordinary)
        || i.opcode == "mv"
            && (site.reads.iter().copied().all(ordinary) && matches!(site.writes, Some(21..=26))
                || site.reads == BTreeSet::from([21]) && site.writes.is_some_and(ordinary))
    {
        return Ok(());
    }
    Err(format!(
        "UNSUPPORTED: special-register operation in event frontend at {:#x}: {}",
        i.address, i.text
    ))
}

// Cut the control-flow graph at every GPIO read. A cycle in the remaining
// reachable graph admits an arbitrarily long sequence without another read.
fn read_gap(start: usize, sites: &[Site], ids: &BTreeMap<u64, usize>) -> Gap {
    let mut work = VecDeque::from([(start, 0)]);
    let mut distance = BTreeMap::from([(start, 0)]);
    let mut edges = BTreeMap::<usize, Vec<usize>>::new();
    let mut ends = BTreeSet::new();
    let mut min_gap = None;
    let mut unresolved = false;
    while let Some((id, n)) = work.pop_front() {
        let site = &sites[id];
        unresolved |= site.unresolved || site.successors.is_empty();
        let children = edges.entry(id).or_default();
        for target in &site.successors {
            let Some(&next) = ids.get(target) else {
                unresolved = true;
                continue;
            };
            if sites[next].effects.contains("gpio_read") {
                min_gap = Some(min_gap.map_or(n + 1, |old: usize| old.min(n + 1)));
                ends.insert(id);
            } else {
                children.push(next);
                if let std::collections::btree_map::Entry::Vacant(entry) = distance.entry(next) {
                    entry.insert(n + 1);
                    work.push_back((next, n + 1));
                }
            }
        }
    }
    let mut indegree: BTreeMap<_, usize> = edges.keys().map(|&i| (i, 0)).collect();
    for v in edges.values().flatten() {
        *indegree.get_mut(v).unwrap() += 1;
    }
    let mut ready = VecDeque::from([start]);
    let mut longest = BTreeMap::from([(start, 0)]);
    let mut visited = 0;
    while let Some(id) = ready.pop_front() {
        visited += 1;
        let length = longest[&id] + 1;
        for &next in &edges[&id] {
            let d = longest.entry(next).or_default();
            *d = length.max(*d);
            let n = indegree.get_mut(&next).unwrap();
            *n -= 1;
            if *n == 0 {
                ready.push_back(next);
            }
        }
    }
    let unbounded = unresolved || visited != edges.len() || ends.is_empty();
    Gap {
        address: sites[start].address,
        min_to_next_read_instructions: min_gap,
        max_to_next_read_instructions: if unbounded {
            None
        } else {
            ends.iter().map(|i| longest[i] + 1).max()
        },
        unbounded_or_unresolved: unbounded,
    }
}

pub(crate) fn inspect(dis: &Disassembly) -> Analysis {
    let sites: Vec<_> = dis.instructions.iter().map(site).collect();
    let ids = sites
        .iter()
        .enumerate()
        .map(|(i, s)| (s.address, i))
        .collect();
    let gpio_read_gaps = sites
        .iter()
        .enumerate()
        .filter(|(_, s)| s.effects.contains("gpio_read"))
        .map(|(i, _)| read_gap(i, &sites, &ids))
        .collect();
    let time_or_resource_dependencies = sites
        .iter()
        .flat_map(|s| s.effects.iter().copied())
        .filter(|s| {
            matches!(
                *s,
                "quantum_wait"
                    | "fifo_read_wait"
                    | "fifo_write_wait"
                    | "event_wait"
                    | "cycle_counter_or_core_id"
                    | "memory_read"
                    | "memory_write"
                    | "phantom_fifo_read"
                    | "phantom_quantum_wait"
                    | "phantom_event_wait"
            )
        })
        .collect();
    Analysis {
        scope: "Syntactic paths between disassembly instructions. Distances count retired instructions. Feasibility, stalls, GPIO synchronization and physical pulse widths require separate evidence.",
        sites,
        gpio_read_gaps,
        consecutive_gpio_change_branches: super::sample_changes::analyze(dis),
        time_or_resource_dependencies,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn analyze(s: &str) -> Analysis {
        inspect(&crate::disassembly::parse_listing(s).unwrap())
    }
    #[test]
    fn separates_polling_paths_and_unbounded_gaps() {
        let source =
            "0:  0001  mv x5,gpio\n2:  0001  beqz x5,0\n4:  0001  addi x5,x5,1\n6:  0001  j 0";
        let info = analyze(source);
        let gap = &info.gpio_read_gaps[0];
        assert_eq!(
            (
                gap.min_to_next_read_instructions,
                gap.max_to_next_read_instructions
            ),
            (Some(2), Some(4))
        );
        for tail in ["j 6", "ret", "j 8", "invalid"] {
            let gap = &analyze(&source.replace("j 0", tail)).gpio_read_gaps[0];
            assert_eq!(gap.min_to_next_read_instructions, Some(2));
            assert!(gap.unbounded_or_unresolved);
            assert_eq!(gap.max_to_next_read_instructions, None);
        }
    }
    #[test]
    fn recognizes_resource_reads_writes_and_phantom_operands() {
        let a = analyze(
            "0:  0001  mv x1,quant\n2:  0001  mv fifo0,x5\n4:  0001  mv x5,evwait\n6:  00080037  lui x0,128\na:  01400013  addi x0,x0,20",
        );
        for dep in [
            "quantum_wait",
            "fifo_write_wait",
            "event_wait",
            "phantom_fifo_read",
            "phantom_quantum_wait",
        ] {
            assert!(a.time_or_resource_dependencies.contains(dep), "{dep}");
        }
        assert!(a.gpio_read_gaps.is_empty());
    }
}
