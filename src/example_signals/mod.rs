//! Regression on the generated standard-cell outputs and the existing I²C fixture.
mod netlist;
use crate::{
    event_relation::write_json,
    event_sim::{
        Program,
        i2c::{Harness, SCL, SDA},
        scenarios,
    },
    semantic_json::{array, name},
    xschem::read_json,
};
use clap::Parser;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;

#[derive(Parser)]
#[command(about = "Check bundled example signal sequences from generated outputs")]
struct Args {
    #[arg(long, default_value = "build/bio_sim_demo")]
    build_root: PathBuf,
    #[arg(long)]
    i2c_ir: Option<PathBuf>,
    #[arg(long)]
    i2c_proof_build: Option<PathBuf>,
    #[arg(long, default_value = "build/example_signal_traces")]
    trace_dir: PathBuf,
    #[arg(long)]
    skip_i2c: bool,
    #[arg(long)]
    json_out: Option<PathBuf>,
}
const SIMPLE: [(&str, [u8; 8]); 4] = [
    ("set_after_3_rises", [0, 0, 1, 1, 1, 1, 1, 1]),
    ("clock_divider_by4", [1, 0, 0, 1, 1, 0, 0, 1]),
    ("clock_divider_by4_75pct", [0, 1, 1, 1, 0, 1, 1, 1]),
    ("serial_pattern_1101", [1, 1, 0, 1, 1, 1, 1, 1]),
];
fn check_pad(build: &Path) -> Result<()> {
    let io: Value = read_json(&build.join("io_report.json"))?;
    let out = array(&io["io"])?
        .iter()
        .find(|p| p["name"] == "OUT")
        .ok_or("no OUT pad")?;
    if out["support"] != "gpio_o"
        || !matches!(
            out["electrical_kind"].as_str(),
            Some("push_pull_output" | "bidirectional_gpio_no_readback")
        )
    {
        return Err(format!("unexpected OUT support: {out}"));
    }
    let full: Value = read_json(&build.join("generic_fullchip_export_audit.json"))?;
    let pad = array(&full["support_instances"])?
        .iter()
        .find(|r| r["pad"] == "OUT")
        .ok_or("missing OUT instance")?;
    if pad["recipe"] != "tr1um_gpio_o_v1" {
        return Err(format!("unexpected OUT recipe: {pad}"));
    }
    Ok(())
}
fn check_i2c_proof(root: &Path) -> Result<()> {
    let io: Value = read_json(&root.join("io_report.json"))?;
    let pads = array(&io["io"])?
        .iter()
        .map(|p| Ok((name(&p["name"])?, name(&p["support"])?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    if pads
        != BTreeMap::from([
            ("SCL", "direct"),
            ("SDA", "sda_io"),
            ("GPIO0", "gpio_io"),
            ("GPIO1", "gpio_io"),
        ])
    {
        return Err(format!("unexpected I2C support: {pads:?}"));
    }
    for file in [
        "GLOBAL_SEMANTIC_MAP_PROOF.json",
        "SELECTED_PHYSICAL_MAP_PROOF.json",
    ] {
        let proof: Value = read_json(&root.join(file))?;
        if proof["status"] != "PASS" {
            return Err(format!("{file}: {}", proof["status"]));
        }
    }
    Ok(())
}
fn full_sequence(program: &Program<'_>, folder: &Path) -> Result<Value> {
    let mut h = Harness::new(program, None)?;
    let write_acks: Vec<_> = h.write(0, 0)?.into_iter().chain(h.write(1, 1)?).collect();
    let output = h.gpio_levels();
    if !write_acks.iter().all(|b| *b) || output != [1, 1, 1, 0] {
        return Err(format!(
            "I2C output write mismatch: {write_acks:?} {output:?}"
        ));
    }
    let (direction, setup) = h.prepare_read()?;
    if !direction.into_iter().chain(setup).all(|b| b) {
        return Err(format!(
            "I2C read setup ACK failure: {direction:?} {setup:?}"
        ));
    }
    let first = h.receive()?;
    h.set(SCL, false);
    h.set(SDA, false);
    h.hold("master_ack_low")?;
    h.set(SCL, true);
    h.hold("master_ack_high")?;
    h.set(SCL, false);
    h.hold("master_ack_fall")?;
    h.set(SDA, true);
    let second = h.receive()?;
    h.nack()?;
    h.stop()?;
    if (first, second) != (1, 255) {
        return Err(format!(
            "I2C read mismatch: first={first:#04x}, second={second:#04x}"
        ));
    }
    h.start()?;
    h.send(0x86)?;
    let mismatch = h.ack()?;
    h.stop()?;
    if mismatch {
        return Err("I2C mismatch address 0x86 was ACKed".into());
    }
    h.save(&folder.join("full_freeze_sequence.csv"))?;
    Ok(
        json!({"status":"PASS","write_acks":write_acks,"output_state_oe0_oe1_out0_out1":output,
     "direction_acks":direction,"read_setup_acks":setup,"first_read":format!("0x{first:02X}"),
     "second_read":format!("0x{second:02X}"),"address_0x86":"NACK"}),
    )
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let args = Args::parse_from(argv);
    let mut text = String::new();
    let mut report = json!({"version":"bio2rtl-example-signal-regression-v1","simple":{},"i2c":{}});
    for (project, expected) in SIMPLE {
        let dir = args.build_root.join(project);
        let path = dir.join(format!("{project}.structural.v"));
        let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let observed =
            netlist::simulate(&source, expected.len()).map_err(|e| format!("{project}: {e}"))?;
        if observed != expected {
            return Err(format!(
                "{project}: observed={observed:?}, expected={expected:?}"
            ));
        }
        check_pad(&dir)?;
        report["simple"][project] = json!({"status":"PASS","expected":expected,"observed":observed,
           "sample_point":"after each TICK rising edge","pad_support":"gpio_o"});
        writeln!(text, "{project}: PASS: {observed:?}").unwrap();
    }
    if args.skip_i2c {
        report["i2c"] = json!({"directed":{"status":"SKIPPED"},"mapped_core_proof":"SKIPPED"});
    } else {
        let dir = args.build_root.join("i2c_gpio_2bit");
        let ir: Value = read_json(
            &args
                .i2c_ir
                .unwrap_or_else(|| dir.join("semantic/directed_reference_ir.json")),
        )?;
        let program = Program::read(&ir, false)?;
        let (mut directed, _) = scenarios::run(&program, None, &args.trace_dir, true)?;
        directed["full_freeze_sequence"] = full_sequence(&program, &args.trace_dir)?;
        directed["status"] = "PASS".into();
        check_i2c_proof(args.i2c_proof_build.as_deref().unwrap_or(&dir))?;
        report["i2c"] = json!({"mapped_core_proof":"PASS","directed":directed});
        text.push_str("i2c_gpio_2bit directed behavior: PASS\ni2c_gpio_2bit mapped-core proof/support: PASS\n");
    }
    report["status"] = "PASS".into();
    if let Some(p) = args.json_out {
        write_json(&p, &report)?;
    }
    text.push_str("EXAMPLE SIGNAL REGRESSION: PASS\n");
    Ok(text)
}
