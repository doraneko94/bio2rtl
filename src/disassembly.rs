pub(crate) mod machine;
pub(crate) mod report_image;
mod spelling;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([0-9a-fA-F]+)\s+<([^>]+)>:\s*$").unwrap());
static INSTRUCTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*([A-Za-z0-9_.$]+):\s+([0-9a-fA-F][0-9a-fA-F ]*?)\s{2,}([a-zA-Z0-9_.]+)(?:\s+(.*?))?\s*$")
        .unwrap()
});
static EXECUTABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*([0-9a-fA-F]+):\s+([0-9a-fA-F]{8}|[0-9a-fA-F]{4}|[0-9a-fA-F]{2}(?:[ 	]+[0-9a-fA-F]{2}){1,3})[ 	]+([a-zA-Z_.][a-zA-Z0-9_.]*)(?:\s+(.*?))?\s*$").unwrap()
});
static TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9a-fA-F]+)(?:\s+<.*>)?$").unwrap());

/// A pure RV32 ALU write to the Quantum port. Its result is discarded by
/// the register file. An encoded x20 on either read port can stall earlier.
pub fn is_quantum_write(word: u32, bytes: usize) -> bool {
    if bytes == 2 {
        // C.LI sets both BIO read ports to x0. C.ADDI to the same
        // destination reads x20 first and is not a pure Quantum write.
        use machine::Operand::Reg;
        return machine::decode(word, bytes, 0)
            .is_some_and(|op| op.0 == "addi" && matches!(op.1.as_slice(), [Reg(20), Reg(0), _]));
    }
    bytes == 4
        && matches!(word & 127, 0x13 | 0x33)
        && (word >> 7) & 31 == 20
        && (word >> 15) & 31 < 16
        && (word >> 20) & 31 != 20
        && (word & 127 == 0x13 || (word >> 20) & 31 < 16)
        && machine::decode(word, bytes, 0).is_some()
}

#[derive(Debug, Serialize)]
pub struct Instruction {
    pub address: u64,
    pub raw_bytes: String,
    pub opcode: String,
    pub operands: Vec<String>,
    pub text: String,
    pub source_line: usize,
    pub label: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Conditional,
    Jump,
    Call,
    IndirectOrReturn,
    Sequential,
}

impl Instruction {
    /// Check a normalized 16/32-bit word against its operand text and replace
    /// the listing spelling by the canonical BIO operation. Unsupported words
    /// return false. A contradictory spelling of a supported word is an error.
    pub fn validate_encoding(&mut self, operand_text: &str) -> Result<bool, String> {
        if !matches!(self.raw_bytes.len(), 4 | 8)
            || !self.raw_bytes.bytes().all(|v| v.is_ascii_hexdigit())
        {
            return Err("expected a normalized 16- or 32-bit hexadecimal word".into());
        }
        let raw = u32::from_str_radix(&self.raw_bytes, 16).map_err(|e| e.to_string())?;
        let pc = u32::try_from(self.address).map_err(|e| e.to_string())?;
        let Some(code) = machine::decode(raw, self.raw_bytes.len() / 2, pc) else {
            return Ok(false);
        };
        code.validate(self, operand_text)?;
        Ok(true)
    }
    pub fn next_address(&self) -> Option<u64> {
        self.address.checked_add((self.raw_bytes.len() / 2) as u64)
    }

    pub fn control(&self) -> Control {
        match self.opcode.as_str() {
            "beq" | "bne" | "blt" | "bge" | "bltu" | "bgeu" | "beqz" | "bnez" | "blez" | "bgez"
            | "bltz" | "bgtz" => Control::Conditional,
            "jal" => Control::Call,
            "j" => Control::Jump,
            "jr" | "jalr" | "ret" => Control::IndirectOrReturn,
            _ => Control::Sequential,
        }
    }

