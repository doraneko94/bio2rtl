//! Conservative provenance for branches that compare successive GPIO samples.
//! Facts survive CFG joins only if every incoming edge establishes the same bit.
use crate::disassembly::{
    Disassembly,
    machine::{self, Code, Operand},
};
use Operand::{Address, Imm, Mem, Reg};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bit {
    Unknown,
    Constant(bool),
    Current(u8),
    Previous(u8),
    Changed(u8),
}
use Bit::*;

type Word = [Bit; 32];
type Registers = [Word; 16];
const FREE: Word = [Unknown; 32];

fn constant(n: u32) -> Word {
    std::array::from_fn(|i| Constant(n & (1 << i) != 0))
}
fn literal(word: Word) -> Option<u32> {
    word.into_iter()
        .enumerate()
        .try_fold(0, |n, (i, b)| match b {
            Constant(v) => Some(n | (u32::from(v) << i)),
            _ => None,
        })
}
fn operand(r: &Registers, op: Operand) -> Word {
    match op {
        Reg(0) => constant(0),
        Reg(i @ 1..=15) => r[i as usize],
        Reg(21) => std::array::from_fn(|i| Current(i as u8)),
        Imm(v) => constant(v as u32),
        _ => FREE,
    }
}
fn alu(op: &str, a: Word, b: Word) -> Word {
    let shift = literal(b).map(|i| (i & 31) as usize);
    match op {
        "add" | "addi" if b == constant(0) => a,
        "add" if a == constant(0) => b,
        "sll" | "slli" | "srl" | "srli" | "sra" | "srai" => {
            let Some(n) = shift else { return FREE };
            std::array::from_fn(|i| match op {
                "sll" | "slli" => i.checked_sub(n).map_or(Constant(false), |j| a[j]),
                "srl" | "srli" => a.get(i + n).copied().unwrap_or(Constant(false)),
                _ => a[(i + n).min(31)],
            })
        }
        _ => std::array::from_fn(|i| match (op, a[i], b[i]) {
            ("xor" | "xori", Current(j), Previous(k))
            | ("xor" | "xori", Previous(j), Current(k))
                if j == k =>
            {
                Changed(j)
            }
            ("xor" | "xori", Constant(false), v) | ("xor" | "xori", v, Constant(false)) => v,
            ("xor" | "xori", v, w) if v == w && v != Unknown => Constant(false),
            ("and" | "andi", Constant(false), _) | ("and" | "andi", _, Constant(false)) => {
                Constant(false)
            }
            ("and" | "andi", Constant(true), v) | ("and" | "andi", v, Constant(true)) => v,
            ("or" | "ori", Constant(true), _) | ("or" | "ori", _, Constant(true)) => Constant(true),
            ("or" | "ori", Constant(false), v) | ("or" | "ori", v, Constant(false)) => v,
            (_, _, _) => Unknown,
        }),
    }
}
fn is_branch(op: &str) -> bool {
    matches!(op, "beq" | "bne" | "blt" | "bge" | "bltu" | "bgeu")
}
fn is_store(op: &str) -> bool {
    matches!(op, "sw" | "sh" | "sb")
}
fn transfer(code: &Code, mut state: Registers) -> Registers {
    let (op, args) = (code.0, code.1.as_slice());
    let sources = if is_branch(op) || is_store(op) {
        args
    } else {
        args.get(1..).unwrap_or_default()
    };
    if sources.iter().any(|v| matches!(v, Reg(21) | Mem(_, 21))) {
        for bit in state.iter_mut().flatten() {
            *bit = match *bit {
                Current(i) => Previous(i),
                Previous(_) | Changed(_) => Unknown,
                b => b,
            };
        }
    }
    if is_branch(op) || is_store(op) {
        return state;
    }
    if let Some(&Reg(rd @ 1..=15)) = args.first() {
        state[rd as usize] = match args {
            [_, Imm(upper)] if op == "lui" => constant((*upper as u32) << 12),
            [_, a, b] => alu(op, operand(&state, *a), operand(&state, *b)),
            _ => FREE,
        };
    }
    state
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pc: u64,
    gpio: u8,
    taken_on_change: bool,
}
fn comparison(code: &Code, state: &Registers, pc: u64) -> Option<Change> {
    let [a, b, _] = code.1.as_slice() else {
        return None;
    };
    if !is_branch(code.0) || *a == Reg(21) || *b == Reg(21) {
        return None;
    }
    let left = operand(state, *a);
    let right = operand(state, *b);
    let tested = match code.0 {
        "blt" | "bge" if right == constant(0) => left[31],
        "beq" | "bne" => {
            let tested = if right == constant(0) {
                left
            } else if left == constant(0) {
                right
            } else {
                return None;
            };
            let mut nonzero = tested.into_iter().filter(|&b| b != Constant(false));
            let b = nonzero.next()?;
            if !nonzero.all(|other| other == b) {
                return None;
            }
            b
        }
        _ => return None,
    };
    let Changed(gpio) = tested else { return None };
    Some(Change {
        pc,
        gpio,
        taken_on_change: matches!(code.0, "bne" | "blt"),
    })
}

