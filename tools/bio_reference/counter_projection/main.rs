//! Independent one-step noninterference lemma for the pinned BIO core.
//! All retained flip-flop outputs and ordinary input pins are arbitrary and
//! shared. The two 30-bit core clock count inputs are independently chosen.
use clap::Parser;
use serde_json::{Value, json};
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Parser)]
struct Args {
    /// Root of the official bio-sim checkout.
    upstream: PathBuf,
    /// Destination for elaborated RTL, queries, solver logs and witnesses.
    output: PathBuf,
    #[arg(long, default_value = "yosys")]
    yosys: PathBuf,
}

fn source(dir: &Path, file: &str, expected: &str) -> Result<String> {
    let p = dir.join("rtl").join(file);
    if bio2rtl::file_hash::sha256(&p)? != expected {
        return Err(format!("wrong pinned RTL: {}", p.display()).into());
    }
    Ok(fs::read_to_string(p)?)
}

fn yosys(exe: &Path, dir: &Path, script: &str, log: &str) -> Result<()> {
    let f = fs::File::create(dir.join(log))?;
    if !Command::new(exe)
        .current_dir(dir)
        .args(["-Q", "-s", script])
        .stdout(f.try_clone()?)
        .stderr(f)
        .status()?
        .success()
    {
        return Err(format!("proof failed: {}", dir.join(log).display()).into());
    }
    Ok(())
}

fn miter(core: &Value) -> Result<(String, usize, usize)> {
    let m = &core["modules"]["picorv32"];
    let cells = m["cells"].as_object().ok_or("missing elaborated core")?;
    // Fail closed if any latch, memory, instance or other state survived the cut.
    for c in cells.values() {
        match c["type"].as_str().ok_or("missing cell type")? {
            "$and" | "$eq" | "$ge" | "$logic_and" | "$logic_not" | "$logic_or" | "$lt" | "$mul"
            | "$mux" | "$ne" | "$not" | "$or" | "$pmux" | "$reduce_and" | "$reduce_bool"
            | "$reduce_or" | "$shl" | "$sshr" | "$sub" | "$xor" | "$add" => (),
            kind => return Err(format!("unreviewed primitive after state cut: {kind}").into()),
        }
    }
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut count_width = 0;
    for (name, p) in m["ports"].as_object().ok_or("missing core ports")? {
        let w = p["bits"].as_array().ok_or("missing port bits")?.len();
        match (name.as_str(), p["direction"].as_str()) {
            ("clk_count", Some("input")) => count_width = w,
            (_, Some("input")) => inputs.push((name, w)),
            (_, Some("output")) => outputs.push((name, w)),
            _ => return Err(format!("unhandled port {name}").into()),
        }
    }
    if count_width != 30
        || !inputs.iter().any(|(n, _)| n.ends_with(".q"))
        || !outputs.iter().any(|(n, _)| n.ends_with(".d"))
    {
        return Err("missing clock counter or register boundary".into());
    }
    let mut v = String::from("module miter(");
    for (i, (_, w)) in inputs.iter().enumerate() {
        write!(v, "input [{}:0] in{i},", w - 1)?;
    }
    v.push_str("input [29:0] A,B, input check_operand_capture,gpio_cycle, output safe,selected,different,unequal);\n");
    for copy in ["A", "B"] {
        let mut ports: Vec<_> = inputs
            .iter()
            .enumerate()
            .map(|(i, (n, _))| format!(".\\{n} (in{i})"))
            .collect();
        ports.push(format!(".clk_count({copy})"));
        for (i, (n, w)) in outputs.iter().enumerate() {
            writeln!(v, "wire [{}:0] {copy}{i};", w - 1)?;
            ports.push(format!(".\\{n} ({copy}{i})"));
        }
        writeln!(v, "picorv32 inst{copy}({});", ports.join(",\n"))?;
    }
    let obs = |n: &str| {
        outputs
            .iter()
            .position(|(name, _)| name.as_str() == n)
            .map(|i| format!("A{i}"))
            .ok_or_else(|| format!("guard wire missing: {n}"))
    };
    writeln!(
        v,
        "wire ld_rs1={}==8'h20, ld_rs2={}==8'h10;",
        obs("cpu_state")?,
        obs("cpu_state")?
    )?;
    writeln!(
        v,
        "wire rs1_is_count={}==31, rs2_is_count={}==31;",
        obs("decoded_rs1")?,
        obs("decoded_rs2")?
    )?;
    writeln!(
        v,
        "wire trap={}, upper_or_jump={};",
        obs("instr_trap")?,
        obs("is_lui_auipc_jal")?
    )?;
    writeln!(
        v,
        "wire immediate={} || {};",
        obs("is_jalr_addi_slti_sltiu_xori_ori_andi")?,
        obs("is_slli_srli_srai")?
    )?;
    writeln!(v, "assign safe=\n{};", include_str!("../counter_guard.inc"))?;
    let diffs = (0..outputs.len())
        .map(|i| format!("(A{i} != B{i})"))
        .collect::<Vec<_>>();
    writeln!(v, "assign different={};", diffs.join(" | "))?;
    v.push_str("assign unequal=A!=B;\nassign selected=rs1_is_count||rs2_is_count;\nendmodule\n");
    Ok((v, inputs.len(), outputs.len()))
}

