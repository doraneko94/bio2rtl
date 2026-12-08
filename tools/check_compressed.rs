//! Check the supported compressed word space against GNU's two RV32 spellings.
use bio2rtl::disassembly::Instruction;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn sweep(tool: &str, dir: &Path, options: &str) -> Result<Vec<u8>> {
    let run = Command::new(tool)
        .current_dir(dir)
        .args([
            "-D",
            "-z",
            "-b",
            "binary",
            "-m",
            "riscv:rv32",
            "-M",
            options,
            "halfwords.bin",
        ])
        .output()?;
    if !run.status.success() {
        return Err(String::from_utf8_lossy(&run.stderr).into_owned().into());
    }
    fs::write(dir.join(format!("{options}.dis")), &run.stdout)?;
    let mut supported = Vec::new();
    for (line_no, line) in std::str::from_utf8(&run.stdout)?.lines().enumerate() {
        let mut fields = line.split_whitespace();
        let Some(pc) = fields
            .next()
            .and_then(|s| s.strip_suffix(':'))
            .and_then(|s| u32::from_str_radix(s, 16).ok())
        else {
            continue;
        };
        let raw = fields.next().ok_or("missing instruction bytes")?;
        let opcode = fields.next().ok_or("missing mnemonic")?;
        let operands = fields.collect::<Vec<_>>().join(" ");
        let i = supported.len();
        if pc as usize != 2 * i || usize::from_str_radix(raw, 16)? != 4 * (i / 3) + i % 3 {
            return Err(format!("incomplete compressed listing at {pc:#x}").into());
        }
        let mut ins = Instruction {
            address: pc.into(),
            raw_bytes: raw.to_owned(),
            opcode: opcode.to_owned(),
            operands: Vec::new(),
            text: line.trim().to_owned(),
            source_line: line_no + 1,
            label: None,
        };
        supported.push(u8::from(ins.validate_encoding(&operands)?));
    }
    if supported.len() != 3 * (1 << 14) {
        return Err("incomplete 16-bit inventory".into());
    }
    Ok(supported)
}
fn check_probes(dir: &Path, baseline: &serde_json::Value) -> Result<()> {
    let probes = &baseline["independent_timing_probes"];
    let cases = probes["cases"].as_object().ok_or("missing probes")?;
    for (id, expected) in cases {
        let dir = dir.join(id);
        let image = fs::read(dir.join("program.bin"))?;
        let log = fs::read_to_string(dir.join("official.log"))?;
        let mut hash = Sha256::new();
        let mut samples = 0;
        for row in log
            .split_inclusive('\n')
            .filter(|s| s.starts_with("WITNESS "))
        {
            hash.update(row.as_bytes());
            samples += 1;
        }
        if expected["executable_sha256"] != format!("{:x}", Sha256::digest(image))
            || expected["waveform_sha256"] != format!("{:x}", hash.finalize())
            || probes["digital_half_clocks_per_program"] != samples
        {
            return Err(format!("probe {id} firmware or official pad trace differs").into());
        }
    }
    println!("{} complete official timing traces matched", cases.len());
    Ok(())
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let baseline: serde_json::Value =
        serde_json::from_str(include_str!("../docs/baseline/compressed-inputs.json"))?;
    let first = args
        .next()
        .ok_or("usage: check-compressed OUTPUT [OBJDUMP] | --timing-probes DIR")?;
    if first == "--timing-probes" {
        let dir = args.next().ok_or("missing probe directory")?;
        if args.next().is_some() {
            return Err("too many arguments".into());
        }
        return check_probes(Path::new(&dir), &baseline);
    }
    let dir = PathBuf::from(first);
    let tool = args
        .next()
        .unwrap_or_else(|| "riscv64-linux-gnu-objdump".into());
    if args.next().is_some() {
        return Err("too many arguments".into());
    }
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("result.json"), "{\"status\":\"INCOMPLETE\"}\n")?;
    let bytes = (0..=u16::MAX)
        .filter(|w| w & 3 != 3)
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    fs::write(dir.join("halfwords.bin"), bytes)?;
    let numeric = sweep(&tool, &dir, "numeric")?;
    if numeric != sweep(&tool, &dir, "no-aliases,numeric")? {
        return Err("encoding coverage depends on spelling".into());
    }
    let mask = format!("{:x}", Sha256::digest(&numeric));
    if baseline["supported_mask_sha256"] != mask {
        return Err(format!("RV32C supported encoding inventory changed: {mask}").into());
    }
    let result = json!({"status":"PASS","halfwords":numeric.len(),"supported":numeric.iter().filter(|&&v|v!=0).count(),"supported_mask_sha256":mask,"spellings_per_word":2,"scope":"Supported RV32C integer words against GNU disassembly. Instruction execution and clock timing are separate obligations."});
    fs::write(
        dir.join("result.json"),
        serde_json::to_string_pretty(&result)? + "\n",
    )?;
    println!("{result}");
    Ok(())
}
