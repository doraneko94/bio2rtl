use crate::cfg;
use crate::disassembly::{Control, Disassembly, Instruction};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Debug, Clone, Deserialize, Serialize, Copy, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OpKind {
    Assign,
    Const,
    Add,
    And,
    Or,
    Xor,
    Ult,
    Shl,
    Shr,
    Load,
    Store,
    GpioRead,
    GpioWrite,
    GpioSet,
    GpioClearN,
    GpioDirSet,
    GpioDirClear,
    GpioMask,
    Branch,
    Jump,
    Call,
    Return,
    StateWrite,
    Phi,
}

impl OpKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Assign => "ASSIGN",
            Self::Const => "CONST",
            Self::Add => "ADD",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Xor => "XOR",
            Self::Ult => "ULT",
            Self::Shl => "SHL",
            Self::Shr => "SHR",
            Self::Load => "LOAD",
            Self::Store => "STORE",
            Self::GpioRead => "GPIO_READ",
            Self::GpioWrite => "GPIO_WRITE",
            Self::GpioSet => "GPIO_SET",
            Self::GpioClearN => "GPIO_CLEAR_N",
            Self::GpioDirSet => "GPIO_DIR_SET",
            Self::GpioDirClear => "GPIO_DIR_CLEAR",
            Self::GpioMask => "GPIO_MASK",
            Self::Branch => "BRANCH",
            Self::Jump => "JUMP",
            Self::Call => "CALL",
            Self::Return => "RETURN",
            Self::StateWrite => "STATE_WRITE",
            Self::Phi => "PHI",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IrOp {
    pub kind: OpKind,
    pub address: Option<u64>,
    pub dst: Option<String>,
    pub args: Vec<String>,
    pub target: Option<u64>,
    pub comment: String,
}

