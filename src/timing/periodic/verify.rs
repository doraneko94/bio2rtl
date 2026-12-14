//! The generated structural Verilog must match both halves of every reference
//! clock, and return to the same register state at the reference loop boundary.
use super::{Result, orbit::Orbit};
use crate::{physical::Circuit, project::Project};
use std::{fs, path::Path, process::Command};
pub(super) fn run(dir: &Path, cfg: &Project, circuit: &Circuit, golden: &Orbit) -> Result<()> {
    let model = dir.join("clocked_verification");
    fs::create_dir_all(&model)?;
    fs::write(
        model.join("tr1um.sv"),
        include_str!("../../../tools/bio_reference/tr1um_functional.sv"),
    )?;
    let q: Vec<_> = circuit
        .cells
        .iter()
        .filter(|c| c.kind == "DFFR")
        .map(|c| format!("dut.{}", c.ports["Q"]))
        .collect();
    let pins = format!(
        ".reset(reset), .{}(clk), .{}(data), .{}_oe(oe)",
        cfg.clock_source, cfg.io[0].name, cfg.io[0].name
    );
    let bench = format!(
        r#"`timescale 1ns/1ps
module timed_check;
reg clk=0, reset=0;
wire data,oe;
{module} dut({pins});
wire [{last}:0] state = {{{qs}}};
reg [{last}:0] loop_state;
reg [1:0] reference [0:{n}];
task check(input integer i);
    if (oe !== reference[i][1] || (oe && data !== reference[i][0])) $fatal(1,"FAIL cycle %0d: got %b%b expected %b",i,oe,data,reference[i]);
endtask
initial begin
    $readmemh("reference.hex",reference);
    #1; reset=1; #1; reset=0; #1;
    check(0);
    if ({repeat_index}==0) loop_state=state;
    for(integer i=1;i<={n};i++) begin
        clk=1; #1; check(i); clk=0; #1; check(i);
        if (i=={repeat_index}) loop_state=state;
    end
    if (state !== loop_state) $fatal(1,"FAIL: mapped state recurrence");
    $display("CLOCKED_PAD_INDUCTION_PASS"); $finish;
end
endmodule
"#,
        module = cfg.name,
        last = q.len() - 1,
        qs = q.join(","),
        n = golden.values.len(),
        repeat_index = golden.repeat
    );
    // The reference loop may begin before the optimized counter reaches the
    // same phase on its first traversal. The counter is minimized from this
    // orbit, so identical periodic phases must coincide at these checkpoints.
    fs::write(model.join("timed_check.sv"), bench)?;
    fs::write(
        model.join("reference.hex"),
        (0..=golden.values.len())
            .map(|i| format!("{:x}\n", golden.at(i)))
            .collect::<String>(),
    )?;
    replay(&model, &dir.join(format!("{}.structural.v", cfg.name)))
}

pub(crate) fn replay(model: &Path, design: &Path) -> Result<()> {
    let output = Command::new(std::env::var_os("VERILATOR").unwrap_or_else(|| "verilator".into()))
        .current_dir(model)
        .args([
            "--binary",
            "--timing",
            "--top-module",
            "timed_check",
            "-j",
            "4",
            "-Wno-PINMISSING",
            "tr1um.sv",
        ])
        .arg(design)
        .arg("timed_check.sv")
        .output()?;
    fs::write(
        model.join("compile.log"),
        [output.stdout, output.stderr].concat(),
    )?;
    if !output.status.success() {
        return Err(format!("clocked verifier compilation failed in {}", model.display()).into());
    }
    let output = Command::new(model.join("obj_dir/Vtimed_check"))
        .current_dir(model)
        .output()?;
    let log = String::from_utf8([output.stdout, output.stderr].concat())?;
    fs::write(model.join("proof.log"), &log)?;
    if !output.status.success() || !log.lines().any(|s| s == "CLOCKED_PAD_INDUCTION_PASS") {
        return Err(format!("FAIL: {log}").into());
    }
    // Publish evidence and sources, not machine-specific build products.
    fs::remove_dir_all(model.join("obj_dir"))?;
    Ok(())
}