    pub fn target(&self) -> Option<u64> {
        if self.control() == Control::Sequential {
            return None;
        }
        let m = TARGET.captures(self.operands.last()?)?;
        u64::from_str_radix(&m[1], 16).ok()
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Disassembly {
    #[serde(skip)]
    pub(crate) executable: bool,
    pub instructions: Vec<Instruction>,
    pub labels: BTreeMap<String, u64>,
    #[serde(skip)]
    pub(crate) ambiguous_symbols: BTreeSet<String>,
    pub address_to_label: BTreeMap<u64, String>,
}

pub fn parse(source: &str) -> Result<Disassembly, String> {
    #[cfg(feature = "historical-fixtures")]
    if TEXT_REGRESSION.load(std::sync::atomic::Ordering::Relaxed) {
        return parse_listing(source);
    }
    parse_impl(source, true)
}

// Only the separate Cargo regression example selects mnemonic-only input.
// Installed executables have no CLI option or environment switch for this.
#[cfg(feature = "historical-fixtures")]
static TEXT_REGRESSION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(feature = "historical-fixtures")]
pub fn historical_regression_cli() -> std::process::ExitCode {
    TEXT_REGRESSION.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::cli::main()
}

/// Syntax-only input for archived compiler and IR tests. Never an executable certificate.
pub fn parse_listing(source: &str) -> Result<Disassembly, String> {
    parse_impl(source, false)
}

fn parse_impl(source: &str, executable: bool) -> Result<Disassembly, String> {
    let mut dis = Disassembly {
        executable,
        ..Default::default()
    };
    let mut label = None;
    let mut pending = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let number = index + 1;
        let hex = |token: &str| {
            u64::from_str_radix(token, 16)
                .map_err(|_| format!("invalid address {token:?} at line {number}"))
        };
        if let Some(m) = LABEL.captures(line) {
            let address = hex(&m[1])?;
            if executable
                && address
                    != dis
                        .instructions
                        .last()
                        .and_then(Instruction::next_address)
                        .unwrap_or(0)
            {
                return Err(format!(
                    "symbol {} at line {number} does not name the next instruction boundary",
                    &m[2]
                ));
            }
            let name = &m[2];
            if executable
                && dis
                    .labels
                    .get(name)
                    .is_some_and(|&previous| previous != address)
            {
                dis.ambiguous_symbols.insert(name.into());
                dis.labels.remove(name);
            } else if !dis.ambiguous_symbols.contains(name) {
                dis.labels.insert(name.into(), address);
            }
            dis.address_to_label.insert(address, m[2].into());
            label = Some(m[2].into());
            continue;
        }
        let pattern = if executable {
            &EXECUTABLE
        } else {
            &INSTRUCTION
        };
        let Some(m) = pattern.captures(line) else {
            if executable {
                let line = line.trim();
                if !(line.is_empty()
                    || line.starts_with('#')
                    || line.split_once(':').is_some_and(|(file, kind)| {
                        !file.trim().is_empty() && kind.trim() == "file format elf32-littleriscv"
                    })
                    || line.starts_with("Disassembly of section ") && line.ends_with(':'))
                {
                    return Err(format!("invalid listing at line {number}: {line}"));
                }
            }
            continue;
        };
        let token = &m[1];
        let previous = dis.instructions.last();
        let address = if token.bytes().all(|c| c.is_ascii_hexdigit()) {
            hex(token)?
        } else if executable {
            return Err(format!(
                "invalid instruction address {token:?} at line {number}"
            ));
        } else {
            previous
                .and_then(Instruction::next_address)
                .ok_or_else(|| format!("cannot recover address {token:?} at line {number}"))?
        };
        if let Some(prev) = previous
            && (address <= prev.address
                || (label.is_none() && prev.next_address().is_none_or(|next| address < next)))
        {
            return Err(format!(
                "overlapping or unordered address 0x{address:x} at line {number}"
            ));
        }
        if executable
            && (address != previous.and_then(Instruction::next_address).unwrap_or(0)
                || address >= 4096
                || address % 2 != 0)
        {
            return Err(format!(
                "noncontiguous or invalid executable address {address:#x} at line {number}"
            ));
        }
        let raw_bytes = if executable && m[2].contains(char::is_whitespace) {
            m[2].split_whitespace().rev().collect()
        } else {
            m[2].replace(' ', "")
        };
        if raw_bytes.is_empty() || raw_bytes.len() % 2 != 0 {
            return Err(format!("invalid instruction byte length at line {number}"));
        }
        let operands = m
            .get(4)
            .map_or("", |s| s.as_str())
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        let mut instruction = Instruction {
            address,
            raw_bytes,
            opcode: m[3].to_ascii_lowercase(),
            operands,
            text: line.trim().into(),
            source_line: number,
            label: label.take(),
        };
        if executable {
            if instruction.next_address().is_none_or(|end| end > 4096) {
                return Err("exceeds BIO core instruction memory".into());
            }
            let text = m.get(4).map_or("", |v| v.as_str());
            match instruction.validate_encoding(text) {
                Ok(true) => (),
                Ok(false) => {
                    return Err(format!(
                        "unsupported BIO encoding {} at {address:#x} (line {number})",
                        instruction.raw_bytes
                    ));
                }
                Err(e) => pending.push((dis.instructions.len(), text, e)),
            }
        }
        dis.instructions.push(instruction);
    }
    if dis.instructions.is_empty() {
        return Err("no instructions in disassembly".into());
    }
    if executable {
        for (index, text, error) in pending {
            let corrected = spelling::mapped_target(text, &dis);
            let ins = &mut dis.instructions[index];
            if !corrected.is_some_and(|args| {
                ins.validate_encoding(&args) == Ok(true) && ins.target().is_some()
            }) {
                return Err(format!(
                    "at {:#x} (line {}): {error}",
                    ins.address, ins.source_line
                ));
            }
        }
        for ins in &dis.instructions {
            if let Some(pc) = ins.target()
                && dis
                    .instructions
                    .binary_search_by_key(&pc, |i| i.address)
                    .is_err()
            {
                return Err(format!(
                    "target {pc:#x} at {:#x} is not an instruction boundary",
                    ins.address
                ));
            }
        }
    }
    Ok(dis)
}