impl IrOp {
    fn discarded_alu_write(&self) -> bool {
        self.dst.as_deref() == Some("x0")
            && matches!(
                self.kind,
                OpKind::Assign
                    | OpKind::Const
                    | OpKind::Add
                    | OpKind::And
                    | OpKind::Or
                    | OpKind::Xor
                    | OpKind::Ult
                    | OpKind::Shl
                    | OpKind::Shr
            )
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IrBlock {
    pub id: usize,
    pub start: u64,
    pub ops: Vec<IrOp>,
    pub successors: Vec<usize>,
    pub predecessors: Vec<usize>,
}

pub(crate) fn reg(name: &str) -> String {
    const NAMES: [&str; 32] = [
        "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
        "a5", "fifo0", "fifo1", "fifo2", "fifo3", "quant", "gpio", "gpset", "gpclrn", "dirout",
        "dirin", "gpmask", "evmask", "evset", "evclr", "evwait", "idclk",
    ];
    let name = name.trim();
    if name == "fp" {
        return "x8".to_owned();
    }
    if let Some(index) = NAMES.iter().position(|&s| s == name) {
        return format!("x{index}");
    }
    if let Some(suffix) = name.strip_prefix('x')
        && suffix.bytes().all(|c| c.is_ascii_digit())
        && let Ok(index @ 0..=31) = suffix.parse::<u8>()
    {
        return format!("x{index}");
    }
    name.to_owned()
}

fn memory_address(raw: &str) -> String {
    static MEMORY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(-?[0-9]+)\(([^)]+)\)$").unwrap());
    let value = raw.split('#').next().unwrap_or_default().trim();
    let Some(m) = MEMORY.captures(value) else {
        return value.into();
    };
    let offset = m[1].trim_start_matches('-').trim_start_matches('0');
    let base = reg(&m[2]);
    if offset.is_empty() {
        return base;
    }
    let sign = if m[1].starts_with('-') { '-' } else { '+' };
    format!("{base}{sign}{offset}")
}

fn lower(insn: &Instruction, executable: bool) -> Result<IrOp, String> {
    use OpKind::*;
    let opcode = insn.opcode.as_str();
    let error = |reason: &str| {
        format!(
            "{reason} at line {} (0x{:x}): {}",
            insn.source_line, insn.address, insn.text
        )
    };
    let arg = |i: usize| {
        insn.operands
            .get(i)
            .map(String::as_str)
            .ok_or_else(|| error("missing operand"))
    };
    let mut dst = None;
    let mut args = Vec::new();
    let mut target = None;
    let mut comment = String::new();
    // Historical listing-only imports retain the Python frontend vocabulary.
    // Extended arithmetic and branch semantics require a validated encoding.
    if !executable
        && matches!(
            opcode,
            "xor" | "xori" | "ori" | "sll" | "sltiu" | "sltu" | "bge"
        )
    {
        return Err(error("unsupported instruction"));
    }
    let kind = match opcode {
        "mv" => {
            if insn.operands.len() != 2 {
                return Err(error("invalid mv operands"));
            }
            let (to, from) = (reg(arg(0)?), reg(arg(1)?));
            if from == "x21" {
                dst = Some(to);
                GpioRead
            } else {
                args.push(from);
                match to.as_str() {
                    "x21" => GpioWrite,
                    "x22" => GpioSet,
                    "x23" => GpioClearN,
                    "x24" => GpioDirSet,
                    "x25" => GpioDirClear,
                    "x26" => GpioMask,
                    _ => {
                        dst = Some(to);
                        Assign
                    }
                }
            }
        }
        "li" | "lui" => {
            dst = Some(reg(arg(0)?));
            let value = arg(1)?;
            args.push(if opcode == "lui" {
                format!("({value} << 12)")
            } else {
                value.into()
            });
            Const
        }
        "addi" | "add" | "andi" | "and" | "or" | "ori" | "xor" | "xori" | "sltu" | "sltiu"
        | "sll" | "slli" | "srli" | "srl" | "zext.b" => {
            dst = Some(reg(arg(0)?));
            args.push(reg(arg(1)?));
            args.push(match opcode {
                "zext.b" => "0xff".into(),
                "addi" | "andi" | "ori" | "xori" | "sltiu" | "slli" | "srli" => arg(2)?.into(),
                _ => reg(arg(2)?),
            });
            match opcode {
                "addi" | "add" => Add,
                "andi" | "and" | "zext.b" => And,
                "or" | "ori" => Or,
                "xor" | "xori" => Xor,
                "sltu" | "sltiu" => Ult,
                "sll" | "slli" => Shl,
                _ => Shr,
            }
        }
        "lbu" | "lw" => {
            dst = Some(reg(arg(0)?));
            args.push(memory_address(arg(1)?));
            comment = opcode.into();
            Load
        }
        "sw" => {
            args.extend([memory_address(arg(1)?), reg(arg(0)?)]);
            Store
        }
        "j" | "jal" => {
            target = Some(
                insn.target()
                    .ok_or_else(|| error("unresolved direct target"))?,
            );
            if opcode == "j" { Jump } else { Call }
        }
        "ret" => Return,
        _ if insn.control() == Control::Conditional => {
            target = Some(
                insn.target()
                    .ok_or_else(|| error("unresolved branch target"))?,
            );
            let lhs = reg(arg(0)?);
            comment = match opcode {
                "beqz" => format!("{lhs} == 0"),
                "bnez" => format!("{lhs} != 0"),
                "bge" => format!("signed({lhs}) >= signed({})", reg(arg(1)?)),
                "blt" => format!("signed({lhs}) < signed({})", reg(arg(1)?)),
                "beq" | "bne" | "bltu" | "bgeu" => {
                    let op = match opcode {
                        "beq" => "==",
                        "bne" => "!=",
                        "bltu" => "<u",
                        _ => ">=u",
                    };
                    format!("{lhs} {op} {}", reg(arg(1)?))
                }
                _ => return Err(error("unsupported conditional branch")),
            };
            Branch
        }
        _ => return Err(error("unsupported instruction")),
    };
    Ok(IrOp {
        kind,
        address: Some(insn.address),
        dst,
        args,
        target,
        comment,
    })
}

/// The importable legacy frontend reported the first 32 unsupported operations together.
pub(crate) fn frontend_lower_error(dis: &Disassembly, error: String) -> String {
    use crate::event_relation::quoted_name;
    if !(error.starts_with("unsupported ") || error.starts_with("invalid mv operands")) {
        return error;
    }
    let rows: Vec<_> = dis
        .instructions
        .iter()
        .filter_map(|insn| {
            let reason = lower(insn, dis.executable).err()?;
            let (args, comment) = if reason.starts_with("invalid mv operands") {
                (vec![quoted_name(&insn.text)], "")
            } else if reason.starts_with("unsupported ") {
                (
                    std::iter::once(&insn.opcode)
                        .chain(&insn.operands)
                        .map(|s| quoted_name(s))
                        .collect(),
                    insn.text.as_str(),
                )
            } else {
                return None;
            };
            Some(format!(
                "{{'address': {}, 'args': [{}], 'comment': {}}}",
                insn.address,
                args.join(", "),
                quoted_name(comment)
            ))
        })
        .take(32)
        .collect();
    format!(
        "unsupported BIO/RISC-V instructions after lowering: [{}]",
        rows.join(", ")
    )
}

pub fn lower_cfg(dis: &Disassembly) -> Result<Vec<IrBlock>, String> {
    if dis.executable {
        let unchanged_mask = crate::timing::reset_event_mask_preserved(dis);
        for insn in &dis.instructions {
            crate::timing::validate_event_instruction(insn, unchanged_mask)?;
        }
    }
    cfg::build(dis)
        .into_iter()
        .enumerate()
        .map(|(id, block)| {
            let insns = &dis.instructions[block.instructions];
            Ok(IrBlock {
                id,
                start: insns[0].address,
                ops: insns
                    .iter()
                    .filter(|i| !dis.executable || i.opcode != "nop")
                    .map(|i| lower(i, dis.executable))
                    .filter(|op| {
                        !dis.executable || !op.as_ref().is_ok_and(IrOp::discarded_alu_write)
                    })
                    .collect::<Result<_, _>>()?,
                successors: block.successors,
                predecessors: block.predecessors,
            })
        })
        .collect()
}

/// Plain-text display of a legacy frontend operation, including extension opcodes.
pub(crate) fn display(op: &serde_json::Value) -> Result<String, String> {
    use crate::semantic_json::{items, name, wide_int};
    use num_traits::Signed;
    let hex = |v: &serde_json::Value| -> Result<String, String> {
        if v.is_null() {
            return Err("unsupported format string passed to NoneType.__format__".into());
        }
        let n = wide_int(v)?;
        Ok(if n.is_negative() {
            format!("-{:03x}", -n)
        } else {
            format!("{n:04x}")
        })
    };
    let prefix = if op["address"].is_null() {
        String::new()
    } else {
        format!("0x{}: ", hex(&op["address"])?)
    };
    let dst = op["dst"].as_str().unwrap_or("None");
    let args = items(&op["args"]);
    let arg = |i: usize| name(args.get(i).ok_or("list index out of range")?);
    let kind = name(&op["kind"])?;
    let text = match kind {
        "ASSIGN" | "CONST" | "STATE_WRITE" => format!("{dst} := {}", arg(0)?),
        "ADD" | "AND" | "OR" | "XOR" | "ULT" | "SHL" | "SHR" => {
            let operator = match kind {
                "ADD" => "+",
                "AND" => "&",
                "OR" => "|",
                "XOR" => "^",
                "ULT" => "<u",
                "SHL" => "<<",
                _ => ">>",
            };
            format!("{dst} := {} {operator} {}", arg(0)?, arg(1)?)
        }
        "LOAD" => format!("{dst} := MEM[{}]", arg(0)?),
        "STORE" => format!("MEM[{}] := {}", arg(0)?, arg(1)?),
        "GPIO_READ" => format!("{dst} := GPIO_IN"),
        "GPIO_WRITE" | "GPIO_SET" | "GPIO_CLEAR_N" | "GPIO_DIR_SET" | "GPIO_DIR_CLEAR" => {
            format!("{kind}({})", arg(0)?)
        }
        "GPIO_MASK" => format!("GPIO_MASK := {}", arg(0)?),
        "BRANCH" => format!(
            "IF {} -> 0x{}",
            op["comment"].as_str().unwrap_or(""),
            hex(&op["target"])?
        ),
        "JUMP" | "CALL" => format!(
            "{} 0x{}",
            if kind == "JUMP" { "GOTO" } else { "CALL" },
            hex(&op["target"])?
        ),
        "RETURN" => "RETURN".into(),
        _ => format!(
            "{kind} {}",
            args.iter()
                .map(name)
                .collect::<Result<Vec<_>, _>>()?
                .join(", ")
        ),
    };
    Ok(prefix + &text)
}
