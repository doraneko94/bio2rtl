//! Replay one physical pin stimulus against official BIO RTL and an exported circuit.
//! A mismatch refutes equivalence. Agreement of one finite trace never proves it.
use serde::Deserialize;
use serde_json::{Value, json};
use std::error::Error;
use std::fmt::Write;
use std::fs;
use std::io::{BufWriter, Write as IoWrite};
use std::path::Path;
use std::process::{Command, ExitCode};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

use bio2rtl::file_hash::sha256 as digest;

mod pads;
use pads::{bench, ident, image_from_listing};

fn run(mut cmd: Command, log: &Path) -> Result<String> {
    let out = cmd.output()?;
    let stdout = String::from_utf8(out.stdout)?;
    fs::write(
        log,
        format!("{}{}", stdout, String::from_utf8_lossy(&out.stderr)),
    )?;
    if !out.status.success() {
        return Err(format!("command exited {} (see {})", out.status, log.display()).into());
    }
    Ok(stdout)
}

type Pins = (u32, u32);
fn samples(log: &str, count: usize) -> Result<Vec<Pins>> {
    let mut result = Vec::new();
    result.try_reserve(count)?;
    let mut previous = None;
    let mut complete = false;
    for line in log.lines() {
        if let Some(sample) = line.strip_prefix("PAD ") {
            let parts: Vec<_> = sample.split_whitespace().collect();
            let [time, oe, out] = parts.as_slice() else {
                return Err("bad pin sample".into());
            };
            let t: usize = time.parse()?;
            if complete || t <= result.len() || t > count {
                return Err("invalid sample index".into());
            }
            if let Some(pair) = previous {
                result.resize(t - 1, pair);
            } else if t != 1 {
                return Err("missing initial pin sample".into());
            }
            let pair = (u32::from_str_radix(oe, 16)?, u32::from_str_radix(out, 16)?);
            result.push(pair);
            previous = Some(pair);
        } else if let Some(n) = line.strip_prefix("SAMPLES ") {
            if n.parse::<usize>()? != count || complete {
                return Err("incorrect trace duration".into());
            }
            result.resize(count, previous.ok_or("empty trace")?);
            complete = true;
        }
    }
    if !complete {
        return Err("incomplete trace".into());
    }
    Ok(result)
}

fn evidence(cycle: usize, word: u32, mask: u32, a: (u32, u32), b: (u32, u32)) -> Value {
    json!({"fclk_cycle_after_start_apb":cycle,"external_levels":word,"different_gpio_mask":mask,
           "bio":{"gpio_oe":a.0,"gpio_out":a.1},"mapped":{"gpio_oe":b.0,"gpio_out":b.1}})
}

#[derive(Deserialize)]
struct Stimulus {
    initial: u32,
    // (microseconds, external pad levels)
    holds: Vec<(usize, u32)>,
}

fn expand_stimulus(path: &Path, out: &Path) -> Result<Vec<u32>> {
    let v: Stimulus = serde_json::from_slice(&fs::read(path)?)?;
    let mut words = vec![v.initial];
    let mut file = BufWriter::new(fs::File::create(out)?);
    writeln!(file, "{:08x}", v.initial)?;
    for (n, value) in v.holds {
        if n == 0 {
            return Err("zero-duration stimulus".into());
        }
        words.try_reserve(n)?;
        for _ in 0..n {
            writeln!(file, "{value:08x}")?;
            words.push(value);
        }
    }
    file.flush()?;
    Ok(words)
}

