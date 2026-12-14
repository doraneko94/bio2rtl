//! RP2350 §3.7.4.9. A result delay is paid by an adjacent consumer.
//! Objdump aliases and register lists occur in the linked Thumb-2 services.
fn register(s: &str) -> Option<u8> {
    match s {
        "sp" => Some(13),
        "lr" => Some(14),
        "pc" => Some(15),
        "ip" => Some(12),
        "fp" => Some(11),
        "sl" => Some(10),
        "sb" => Some(9),
        _ => s.strip_prefix('r')?.parse().ok(),
    }
}

fn registers(s: &str) -> impl Iterator<Item = u8> + '_ {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter_map(register)
}

fn complex(op: &str, args: &str) -> bool {
    if ![
        "and", "orr", "orn", "eor", "bic", "add", "sub", "rsb", "mvn", "cmp", "cmn", "tst", "adc",
        "sbc",
    ]
    .iter()
    .any(|prefix| op.starts_with(prefix))
    {
        return false;
    }
    let args = args.split(['@', ';']).next().unwrap_or(args);
    if let Some(shift) = args.split(',').next_back().map(str::trim)
        && ["lsl", "lsr", "asr", "ror", "rrx"]
            .iter()
            .any(|name| shift.starts_with(name))
    {
        return !matches!(shift, "lsl #0" | "lsl #1" | "lsl #2" | "lsl #3");
    }
    if matches!(op, "addw" | "subw") {
        return false;
    } // 12-bit plain immediate
    let Some(imm) = args.split('#').nth(1).map(str::trim) else {
        return false;
    };
    let Some(x) = imm
        .strip_prefix("0x")
        .and_then(|v| u32::from_str_radix(v, 16).ok())
        .or_else(|| imm.parse::<i64>().ok().map(|v| v as u32))
    else {
        return true;
    };
    let b = x & 255;
    x > 255 && x != b * 0x01010101 && x != b * 0x10001 && x != ((x >> 8) & 255) * 0x01000100
}

pub(super) fn flags_delay(op: &str, args: &str) -> bool {
    (op.ends_with('s') || matches!(op, "cmp" | "cmn" | "tst")) && complex(op, args)
}

pub(super) fn result_delay(op: &str, args: &str, next: &str, operands: &str) -> usize {
    let args = args.split(['@', ';']).next().unwrap_or(args);
    let operands = operands.split(['@', ';']).next().unwrap_or(operands);
    let dest = if op.starts_with("ldm") || op == "pop" {
        args.split_once('{').and_then(|(_, s)| registers(s).max())
    } else if op.starts_with("ldrd") {
        registers(args).nth(1)
    } else if op.starts_with("ldr")
        || op.starts_with("mul")
        || complex(op, args) && !flags_delay(op, args)
    {
        registers(args).next()
    } else {
        None
    };
    let Some(dest) = dest.filter(|v| *v != 15) else {
        return 0;
    };
    let sources = if next.starts_with("ldr") || next.starts_with("str") {
        operands.split_once('[').map_or("", |(_, address)| address)
    } else if next.starts_with("ldm") || next.starts_with("stm") {
        operands.split_once(',').map_or(operands, |(base, _)| base)
    } else if matches!(next, "push" | "pop") {
        "sp"
    } else if matches!(
        next,
        "cmp" | "cmn" | "tst" | "cbz" | "cbnz" | "bx" | "bfi" | "bfc" | "movt"
    ) || operands.split(',').count() == 2
        && !next.starts_with("mov")
        && !next.starts_with("mvn")
        && !matches!(
            next,
            "uxtb" | "uxth" | "sxtb" | "sxth" | "rev" | "clz" | "neg" | "negs"
        )
    {
        operands
    } else {
        operands.split_once(',').map_or("", |(_, s)| s)
    };
    usize::from(registers(sources).any(|r| r == dest))
}