pub struct FirmwareImage {
    pub bytes: Vec<u8>,
    pub zero_filled_ranges: Vec<(usize, usize)>,
}

pub fn image_from_listing(
    dis: &std::path::Path,
) -> Result<FirmwareImage, Box<dyn std::error::Error>> {
    let program = parse_impl(&std::fs::read_to_string(dis)?, true)?;
    firmware_image(program)
}

pub fn firmware_image(program: Disassembly) -> Result<FirmwareImage, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    let mut gaps = Vec::new();
    for ins in program.instructions {
        let address = usize::try_from(ins.address)?;
        if address < bytes.len() || address >= 4096 {
            return Err(format!("invalid BIO address {address:#x}").into());
        }
        if address != bytes.len() {
            gaps.push((bytes.len(), address));
            bytes.resize(address, 0);
        }
        match ins.raw_bytes.len() {
            4 => bytes.extend(u16::from_str_radix(&ins.raw_bytes, 16)?.to_le_bytes()),
            8 => bytes.extend(u32::from_str_radix(&ins.raw_bytes, 16)?.to_le_bytes()),
            _ => return Err(format!("unsupported machine word at {:#x}", ins.address).into()),
        }
    }
    if bytes.len() > 4096 {
        return Err("exceeds BIO core instruction memory".into());
    }
    Ok(FirmwareImage {
        bytes,
        zero_filled_ranges: gaps,
    })
}

#[cfg(test)]
mod quantum_tests {
    use super::is_quantum_write;

    #[test]
    fn compressed_immediate_write_to_quantum_has_no_source_port_wait() {
        for imm in 0..64 {
            let encoded = ((imm & 32) << 7) | ((imm & 31) << 2);
            assert!(is_quantum_write(0x4a01 | encoded, 2)); // c.li x20, imm
            assert!(!is_quantum_write(0x0a01 | encoded, 2)); // c.addi x20, imm
            assert!(!is_quantum_write(0x4a81 | encoded, 2)); // c.li x21, imm
        }
    }
}