fn check() -> Result<Value> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [oracle, dis, build, vectors, work, rest @ ..] = args.as_slice() else {
        return Err("usage: check-bio-pins BIO-PIN-TRACE FILE.dis BUILD-DIR STIMULUS.json SCRATCH-DIR [--fclk-mhz MHz] [FIRMWARE.bin]".into());
    };
    let (mhz, rest) = if let [flag, frequency, remaining @ ..] = rest
        && flag == "--fclk-mhz"
    {
        (
            frequency.to_str().ok_or("invalid clock")?.parse::<u32>()?,
            remaining,
        )
    } else {
        (1, rest)
    };
    if mhz == 0 || 500000 % mhz != 0 {
        return Err("clock requires an integral picosecond half-period".into());
    }
    let historical = rest.first().is_some_and(|s| s == "--historical-listing");
    let rest = if historical { &rest[1..] } else { rest };
    if rest.len() > 1 {
        return Err("too many arguments".into());
    }
    let oracle = Path::new(oracle).canonicalize()?;
    let dis = Path::new(dis);
    let stimulus = Path::new(vectors).canonicalize()?;
    let build = Path::new(build);
    fs::create_dir_all(work)?;
    let work = Path::new(work).canonicalize()?;
    let manifest: Value =
        serde_json::from_slice(&fs::read(build.join("xschem/BIO2RTL_CLI_MANIFEST.json"))?)?;
    let dis_hash = digest(dis)?;
    if manifest["input_dis_sha256"] != dis_hash
        || manifest["verified"] != true
        || manifest["status"] != "PASS"
    {
        return Err("input or build verification differs from manifest".into());
    }
    let project = ident(manifest["project"].as_str().ok_or("missing project")?)?;
    let netlist = build
        .join(format!("{project}.structural.v"))
        .canonicalize()?;
    let interface = build.join("physical_support_inferred.json");
    let (testbench, pins) = bench(
        project,
        serde_json::from_slice(&fs::read(&interface)?)?,
        include_str!("pad_trace.sv.in"),
    )?;
    let image = if historical {
        bio2rtl::disassembly::firmware_image(bio2rtl::disassembly::parse_listing(
            &fs::read_to_string(dis)?,
        )?)?
    } else {
        image_from_listing(dis)?
    };
    if let [file] = rest
        && fs::read(file)? != image.bytes
    {
        return Err("listing machine words and supplied firmware differ".into());
    }
    let firmware = work.join("firmware.bin");
    fs::write(&firmware, image.bytes)?;
    let vectors = work.join("stimulus.hex");
    let words = expand_stimulus(&stimulus, &vectors)?;
    let tb = work.join("pad_trace.sv");
    fs::write(&tb, testbench)?;
    let cells = work.join("tr1um.sv");
    fs::write(&cells, include_str!("tr1um_functional.sv"))?;
    let mut compile =
        Command::new(std::env::var_os("VERILATOR").unwrap_or_else(|| "verilator".into()));
    compile
        .args([
            "--binary",
            "--timing",
            "-j",
            "4",
            "-Wno-PINMISSING",
            "-Wno-UNOPTFLAT",
            "--top-module",
            "pad_trace",
            "--Mdir",
        ])
        .arg(work.join("obj"))
        .arg(&cells)
        .arg(&netlist)
        .arg(&tb);
    run(compile, &work.join("verilate.log"))?;
    let mut reference = Command::new(&oracle);
    reference.arg(&firmware).arg(&vectors).arg(mhz.to_string());
    let count = (words.len() - 1)
        .checked_mul(mhz as usize)
        .ok_or("stimulus duration overflow")?;
    let a = samples(&run(reference, &work.join("bio.log"))?, count)?;
    let mut mapped = Command::new(work.join("obj/Vpad_trace"));
    mapped
        .arg(format!("+STIMULUS={}", vectors.display()))
        .arg(format!("+MHZ={mhz}"));
    let b = samples(&run(mapped, &work.join("mapped.log"))?, count)?;
    if a.is_empty() || a.len() != b.len() {
        return Err("incomplete pin trace".into());
    }
    let mut first = None;
    let mut first_driven_value = None;
    let mut mismatch_cycles = 0;
    let mut final_sample = Value::Null;
    let mut trace = String::from("fclk_cycle,external,bio_oe,bio_out,mapped_oe,mapped_out\n");
    let mut previous_row = None;
    let a_count = a.len();
    for (i, (&a, &b)) in a.iter().zip(&b).enumerate() {
        let cycle = i + 1;
        let levels = words[1 + i / mhz as usize];
        let value_diff = (a.1 ^ b.1) & a.0 & b.0 & pins;
        let diff = ((a.0 ^ b.0) & pins) | value_diff;
        if cycle == a_count {
            final_sample = evidence(cycle, levels, diff, a, b);
        }
        if diff != 0 {
            mismatch_cycles += 1;
            first.get_or_insert_with(|| evidence(cycle, levels, diff, a, b));
        }
        if value_diff != 0 {
            first_driven_value.get_or_insert_with(|| evidence(cycle, levels, value_diff, a, b));
        }
        let row = (levels, a, b);
        if previous_row != Some(row) || cycle == a_count {
            writeln!(
                trace,
                "{cycle},{levels:08x},{:08x},{:08x},{:08x},{:08x}",
                a.0, a.1, b.0, b.1
            )?;
            previous_row = Some(row);
        }
    }
    let trace_file = work.join("pins.csv");
    fs::write(&trace_file, trace)?;
    Ok(
        json!({"status":if first.is_some() {"FAIL"} else {"UNKNOWN"},"project":project,
        "comparison":"digital GPIO output enable and driven value sampled after every fclk",
        "bio_fclk_hz":u64::from(mhz)*1_000_000,"sample_period_ps":1_000_000 / mhz,"observed_mask":pins,"samples_compared":a.len(),"mismatch_samples":mismatch_cycles,
        "final_sample":final_sample,"zero_filled_image_ranges":image.zero_filled_ranges,
        "first_difference":first,"first_value_difference_while_both_driving":first_driven_value,
        "historical_listing":historical,"input_dis_sha256":dis_hash,"firmware_sha256":digest(&firmware)?,"structural_v_sha256":digest(&netlist)?,
        "pad_bindings_sha256":digest(&interface)?,"stimulus_sha256":digest(&stimulus)?,"trace_csv_sha256":digest(&trace_file)?,
        "reference_executable_sha256":digest(&oracle)?}),
    )
}

fn main() -> ExitCode {
    let result = check().unwrap_or_else(|e| json!({"status":"ERROR","reason":e.to_string()}));
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    // None of these bounded runs on its own can certify equivalence.
    match result["status"].as_str() {
        Some("FAIL") => ExitCode::from(1),
        Some("UNKNOWN") => ExitCode::from(3),
        _ => ExitCode::from(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_initial_pin_direction_and_exact_transition_cycles() {
        let pins = samples("PAD 1 0 8\nPAD 4 8 8\nSAMPLES 5\n", 5).unwrap();
        assert_eq!(pins, [(0, 8), (0, 8), (0, 8), (8, 8), (8, 8)]);
    }

    #[test]
    fn rejects_truncated_out_of_order_and_overlong_traces() {
        for log in [
            "PAD 1 0 0\n",
            "PAD 2 0 0\nSAMPLES 2",
            "PAD 1 0 0\nPAD 1 8 8\nSAMPLES 2",
            "PAD 1 0 0\nSAMPLES 3",
            "PAD 1 0 0\nSAMPLES 2\nPAD 3 8 8",
        ] {
            assert!(samples(log, 2).is_err());
        }
    }
}
