//! Compare the listing against spellings of the decoded instruction. Operand
//! kinds come from the encoding, so register names and target PCs cannot alias.
use super::{
    Instruction,
    machine::{
        Code,
        Operand::{self, Address, Imm, Mem, Reg},
    },
};

const ABI: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];
const SPECIAL: [&str; 16] = [
    "fifo0", "fifo1", "fifo2", "fifo3", "quant", "gpio", "gpset", "gpclrn", "dirout", "dirin",
    "gpmask", "evmask", "evset", "evclr", "evwait", "idclk",
];

fn reg(s: &str) -> Option<u32> {
    if let Some(n) = s.strip_prefix('x') {
        return n.parse::<u32>().ok().filter(|n| *n < 32);
    }
    if s == "fp" {
        return Some(8);
    }
    ABI.iter()
        .position(|&r| r == s)
        .or_else(|| SPECIAL.iter().position(|&r| r == s).map(|i| i + 16))
        .map(|i| i as u32)
}
fn num(s: &str) -> Option<i32> {
    if let Some(n) = s.strip_prefix("0x") {
        return u32::from_str_radix(n, 16).ok().map(|n| n as i32);
    }
    if let Some(n) = s.strip_prefix("-0x") {
        return i64::from_str_radix(n, 16)
            .ok()
            .and_then(|n| i32::try_from(-n).ok());
    }
    s.parse().ok()
}
fn matches_arg(arg: Operand, text: &str) -> bool {
    match arg {
        Reg(r) => reg(text) == Some(r),
        Imm(i) => num(text) == Some(i),
        Address(a) => {
            let mut words = text.splitn(2, char::is_whitespace);
            let hex = words.next().unwrap_or("");
            u32::from_str_radix(hex.trim_start_matches("0x"), 16).ok() == Some(a)
                && words.next().is_none_or(|label| {
                    label.trim().starts_with('<') && label.trim().ends_with('>')
                })
        }
        Mem(off, r) => text
            .strip_suffix(')')
            .and_then(|m| m.split_once('('))
            .is_some_and(|(n, base)| {
                reg(base) == Some(r) && (num(n) == Some(off) || n.is_empty() && off == 0)
            }),
    }
}
fn register_name(r: u32) -> String {
    if r < 16 {
        format!("x{r}")
    } else {
        SPECIAL[(r - 16) as usize].into()
    }
}
/// bio-sim's ABI-to-BIO token substitution can also rewrite a bare
/// hexadecimal objdump destination (e.g. a6). Reverse it only when a
/// separately declared symbol and its offset corroborate the address.
/// The caller then validates the complete instruction against its encoding.
pub(super) fn mapped_target(operands: &str, dis: &super::Disassembly) -> Option<String> {
    let args = operands.split('#').next()?.trim();
    let split = args.rfind(',').map_or(0, |i| i + 1);
    let (mapped, label) = args[split..].trim().split_once(char::is_whitespace)?;
    let r = reg(mapped)?;
    if mapped != register_name(r)
        || dis.labels.contains_key(mapped)
        || dis.ambiguous_symbols.contains(mapped)
    {
        return None;
    }
    let hex = ABI[r as usize];
    let target = u64::from_str_radix(hex, 16).ok()?;
    let label = label.trim().strip_prefix('<')?.strip_suffix('>')?;
    if dis.ambiguous_symbols.contains(label) {
        return None;
    }
    let address = if let Some(&address) = dis.labels.get(label) {
        address
    } else {
        let (name, offset) = label.rsplit_once("+0x")?;
        dis.labels
            .get(name)?
            .checked_add(u64::from_str_radix(offset, 16).ok()?)?
    };
    (address == target).then(|| format!("{}{hex}", &args[..split]))
}

pub(super) fn render(arg: &Operand) -> String {
    match *arg {
        Reg(r) => register_name(r),
        Imm(i) => i.to_string(),
        Address(a) => format!("{a:x}"),
        Mem(n, r) => format!("{n}({})", register_name(r)),
    }
}