fn main() -> Result<()> {
    let a = Args::parse();
    let exe = if a.yosys.components().count() > 1 {
        a.yosys.canonicalize()?
    } else {
        a.yosys
    };
    let cpu = source(
        &a.upstream,
        "picorv32.v",
        "e6429e05c7e4e0914d6c577d38c67cdc04b393f5bc6fddb535ab651234f80b6a",
    )?;
    let wrapper = source(
        &a.upstream,
        "bio_bdma.sv",
        "40c0e91f5d55050c6f029da52b155959560bb1b4268b9bd7f7a63bb85b8d2ecd",
    )?;
    fs::create_dir_all(&a.output)?;
    let dir = a.output.canonicalize()?;
    // Invalidate earlier verdict even if a later elaboration or SAT check fails.
    fs::write(dir.join("result.json"), "{\"status\":\"INCOMPLETE\"}\n")?;
    let start = wrapper
        .find("module picorv32_regs_bio #(")
        .ok_or("missing register file")?;
    let regs = wrapper[start..]
        .split_once("endmodule")
        .ok_or("incomplete register file")?
        .0;
    fs::write(dir.join("regs.sv"), format!("{regs}endmodule\n"))?;
    // These synthesis directives do not occur in simulated logic. Elide their
    // don't-care/priority promises even when checking arbitrary control states.
    let cpu = cpu
        .replace("(* full_case *)", "")
        .replace("(* parallel_case *)", "")
        .replace("(* parallel_case, full_case *)", "");
    fs::write(dir.join("core.v"), cpu)?;
    let help = Command::new(&exe)
        .args(["-Q", "-p", "help dffunmap"])
        .output()?;
    let script = include_str!("core.ys");
    let script = if String::from_utf8_lossy(&help.stdout).contains("No such command") {
        script.to_owned()
    } else {
        script.replace("\nexpose w:cpu_state", "\ndffunmap\nexpose w:cpu_state")
    };
    fs::write(dir.join("core.ys"), script)?;
    let start = Instant::now();
    yosys(&exe, &dir, "core.ys", "elaboration.log")?;
    let elaboration = start.elapsed().as_secs_f64();
    let (v, inputs, outputs) = miter(&serde_json::from_slice(&fs::read(dir.join("core.json"))?)?)?;
    fs::write(dir.join("miter.v"), v)?;
    fs::write(dir.join("prove.ys"), include_str!("prove.ys"))?;
    let start = Instant::now();
    yosys(&exe, &dir, "prove.ys", "sat.log")?;
    let counter_seconds = start.elapsed().as_secs_f64();
    fs::write(dir.join("parked.ys"), include_str!("parked.ys"))?;
    let parked_start = Instant::now();
    yosys(&exe, &dir, "parked.ys", "parked.log")?;
    let report = json!({"status":"PASS","parked_control":{"status":"PASS","scope":"After a clocked CPU reset, fetch with destination x2 cannot present GPIO, FIFO or event strobes for any register data while the core remains frozen. Enable sequencing and initial control in a core that never receives a reset edge are separate obligations.","active_write_witness":"parked-active-write.json","seconds":parked_start.elapsed().as_secs_f64()},"property":"For arbitrary common current storage and external inputs admitted by the bridge guard, arbitrary x31 counts agree on every exposed combinational output and every retained flop input, clock and reset of the elaborated core.",
        "official_revision":"7e9c9615e1c900c7ddae1c4645a87078b217abc3","scope":"Pinned two-state picorv32 and BIO register file. Stopped-core checkpoint keys, host state, whole-chip reset and raw pad canonicalization need separate proofs.",
        "shared_input_ports":inputs,"compared_output_ports":outputs,"count_bits":30,"elaboration_seconds":elaboration,"sat_seconds":counter_seconds,
        "solver":String::from_utf8(Command::new(&exe).arg("-V").output()?.stdout)?.trim(),
        "guard_witness":"admitted.json","unguarded_difference":"unguarded.json","elaboration_sha256":bio2rtl::file_hash::sha256(&dir.join("core.json"))?,
        "miter_sha256":bio2rtl::file_hash::sha256(&dir.join("miter.v"))?});
    for name in [
        "admitted.json",
        "unguarded.json",
        "parked-active-write.json",
    ] {
        let witness: Value = serde_json::from_slice(&fs::read(dir.join(name))?)?;
        if witness["signal"].as_array().is_none_or(Vec::is_empty) {
            return Err("empty SAT witness".into());
        }
    }
    fs::write(
        dir.join("result.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    println!("{report}");
    Ok(())
}