fn successors(code: &Code, pc: u64, fall: u64) -> Option<Vec<u64>> {
    if let [Reg(a), Reg(b), Address(target)] = code.1.as_slice()
        && a == b
        && *a < 16
        && is_branch(code.0)
    {
        let taken = matches!(code.0, "beq" | "bge" | "bgeu");
        return Some(vec![if taken { u64::from(*target) } else { fall }]);
    }
    crate::word_updates::successors(code, pc, fall).ok()
}

/// None marks a control graph outside this analysis. A detected branch proves
/// only a predicate on consecutive *architectural operand* reads in a fixed image.
pub(super) fn analyze(dis: &Disassembly) -> Option<Vec<Change>> {
    if !dis.executable {
        return None;
    }
    let instructions: BTreeMap<_, _> = dis.instructions.iter().map(|i| (i.address, i)).collect();
    let mut states = BTreeMap::from([(0, [FREE; 16])]);
    let mut work = VecDeque::from([0]);
    let mut predicates = BTreeMap::new();
    while let Some(pc) = work.pop_front() {
        let insn = instructions.get(&pc)?;
        let raw = u32::from_str_radix(&insn.raw_bytes, 16).ok()?;
        let code = machine::decode(raw, insn.raw_bytes.len() / 2, u32::try_from(pc).ok()?)?;
        let state = states[&pc];
        predicates.insert(pc, comparison(&code, &state, pc));
        let next = transfer(&code, state);
        for dest in successors(&code, pc, insn.next_address()?)? {
            match states.entry(dest) {
                std::collections::btree_map::Entry::Vacant(v) => {
                    v.insert(next);
                    work.push_back(dest);
                }
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    let mut widened = false;
                    for (b, &incoming) in entry
                        .get_mut()
                        .iter_mut()
                        .flatten()
                        .zip(next.iter().flatten())
                    {
                        if *b != Unknown && *b != incoming {
                            *b = Unknown;
                            widened = true
                        }
                    }
                    if widened {
                        work.push_back(dest);
                    }
                }
            }
        }
    }
    Some(predicates.into_values().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = "00000000 <_start>:
0: 000a8413 mv x8,x21
4: 00040193 mv x3,x8
8: 000a8413 mv x8,x21
c: 003444b3 xor x9,x8,x3
10: 00e49493 slli x9,x9,0xe
14: fe04c8e3 bltz x9,4
18: fe0006e3 beqz x0,4
";

    #[test]
    fn follows_both_loop_edges_and_checks_sample_age() {
        let changes = |text: &str| analyze(&crate::disassembly::parse(text).unwrap()).unwrap();
        assert_eq!(
            changes(LISTING),
            vec![Change {
                pc: 20,
                gpio: 17,
                taken_on_change: true
            }]
        );
        let inverted = LISTING.replace("fe04c8e3 bltz", "fe04d8e3 bgez");
        assert!(!changes(&inverted)[0].taken_on_change);
        let moved_pin = LISTING.replace("00e49493 slli x9,x9,0xe", "00d49493 slli x9,x9,0xd");
        assert_eq!(changes(&moved_pin)[0].gpio, 18);
        let duplicate = LISTING.replace("003444b3 xor x9,x8,x3", "008444b3 xor x9,x8,x8");
        assert!(changes(&duplicate).is_empty());
        let zero = LISTING.replace("00040193 mv x3,x8", "00000193 li x3,0");
        assert!(changes(&zero).is_empty());
    }
}