impl Code {
    // Prefer the same semantic vocabulary consumed by the event frontend.
    fn preferred(&self) -> Code {
        match (self.0, self.1.as_slice()) {
            ("addi", [Reg(0), Reg(0), Imm(0)]) => Code("nop", vec![]),
            ("addi", [d, Reg(0), n]) => Code("li", vec![*d, *n]),
            ("addi", [d, a, Imm(0)]) | ("add", [d, Reg(0), a]) => Code("mv", vec![*d, *a]),
            ("jal", [Reg(0), pc]) => Code("j", vec![*pc]),
            ("jal", [Reg(1), pc]) => Code("jal", vec![*pc]),
            ("jalr", [Reg(0), Mem(0, 1)]) => Code("ret", vec![]),
            ("jalr", [Reg(0), Mem(0, r)]) => Code("jr", vec![Reg(*r)]),
            ("beq" | "bne", [a, Reg(0), pc]) => {
                Code(if self.0 == "beq" { "beqz" } else { "bnez" }, vec![*a, *pc])
            }
            ("andi", [d, a, Imm(255)]) => Code("zext.b", vec![*d, *a]),
            _ => Code(self.0, self.1.clone()),
        }
    }
    fn spellings(&self, compressed: bool) -> Vec<Code> {
        let mut forms = vec![self.preferred(), Code(self.0, self.1.clone())];
        match (self.0, self.1.as_slice()) {
            ("jalr", [d, Mem(off, r)]) => {
                forms.push(Code("jalr", vec![*d, Reg(*r), Imm(*off)]));
                if *off == 0 && *d == Reg(1) {
                    forms.push(Code("jalr", vec![Reg(*r)]));
                }
                if *off == 0 && *d == Reg(0) {
                    forms.push(Code("jr", vec![Reg(*r)]));
                }
            }
            ("addi", [d, Reg(0), Imm(0)]) => {
                forms.push(Code("mv", vec![*d, Reg(0)]));
                forms.push(Code("li", vec![*d, Imm(0)]));
            }
            ("lui", [d, Imm(n)]) => forms.push(Code("li", vec![*d, Imm(n << 12)])),
            ("xori", [d, a, Imm(-1)]) => forms.push(Code("not", vec![*d, *a])),
            ("sub", [d, Reg(0), a]) => forms.push(Code("neg", vec![*d, *a])),
            ("sltiu", [d, a, Imm(1)]) => forms.push(Code("seqz", vec![*d, *a])),
            ("sltu", [d, Reg(0), a]) => forms.push(Code("snez", vec![*d, *a])),
            ("bge" | "blt" | "bgeu" | "bltu", [a, b, pc]) => {
                let inverse = match self.0 {
                    "bge" => "ble",
                    "blt" => "bgt",
                    "bgeu" => "bleu",
                    _ => "bgtu",
                };
                forms.push(Code(inverse, vec![*b, *a, *pc]));
                if matches!(self.0, "bge" | "blt") {
                    if *a == Reg(0) {
                        forms.push(Code(
                            if self.0 == "bge" { "blez" } else { "bgtz" },
                            vec![*b, *pc],
                        ));
                    }
                    if *b == Reg(0) {
                        forms.push(Code(
                            if self.0 == "bge" { "bgez" } else { "bltz" },
                            vec![*a, *pc],
                        ));
                    }
                }
            }
            _ => (),
        }
        if compressed {
            match (self.0, self.1.as_slice()) {
                (op, [d, a, b]) if d == a => forms.push(Code(op, vec![*d, *b])),
                _ => (),
            }
        }
        forms
    }
    pub(super) fn validate(&self, ins: &mut Instruction, operands: &str) -> Result<(), String> {
        let short = ins.raw_bytes.len() == 4;
        let spelling = ins.opcode.strip_prefix("c.");
        let mut op = spelling.unwrap_or(&ins.opcode);
        if let Some(name) = spelling {
            if !short {
                return Err("compressed mnemonic on 32-bit instruction".into());
            }
            let bits = u16::from_str_radix(&ins.raw_bytes, 16).map_err(|e| e.to_string())?;
            let encoded = match (bits & 3, bits >> 13) {
                (0, 0) => "addi4spn",
                (1, 0) if bits >> 7 & 31 == 0 && name == "nop" => "nop",
                (1, 2) => "li",
                (1, 3) if bits >> 7 & 31 == 2 => "addi16sp",
                (1, 5) => "j",
                (1, 6) => "beqz",
                (1, 7) => "bnez",
                (2, 2) => "lwsp",
                (2, 6) => "swsp",
                (2, 4) if self.0 == "jalr" && bits & 0x1000 == 0 => "jr",
                (2, 4) if self.0 == "add" && bits & 0x1000 == 0 => "mv",
                _ if matches!(self.0, "slli" | "srli" | "srai")
                    && self.1.last() == Some(&Imm(0))
                    && name.strip_suffix("64") == Some(self.0) =>
                {
                    name
                }
                _ => self.0,
            };
            if name != encoded {
                return Err(format!(
                    "compressed word encodes c.{encoded}, listing says c.{name}"
                ));
            }
            op = match name {
                "lwsp" => "lw",
                "swsp" => "sw",
                "addi16sp" | "addi4spn" => "addi",
                "slli64" | "srli64" | "srai64" => self.0,
                x => x,
            };
        }
        let args = operands.split('#').next().unwrap_or("").trim();
        let supplied: Vec<_> = if args.is_empty() {
            vec![]
        } else {
            args.split(',').map(str::trim).collect()
        };
        let matches = |c: &Code| {
            c.0 == op
                && c.1.len() == supplied.len()
                && c.1.iter().zip(&supplied).all(|(a, s)| matches_arg(*a, s))
        };
        let mut forms = self.spellings(spelling.is_some());
        if spelling == Some("addi4spn") {
            forms.push(Code("addi", vec![self.1[0], self.1[2]]));
        }
        if spelling == Some("nop") && self.0 == "addi" {
            forms.push(Code("nop", vec![self.1[2]]));
        }
        if matches!(spelling, Some("slli64" | "srli64" | "srai64")) {
            // GNU uses these spellings for a zero encoded shamt. BIO's RV32
            // barrel shifter uses the low five bits. Keep the actual registers.
            forms.push(Code(self.0, vec![self.1[0]]));
        }
        if !forms.iter().any(matches) {
            return Err(format!(
                "machine word decodes as {} {}, listing says {}",
                self.0,
                self.1.iter().map(render).collect::<Vec<_>>().join(","),
                ins.text
            ));
        }
        let preferred = self.preferred();
        // Preserve only the verified numeric spelling. Listing comments never
        // become part of a semantic operand.
        let same = matches(&preferred);
        let args = preferred
            .1
            .iter()
            .enumerate()
            .map(|(i, a)| {
                if same
                    && matches!(a, Imm(_))
                    && let Some(original) = supplied.get(i)
                {
                    return (*original).into();
                }
                render(a)
            })
            .collect();
        ins.opcode = preferred.0.into();
        ins.operands = args;
        Ok(())
    }
}
