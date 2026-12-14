use super::{Pins, Result, machine::Row};
use crate::physical::Circuit;
use std::{fmt::Write, fs, path::Path, process::Command};

pub(super) fn verify(
    dir: &Path,
    p: &Pins,
    c: &Circuit,
    table: &[Row],
    runtime_reset: bool,
) -> Result<(usize, usize)> {
    let work = dir.join("cycle_verification");
    fs::create_dir_all(&work)?;
    let mut text = String::new();
    for r in table {
        writeln!(
            text,
            "{} {} {} {} {}",
            r.out, r.next[0], r.next[1], r.next[2], r.next[3]
        )?;
    }
    fs::write(work.join("half_clock.txt"), text)?;
    fs::write(
        work.join("cells.sv"),
        include_str!("../../../tools/bio_reference/tr1um_functional.sv"),
    )?;
    fs::write(
        work.join("cycle_netlist.cpp"),
        include_str!("../../../tools/bio_reference/cycle_netlist.cpp"),
    )?;
    let qs: Vec<_> = c
        .cells
        .iter()
        .filter(|c| c.kind == "DFFR")
        .map(|c| format!("dut.{}", c.ports["Q"]))
        .collect();
    let reset_connection = if runtime_reset {
        ".bio_reset(chip_reset), "
    } else {
        ""
    };
    let top = format!(
        "module cycle_check(input wire clk, gpio, chip_reset, por, output wire data, oe, output wire [{}:0] storage);\n{} dut(.{}(clk), .{}(gpio), {reset_connection}.reset(por), .{}(data), .{}_oe(oe));\nassign storage={{{}}};\nendmodule\n",
        qs.len() - 1,
        p.module,
        p.clock,
        p.input,
        p.output,
        p.output,
        qs.join(",")
    );
    fs::write(work.join("cycle_check.sv"), top)?;
    replay(
        &work,
        &dir.join(format!("{}.structural.v", p.module)),
        runtime_reset,
        table.len(),
    )
}

pub(crate) fn replay(
    work: &Path,
    design: &Path,
    runtime_reset: bool,
    expected_classes: usize,
) -> Result<(usize, usize)> {
    let mut cmd = Command::new(std::env::var_os("VERILATOR").unwrap_or_else(|| "verilator".into()));
    let result = cmd
        .current_dir(work)
        .args([
            "--cc",
            "--exe",
            "--build",
            "--savable",
            "-j",
            "4",
            "--top-module",
            "cycle_check",
            "--no-timing",
            "-Wno-PINMISSING",
            "-Wno-TIMESCALEMOD",
            "cells.sv",
        ])
        .arg(design)
        .args(["cycle_check.sv", "cycle_netlist.cpp"])
        .output()?;
    fs::write(
        work.join("build.log"),
        [result.stdout, result.stderr].concat(),
    )?;
    if !result.status.success() {
        return Err(format!(
            "structural cycle verifier build failed in {}",
            work.display()
        )
        .into());
    }
    let result = Command::new(work.join("obj_dir/Vcycle_check"))
        .arg(if runtime_reset { "4" } else { "2" })
        .current_dir(work)
        .output()?;
    let log = String::from_utf8([result.stdout, result.stderr].concat())?;
    fs::write(work.join("result.txt"), &log)?;
    if !result.status.success() {
        return Err(format!("cycle verification: {log}").into());
    }
    let fields: Vec<_> = log.split_whitespace().collect();
    if fields.len() != 4 || fields[0] != "PASS" || fields[3].parse::<usize>()? != expected_classes {
        return Err("incomplete structural proof".into());
    }
    let metrics = (fields[1].parse()?, fields[2].parse()?);
    fs::remove_dir_all(work.join("obj_dir"))?;
    Ok(metrics)
}
