//! Finite pin replay on the official, continuously executing BIO model.
use bio2rtl::{disassembly::image_from_listing, file_hash::sha256};
use clap::Parser;
use serde_json::json;
use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const ACK: u32 = 1 << 24;
const OUTPUTS: u32 = 0x1ff0000;
const HOLD: usize = 256;

struct Transaction {
    word: u32,
    result: u32,
    old: u32,
    high: Range<usize>,
    low: Range<usize>,
}

#[derive(Parser)]
struct Options {
    name: String,
    oracle: PathBuf,
    #[arg(default_value_t = 0)]
    request_bit: u32,
    /// Separate host load image with the entire executable as its unchanged prefix.
    #[arg(long)]
    imem: Option<PathBuf>,
}

fn main() -> Result<()> {
    let Options {
        name,
        oracle,
        request_bit,
        imem,
    } = Options::parse();
    if request_bit >= 32 || (1u32 << request_bit) & (OUTPUTS | 0x3fe) != 0 {
        return Err("request overlaps data or exceeds the GPIO bank".into());
    }
    let listing = Path::new("program.dis");
    let bin = Path::new("program.bin");
    if image_from_listing(listing)?.bytes != fs::read(bin)? {
        return Err("listing differs from linked program".into());
    }
    let loaded = imem.as_deref().unwrap_or(bin);
    if imem.is_some() {
        let bytes = fs::read(loaded)?;
        if bytes.len() > 4096
            || !bytes.len().is_multiple_of(4)
            || !bytes.starts_with(&fs::read(bin)?)
        {
            return Err(
                "host load image must contain the complete executable and fit in one bank".into(),
            );
        }
    }
    let mut tx = Vec::new();
    let mut levels = vec![0u32; HOLD];
    let mut state = 0u64;
    let mut last = 0;
    let mut apply = |en: u32, din: u32, clear: bool, sel: u32| -> Result<()> {
        if clear {
            state = 0;
        } else {
            match name.as_str() {
                "count32" => state = (state as u32).wrapping_add(en & 1).into(),
                "count64" => state = state.wrapping_add(u64::from(en & 1)),
                "count4x8" => {
                    let mut bytes = (state as u32).to_le_bytes();
                    for (k, b) in bytes.iter_mut().enumerate() {
                        *b = b.wrapping_add(((en >> k) & 1) as u8);
                    }
                    state = u32::from_le_bytes(bytes).into();
                }
                "shift32" if en & 1 != 0 => state = ((state as u32) << 1 | din).into(),
                "crc32" if en & 1 != 0 => {
                    let word = state as u32;
                    let poly = if (word >> 31) ^ din == 1 {
                        0x04c11db7
                    } else {
                        0
                    };
                    state = ((word << 1) ^ poly).into();
                }
                "shift32" | "crc32" => (),
                _ => return Err("unknown firmware contract".into()),
            }
        }
        let result = ((state >> (8 * sel)) as u32 & 255) << 16;
        let word = en << 1 | din << 5 | u32::from(clear) << 6 | sel << 7;
        levels.extend([word; 8]);
        let start = levels.len();
        levels.extend([word | (1 << request_bit); HOLD]);
        levels.extend([word; HOLD]);
        tx.push(Transaction {
            word,
            result,
            old: last,
            high: start..start + HOLD,
            low: start + HOLD..levels.len(),
        });
        last = result;
        Ok(())
    };
    for i in 0..300u32 {
        apply(
            if i < 260 { 15 } else { i & 15 },
            u32::from(i.wrapping_mul(0x9e3779b9).count_ones() % 2 == 1),
            i == 280,
            i % 8,
        )?;
    }
    for byte in 0..8 {
        apply(0, 0, false, byte)?;
    }
    let stimulus = std::iter::once("0\n".into())
        .chain(levels.iter().map(|v| format!("{v:x}\n")))
        .collect::<String>();
    fs::write("stimulus.hex", stimulus)?;
    let run = Command::new(&oracle)
        .arg(loaded)
        .args(["stimulus.hex", "1"])
        .output()?;
    if !run.status.success() {
        return Err(format!(
            "official simulation failed: {}",
            String::from_utf8_lossy(&run.stderr)
        )
        .into());
    }
    fs::write("official.log", &run.stdout)?;
    let mut pads = vec![None; levels.len()];
    let mut samples = None;
    for line in std::str::from_utf8(&run.stdout)?.lines() {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        match fields.as_slice() {
            ["PAD", i, oe, data] => {
                let i = i
                    .parse::<usize>()?
                    .checked_sub(1)
                    .ok_or("invalid cycle zero")?;
                let pad = pads.get_mut(i).ok_or("unexpected sample")?;
                if pad
                    .replace((u32::from_str_radix(oe, 16)?, u32::from_str_radix(data, 16)?))
                    .is_some()
                {
                    return Err("repeated sample".into());
                }
            }
            ["SAMPLES", n] => samples = Some(n.parse::<usize>()?),
            _ => (),
        }
    }
    if samples != Some(pads.len()) {
        return Err("incomplete official waveform".into());
    }
    let mut pad = pads[0].ok_or("missing first sample")?;
    let pads = pads
        .into_iter()
        .map(|change| {
            if let Some(c) = change {
                pad = c;
            }
            pad
        })
        .collect::<Vec<_>>();
    // Check every sampled pin, including waits, data consistency at ACK and
    // deassertion. Preboot is retained in the raw log.
    for (k, t) in tx.iter().enumerate() {
        let fail = |cycle| {
            format!(
                "FAIL {name} transaction {k} cycle {cycle} control {:#x} pad {:?}",
                t.word, pads[cycle]
            )
        };
        let mut ack = false;
        for (cycle, &(oe, value)) in pads
            .iter()
            .enumerate()
            .take(t.high.end)
            .skip(t.high.start - 8)
        {
            let value = value & oe;
            if oe != OUTPUTS
                || (value != t.old && value != (t.result | ACK))
                || (ack && value & ACK == 0)
                || (cycle < t.high.start && value != t.old)
            {
                return Err(fail(cycle).into());
            }
            ack = value & ACK != 0;
        }
        if !ack {
            return Err(fail(t.high.end - 1).into());
        }
        for cycle in t.low.clone() {
            let (oe, value) = pads[cycle];
            let value = value & oe;
            if oe != OUTPUTS || value & !ACK != t.result || (!ack && value & ACK != 0) {
                return Err(fail(cycle).into());
            }
            ack = value & ACK != 0;
        }
        if ack {
            return Err(fail(t.low.end - 1).into());
        }
    }
    let mut report = json!({"status":"PASS","scope":"finite official BIO waveform, 1 MHz; post-initialization handshakes","program":name,"transactions":tx.len(),"sampled_cycles":levels.len(),"firmware_sha256":sha256(bin)?,"pins_sha256":sha256(Path::new("official.log"))?});
    if imem.is_some() {
        report["load_image_sha256"] = json!(sha256(loaded)?);
    }
    println!("{report}");
    Ok(())
}
