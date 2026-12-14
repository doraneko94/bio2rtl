//! Expand RV32 integer encodings (including the compressed integer forms) into
//! typed operands. Branch targets are PCs in the linked BIO instruction image.
use Operand::{Address, Imm, Mem, Reg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operand {
    Reg(u32),
    Imm(i32),
    Address(u32),
    Mem(i32, u32),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Code(pub &'static str, pub Vec<Operand>);

fn signed(n: u32, bits: u32) -> i32 {
    ((n << (32 - bits)) as i32) >> (32 - bits)
}

pub(crate) fn decode(w: u32, bytes: usize, pc: u32) -> Option<Code> {
    if w & 3 != 3 {
        return (bytes == 2).then(|| compressed(w, pc)).flatten();
    }
    if bytes != 4 {
        return None;
    }
    let d = Reg(w >> 7 & 31);
    let a = Reg(w >> 15 & 31);
    let b = Reg(w >> 20 & 31);
    let f = (w >> 12 & 7) as usize;
    let hi = w >> 25;
    let i = signed(w >> 20, 12);
    let target = |n, bits| Address(pc.wrapping_add_signed(signed(n, bits)));
    Some(match w & 127 {
        0x37 | 0x17 => Code(
            if w & 127 == 0x37 { "lui" } else { "auipc" },
            vec![d, Imm((w >> 12) as i32)],
        ),
        0x6f => Code(
            "jal",
            vec![
                d,
                target(
                    (w >> 31 << 20) | (w & 0xff000) | (w >> 20 & 1) << 11 | (w >> 21 & 1023) << 1,
                    21,
                ),
            ],
        ),
        0x67 if f == 0 => Code("jalr", vec![d, Mem(i, w >> 15 & 31)]),
        0x63 => Code(
            ["beq", "bne", "", "", "blt", "bge", "bltu", "bgeu"]
                .get(f)
                .filter(|op| !op.is_empty())?,
            vec![
                a,
                b,
                target(
                    (w >> 31 << 12) | (w >> 7 & 1) << 11 | (w >> 25 & 63) << 5 | (w >> 8 & 15) << 1,
                    13,
                ),
            ],
        ),
        0x03 => Code(
            ["lb", "lh", "lw", "", "lbu", "lhu"]
                .get(f)
                .filter(|op| !op.is_empty())?,
            vec![d, Mem(i, w >> 15 & 31)],
        ),
        0x23 => Code(
            ["sb", "sh", "sw"].get(f)?,
            vec![b, Mem(signed(hi << 5 | w >> 7 & 31, 12), w >> 15 & 31)],
        ),
        0x13 => {
            let op = match (f, hi) {
                (1, 0) => "slli",
                (5, 0) => "srli",
                (5, 32) => "srai",
                (1 | 5, _) => return None,
                _ => ["addi", "", "slti", "sltiu", "xori", "", "ori", "andi"][f],
            };
            Code(
                op,
                vec![d, a, Imm(if matches!(f, 1 | 5) { i & 31 } else { i })],
            )
        }
        0x33 => Code(
            match (hi, f) {
                (0, _) => ["add", "sll", "slt", "sltu", "xor", "srl", "or", "and"][f],
                (32, 0) => "sub",
                (32, 5) => "sra",
                (1, 0..=3) => ["mul", "mulh", "mulhsu", "mulhu"][f],
                _ => return None,
            },
            vec![d, a, b],
        ),
        0x73 if w == 0x00100073 => Code("ebreak", vec![]),
        _ => return None,
    })
}

fn compressed(h: u32, pc: u32) -> Option<Code> {
    let bit = |n: u32| h >> n & 1;
    let d = Reg(h >> 7 & 31);
    let b = Reg(h >> 2 & 31);
    let p = 8 + (h >> 7 & 7);
    let q = Reg(8 + (h >> 2 & 7));
    let ci = signed(bit(12) << 5 | (h >> 2 & 31), 6);
    let n = bit(5) << 6 | (h >> 10 & 7) << 3 | bit(6) << 2;
    Some(match (h & 3, h >> 13) {
        (0, 0) => {
            let n = (h >> 7 & 15) << 6 | (h >> 11 & 3) << 4 | bit(5) << 3 | bit(6) << 2;
            if n == 0 {
                return None;
            }
            Code("addi", vec![q, Reg(2), Imm(n as i32)])
        }
        (0, 2 | 6) => Code(
            if h >> 13 == 2 { "lw" } else { "sw" },
            vec![q, Mem(n as i32, p)],
        ),
        (1, 0) => Code("addi", vec![d, d, Imm(ci)]),
        (1, 1 | 5) => {
            let off = bit(12) << 11
                | bit(8) << 10
                | (h >> 9 & 3) << 8
                | bit(6) << 7
                | bit(7) << 6
                | bit(2) << 5
                | bit(11) << 4
                | (h >> 3 & 7) << 1;
            Code(
                "jal",
                vec![
                    Reg(u32::from(h >> 13 == 1)),
                    Address(pc.wrapping_add_signed(signed(off, 12))),
                ],
            )
        }
        (1, 2) => Code("addi", vec![d, Reg(0), Imm(ci)]),
        (1, 3) if d == Reg(2) => {
            let off = bit(12) << 9 | (h >> 3 & 3) << 7 | bit(5) << 6 | bit(2) << 5 | bit(6) << 4;
            if off == 0 {
                return None;
            }
            Code("addi", vec![d, d, Imm(signed(off, 10))])
        }
        (1, 3) if ci != 0 => Code("lui", vec![d, Imm(ci & 0xfffff)]),
        (1, 4) => match h >> 10 & 3 {
            0 | 1 if bit(12) == 0 => Code(
                if bit(10) == 0 { "srli" } else { "srai" },
                vec![Reg(p), Reg(p), Imm(ci)],
            ),
            2 => Code("andi", vec![Reg(p), Reg(p), Imm(ci)]),
            3 if bit(12) == 0 => Code(
                ["sub", "xor", "or", "and"][(h >> 5 & 3) as usize],
                vec![Reg(p), Reg(p), q],
            ),
            _ => return None,
        },
        (1, 6 | 7) => {
            let off = bit(12) << 8
                | (h >> 5 & 3) << 6
                | bit(2) << 5
                | (h >> 10 & 3) << 3
                | (h >> 3 & 3) << 1;
            Code(
                if h >> 13 == 6 { "beq" } else { "bne" },
                vec![
                    Reg(p),
                    Reg(0),
                    Address(pc.wrapping_add_signed(signed(off, 9))),
                ],
            )
        }
        (2, 0) if bit(12) == 0 => Code("slli", vec![d, d, Imm(ci)]),
        (2, 2) if d != Reg(0) => Code(
            "lw",
            vec![
                d,
                Mem(
                    ((h >> 2 & 3) << 6 | bit(12) << 5 | (h >> 4 & 7) << 2) as i32,
                    2,
                ),
            ],
        ),
        (2, 6) => Code(
            "sw",
            vec![b, Mem(((h >> 7 & 3) << 6 | (h >> 9 & 15) << 2) as i32, 2)],
        ),
        (2, 4) if b != Reg(0) => Code("add", vec![d, if bit(12) == 1 { d } else { Reg(0) }, b]),
        (2, 4) if d != Reg(0) => Code("jalr", vec![Reg(bit(12)), Mem(0, h >> 7 & 31)]),
        (2, 4) if bit(12) == 1 => Code("ebreak", vec![]),
        _ => return None,
    })
}
