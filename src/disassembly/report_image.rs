//! Read-only inventory of bio-sim listings which explicitly mark the end of code.
//! The loader's linked .bin supplies both the relocated operands and the data.
//! Synthesis still requires its own fully validated executable input.
use super::{Control, Disassembly, Instruction, LABEL, machine::Code, parse_impl};
use std::{fs, io::Read, path::Path};

const END: &str = "__bio_postlink_code_end";

pub(crate) struct LinkedImage {
    pub bytes: Vec<u8>,
    pub code_end: usize,
    pub changed_words: Vec<u64>,
}

fn raw(i: &Instruction) -> u32 {
    u32::from_str_radix(&i.raw_bytes, 16).expect("validated executable word")
}

fn linked_word(i: &Instruction, bytes: &[u8]) -> u32 {
    let at = i.address as usize;
    let mut buf = [0; 4];
    let n = i.raw_bytes.len() / 2;
    buf[..n].copy_from_slice(&bytes[at..at + n]);
    u32::from_le_bytes(buf)
}

// Accept only an unchanged LUI/ADDI register pair with a formerly zero
// immediate address, now pointing into the declared data region. Changes to
// any opcode, register, branch target or unrelated immediate are errors.
fn data_address(pair: &[Instruction], bytes: &[u8], end: usize) -> bool {
    use super::machine::{
        Operand::{Imm, Reg},
        decode,
    };
    let [upper, lower] = pair else { return false };
    if upper.raw_bytes.len() != 8 || lower.raw_bytes.len() != 8 {
        return false;
    }
    let a = raw(upper);
    let b = raw(lower);
    let hi = linked_word(upper, bytes);
    let lo = linked_word(lower, bytes);
    let Some(Code("lui", u)) = decode(a, 4, upper.address as u32) else {
        return false;
    };
    let Some(Code("addi", l)) = decode(b, 4, lower.address as u32) else {
        return false;
    };
    let [Reg(r @ 1..=15), Imm(0)] = u.as_slice() else {
        return false;
    };
    if l != [Reg(*r), Reg(*r), Imm(0)] || hi & 0xfff != a || lo & 0xfffff != b {
        return false;
    }
    let addr = (hi & !0xfff).wrapping_add_signed((lo as i32) >> 20);
    (end..bytes.len()).contains(&(addr as usize))
}

pub(crate) fn read(path: &Path) -> Result<(Disassembly, Option<LinkedImage>), String> {
    let source = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let trimmed = source.trim_end();
    let Some((prefix, _)) = trimmed.rsplit_once('\n').filter(|(_, s)| s.trim() == "...") else {
        return super::parse(&source).map(|d| (d, None));
    };
    let label_line = prefix.trim_end().lines().next_back().unwrap_or("");
    if LABEL.captures(label_line).is_none_or(|m| &m[2] != END) {
        return Err("Omitted bytes without a bio-sim post-link code boundary".into());
    }
    let mut d = parse_impl(prefix, true)?;
    let end = *d
        .labels
        .get(END)
        .ok_or("ambiguous post-link code boundary")? as usize;
    if !matches!(
        d.instructions.last().map(Instruction::control),
        Some(Control::Jump | Control::IndirectOrReturn)
    ) {
        return Err("execution can fall through into the omitted data".into());
    }
    let bin = path.with_extension("bin");
    let file = fs::File::open(&bin).map_err(|e| {
        format!(
            "{}: the matching linked .bin is required to resolve omitted data and relocations: {e}",
            bin.display()
        )
    })?;
    let mut bytes = Vec::new();
    file.take(4097)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", bin.display()))?;
    if bytes.len() > 4096 || bytes.len() <= end {
        return Err("linked image length conflicts with the code/data boundary or BIO instruction RAM capacity".into());
    }
    if bytes[end..].iter().any(|&v| v != 0) {
        return Err("linked data conflicts with the omitted zero run".into());
    }
    let mut changed_words = Vec::new();
    for (i, ins) in d.instructions.iter().enumerate() {
        if raw(ins) == linked_word(ins, &bytes) {
            continue;
        }
        if ![i.checked_sub(1), Some(i)].into_iter().flatten().any(|j| {
            d.instructions
                .get(j..j + 2)
                .is_some_and(|pair| data_address(pair, &bytes, end))
        }) {
            return Err(format!(
                "linked image disagrees with listing at {:#x}; unsupported relocation or mismatched .bin",
                ins.address
            ));
        }
        changed_words.push(ins.address);
    }
    for &pc in &changed_words {
        let i = d
            .instructions
            .binary_search_by_key(&pc, |i| i.address)
            .unwrap();
        let ins = &mut d.instructions[i];
        let word = linked_word(ins, &bytes);
        let code = super::machine::decode(word, 4, pc as u32).unwrap();
        let args = code
            .1
            .iter()
            .map(super::spelling::render)
            .collect::<Vec<_>>()
            .join(",");
        ins.raw_bytes = format!("{word:08x}");
        ins.opcode = code.0.into();
        ins.text = format!("{pc:x}: {word:08x} {} {args}", code.0);
        ins.validate_encoding(&args)?;
    }
    Ok((
        d,
        Some(LinkedImage {
            bytes,
            code_end: end,
            changed_words,
        }),
    ))
}
