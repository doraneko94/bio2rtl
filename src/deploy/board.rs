use super::*;
use clap::ValueEnum;
use std::{collections::BTreeSet, fmt::Write, process::Command};

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(super) enum Board {
    #[value(name = "arty-a7-35")]
    ArtyA7_35,
    #[value(name = "arty-a7-100")]
    ArtyA7_100,
    #[value(name = "ulx3s-85")]
    Ulx3s85,
}
impl Board {
    pub(super) fn profile(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static [&'static str],
        &'static str,
        &'static str,
    ) {
        match self {
            // JD3 is MRCC P. JD1, JD4 and JD7 are regular data pins; JD2 is reset.
            Self::ArtyA7_35 => (
                "arty-a7-35",
                "xc7a35ticsg324-1L",
                &["F4", "D4", "F3", "E2"],
                "D3",
                "E3",
            ),
            Self::ArtyA7_100 => (
                "arty-a7-100",
                "xc7a100tcsg324-1",
                &["F4", "D4", "F3", "E2"],
                "D3",
                "E3",
            ),
            Self::Ulx3s85 => (
                "ulx3s-85",
                "LFE5U-85F-6BG381C",
                &["B11", "A10", "A9", "B9"],
                "A11",
                "G2",
            ),
        }
    }
}
fn pinmap_valid(map: &[(String, &str)]) -> Result<()> {
    let mut pins = BTreeSet::new();
    let mut names = BTreeSet::new();
    for (net, site) in map {
        if !pins.insert(site) || !names.insert(net) || !crate::project::valid_pin(net) {
            return Err("duplicate or invalid board pin assignment".into());
        }
    }
    Ok(())
}
// YoWASP reports first-use compilation on stderr. The stage log retains it,
// while the version field identifies the installed tool on cold and warm runs.
fn stage_version(log: &str) -> String {
    log.lines()
        .filter(|line| {
            !(line.starts_with("Preparing to run yowasp-")
                && line.ends_with(". This might take a while..."))
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

pub(super) fn project(
    b: Board,
    root: &Path,
    io: &[Value],
    sampled: bool,
    sample_period: Option<u32>,
    run: bool,
) -> Result<Value> {
    let (id, part, sites, rst, osc) = b.profile();
    let ecp = matches!(b, Board::Ulx3s85);
    // Unshared expansion header pairs on ULX3S v3.1.8; reserve A11 for reset.
    let sites: &[&str] = if ecp && sample_period.is_some() {
        &[
            "B11", "C11", "A10", "A9", "B10", "B9", "C10", "A7", "A8", "C8", "B8", "C6", "C7",
            "A6", "B6", "A4", "A5", "A2", "B1", "C4", "B4", "H18", "H17", "F17", "G18", "C18",
            "D17",
        ]
    } else {
        sites
    };
    let dir = root.join(id);
    fs::create_dir_all(&dir)?;
    let mut pins = io.to_vec();
    pins.sort_by_key(|p| p["clock_source"] != true);
    if pins.len() > sites.len()
        || (sample_period.is_none() && pins.first().is_none_or(|p| p["clock_source"] != true))
    {
        return Err("no compatible clock pin or insufficient header pins".into());
    }
    let mut ports = vec!["input wire reset".to_owned()];
    let mut layout = vec![("reset".to_owned(), rst)];
    let mut body = String::new();
    let mut wires = vec!["1'b0".to_owned(); 32];
    if sampled {
        ports.push("input wire clk".into());
        layout.push(("clk".into(), osc));
    }
    for (p, site) in pins.iter().zip(sites) {
        let n = format!("pin{}", p["bio_gpio"].as_u64().ok_or("invalid GPIO")?);
        let bit = p["bio_gpio"].as_u64().unwrap() as usize;
        let kind = text(&p["electrical_kind"])?;
        let direction = match kind {
            "direct_input" => "input",
            "push_pull_output" => "output",
            "open_drain" | "bidirectional_gpio" => "inout",
            _ => return Err(format!("unsupported pad {kind}").into()),
        };
        ports.push(format!("{direction} wire {n}"));
        layout.push((n.clone(), *site));
        if direction != "output" {
            wires[bit] = n.clone();
        }
        if direction != "input" {
            let value = if kind == "open_drain" {
                "1'b0".to_owned()
            } else {
                format!("d[{bit}]")
            };
            writeln!(body, "assign {n} = oe[{bit}] ? {value} : 1'bz;")?;
        }
    }
    if !sampled {
        let bit = pins[0]["bio_gpio"].as_u64().ok_or("missing clock GPIO")? as usize;
        let input = &wires[bit];
        if ecp {
            writeln!(
                body,
                "wire event_clk; DCCA clock_buffer(.CLKI({input}),.CE(1'b1),.CLKO(event_clk));"
            )?;
        } else {
            writeln!(
                body,
                "wire event_clk; BUFG clock_buffer(.I({input}),.O(event_clk));"
            )?;
        }
        wires[bit] = "event_clk".into();
    }
    pinmap_valid(&layout)?;
    wires.reverse();
    let mut top = format!(
        "module top({});\nwire [31:0] d, oe;\n{body}wire [31:0] raw = {{{}}};\n",
        ports.join(", "),
        wires.join(", ")
    );
    if sampled {
        top.push_str("(* ASYNC_REG=\"TRUE\" *) reg [31:0] meta, samples;\n(* ASYNC_REG=\"TRUE\" *) reg [1:0] reset_pipe;\nalways @(posedge clk or posedge reset) if(reset) reset_pipe <= 2'b11; else reset_pipe <= {reset_pipe[0],1'b0};\nalways @(posedge clk) begin meta <= raw; samples <= meta; end\n");
        if let Some(period) = sample_period {
            let width = u32::BITS - (period - 1).leading_zeros();
            writeln!(
                top,
                "reg [{}:0] phase; wire tick = phase == {}'d{};",
                width - 1,
                width,
                period - 1
            )?;
            top.push_str("always @(posedge clk) if (reset_pipe[1] || tick) phase <= 0; else phase <= phase + 1'b1;\nbio_sampled core(clk,reset_pipe[1],tick,samples,d,oe);\n");
        } else {
            top.push_str("bio2rtl_generated core(.clk(clk),.reset(reset_pipe[1]),.gpio_in(samples),.gpio_out(d),.gpio_oe(oe));\n");
        }
    } else {
        top.push_str(
            "bio2rtl_generated core(.reset(reset),.gpio_in(raw),.gpio_out(d),.gpio_oe(oe));\n",
        );
    }
    top.push_str("endmodule\n");
    fs::write(dir.join("top.sv"), top)?;
    let freq = if !sampled {
        1
    } else if ecp {
        25
    } else {
        100
    };
    let clock = if sampled {
        "clk".to_owned()
    } else {
        format!("pin{}", pins[0]["bio_gpio"])
    };
    let mut constraints = String::new();
    for (n, site) in &layout {
        if ecp {
            writeln!(
                constraints,
                "LOCATE COMP \"{n}\" SITE \"{site}\";\nIOBUF PORT \"{n}\" IO_TYPE=LVCMOS33 PULLMODE=NONE;"
            )?;
        } else {
            writeln!(
                constraints,
                "set_property -dict {{PACKAGE_PIN {site} IOSTANDARD LVCMOS33}} [get_ports {n}]"
            )?;
        }
    }
    if ecp {
        writeln!(constraints, "FREQUENCY PORT \"{clock}\" {freq} MHz;")?;
    } else {
        writeln!(
            constraints,
            "create_clock -period {:.3} [get_ports {clock}]",
            1000.0 / f64::from(freq)
        )?;
    }
    fs::write(
        dir.join(if ecp { "pins.lpf" } else { "pins.xdc" }),
        constraints,
    )?;
    let script = if ecp {
        include_str!("ecp5.sh").to_owned()
    } else {
        include_str!("vivado.tcl").replace("@PART@", part)
    };
    fs::write(dir.join(if ecp { "build.sh" } else { "build.tcl" }), script)?;
    let mut report = json!({"board":id,"target":part,"physical_part_verified":false,"package_pins":layout,"clock_constraint_mhz":freq,"simulation":"NOT_TESTED","formal":"NOT_TESTED","synthesis":"NOT_TESTED","place_route":"NOT_TESTED","timing":"NOT_TESTED","bitstream":"NOT_TESTED","hardware":"NOT_TESTED","directory":id});
    report["functional_rtl"] =
        json!({"input":"../core.sv","sha256":crate::file_hash::sha256(&root.join("core.sv"))?});
    report["pad_timing"] = json!({"origin":"unconfirmed","pad_to_pad_delay_ns":null,"minimum_high_ns":null,"minimum_low_ns":null,"maximum_communication_hz":null,"measured_frequency_hz":null});
    if sampled {
        report["input_observation"] = json!({"origin":"wrapper RTL, ideal digital clocks","clock_hz":freq*1_000_000,"synchronizer_stages":2,"cycles_to_core_observation":[2,3],"scope":"Excludes metastability, pad propagation, bus RC and protocol response logic"});
    }
    report["formal_scope"] = json!(
        "Portable functional core; simulation covers board wrapper. Post-route netlist equivalence is not tested."
    );
    report["constraint_source"] = json!(match b {
        Board::Ulx3s85 => "https://github.com/ulx3s/ulx3s/blob/master/ulx3s.kicad_pcb",
        Board::ArtyA7_100 =>
            "https://github.com/Digilent/digilent-xdc/blob/master/Arty-A7-100-Master.xdc",
        Board::ArtyA7_35 =>
            "https://github.com/Digilent/digilent-xdc/blob/master/Arty-A7-35-Master.xdc",
    });
    report["clock_role"] = json!(if sampled {
        "Board oscillator with two-stage GPIO synchronizers. Input order and dwell are external conditions."
    } else {
        "External event on dedicated clock-capable pin and global clock buffer."
    });
    if run {
        let (tool, args) = if ecp {
            ("bash", vec!["build.sh"])
        } else {
            ("vivado", vec!["-mode", "batch", "-source", "build.tcl"])
        };
        let log = fs::File::create(dir.join("build.log"))?;
        let status = Command::new(tool)
            .args(&args)
            .current_dir(&dir)
            .stderr(log.try_clone()?)
            .stdout(log)
            .status();
        report["command"] = json!(
            std::iter::once(tool)
                .chain(args.iter().copied())
                .collect::<Vec<_>>()
        );
        if dir.join("stages.tsv").is_file() {
            let stages = fs::read_to_string(dir.join("stages.tsv"))?;
            let mut entries = Vec::new();
            for line in stages.lines() {
                let mut fields = line.split('\t');
                let (Some(command), Some(stage), Some(code)) =
                    (fields.next(), fields.next(), fields.next())
                else {
                    return Err("incomplete tool stage record".into());
                };
                let exit: i32 = code.parse()?;
                let mut entry = json!({"stage":stage,"command":command.trim(),"exit_code":exit});
                if stage.ends_with("-version") {
                    entry["tool_version"] = json!(stage_version(&fs::read_to_string(
                        dir.join(format!("{stage}.log"))
                    )?));
                } else if exit != 0 {
                    report[stage] = json!("ERROR");
                }
                entries.push(entry);
            }
            report["stages"] = json!(entries);
        }
        for step in ["synthesis", "place_route", "timing", "bitstream"] {
            if dir.join(format!("{step}.ok")).is_file() {
                report[step] = json!("PASS");
            }
        }
        match status {
            Ok(s) => {
                report["exit_code"] = json!(s.code());
                if !s.success() || report["bitstream"] != "PASS" {
                    report["error"] = json!("build failed; inspect build.log");
                }
            }
            Err(e) => {
                report["error"] = json!(e.to_string());
                report["exit_code"] = Value::Null;
            }
        }
        if dir.join("route.json").is_file() {
            let routed = read(&dir.join("route.json"))?;
            let mut paths = Vec::new();
            for p in list(&routed["critical_paths"])? {
                let segments = list(&p["path"])?;
                let delay: f64 = segments
                    .iter()
                    .map(|s| s["delay"].as_f64().ok_or("invalid route delay"))
                    .collect::<std::result::Result<Vec<_>, _>>()?
                    .into_iter()
                    .sum();
                paths.push(json!({"from_domain":p["from"],"to_domain":p["to"],"first":segments.first().map(|s| &s["from"]),"last":segments.last().map(|s| &s["to"]),"total_ns":delay}));
            }
            report["routed_timing"] = json!({"origin":"nextpnr post-route timing model","clock_domains_mhz":routed["fmax"],"critical_paths":paths,"scope":"Internal timing arcs; external board delays and pin pulse widths uncharacterized"});
            report["route_report"] = routed;
        }
        if dir.join("top.bit").is_file() && report["bitstream"] == "PASS" {
            report["bitstream_sha256"] = json!(crate::file_hash::sha256(&dir.join("top.bit"))?);
        }
    }
    if run && ecp && report["synthesis"] == "PASS" {
        let design = read(&dir.join("synth.json"))?;
        let cells = design["modules"]["top"]["cells"]
            .as_object()
            .ok_or("missing synthesis cell list")?;
        let mut counts = std::collections::BTreeMap::<&str, usize>::new();
        for cell in cells.values() {
            *counts.entry(text(&cell["type"])?).or_default() += 1;
        }
        report["synthesis_cells_by_type"] = json!(counts);
    }
    if run && !ecp && report["synthesis"] != "PASS" {
        // An independent family synthesis can still be measured without Vivado.
        // Its verdict does not qualify placement or timing on the selected part.
        let yosys = std::env::var_os("YOSYS").unwrap_or_else(|| "yosys".into());
        let path = dir.join("xc7-synthesis.log");
        let log = fs::File::create(&path)?;
        let script = "read_verilog -sv ../core.sv top.sv; synth_xilinx -family xc7 -top top; tee -o xc7-stat.json stat -json";
        let status = Command::new(&yosys)
            .args(["-p", script])
            .current_dir(&dir)
            .stdout(log.try_clone()?)
            .stderr(log)
            .status();
        if let Ok(s) = status {
            report["family_synthesis"] = json!({"status":if s.success(){"PASS"}else{"ERROR"},"family":"xc7","tool":yosys.to_string_lossy(),"command":["-p",script],"exit_code":s.code(),"log":"xc7-synthesis.log"});
            if s.success() {
                report["family_synthesis"]["resources"] = read(&dir.join("xc7-stat.json"))?;
            }
        }
    }
    Ok(report)
}

pub(super) fn simulate(board: Board, dir: &Path, bench: &Path, tool: &Path) -> Result<Value> {
    fs::copy(bench, dir.join("testbench.sv"))?;
    fs::write(dir.join("sim_clocks.v"), include_str!("sim_clocks.v"))?;
    let args = [
        "--binary",
        match board {
            Board::Ulx3s85 => "+define+BOARD_CLOCK_HALF_NS=20",
            _ => "+define+BOARD_CLOCK_HALF_NS=5",
        },
        "-j",
        "4",
        "--timing",
        "-Wno-fatal",
        "--top-module",
        "testbench",
        "../core.sv",
        "top.sv",
        "sim_clocks.v",
        "testbench.sv",
        "--Mdir",
        "sim-build",
    ];
    let log = fs::File::create(dir.join("simulation.log"))?;
    let compile = Command::new(tool)
        .args(args)
        .current_dir(dir)
        .stdout(log.try_clone()?)
        .stderr(log.try_clone()?)
        .status();
    let mut result = json!({"status":"ERROR","command":args.to_vec(),"bench_sha256":crate::file_hash::sha256(bench)?,"scope":"Finite digital simulation of generated RTL and board wrapper","log":"simulation.log"});
    result["tool"] = json!(tool);
    result["version"] = version(tool, "--version");
    let status = match compile {
        Ok(s) => s,
        Err(e) => {
            result["error"] = json!(e.to_string());
            return Ok(result);
        }
    };
    result["compile_exit"] = json!(status.code());
    if status.success() {
        let run = Command::new("./sim-build/Vtestbench")
            .current_dir(dir)
            .stdout(log.try_clone()?)
            .stderr(log)
            .status()?;
        result["run_exit"] = json!(run.code());
        result["status"] = json!(if run.success() { "PASS" } else { "FAIL" });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_package_pin_is_rejected() {
        assert!(pinmap_valid(&[("in1".into(), "A1"), ("out1".into(), "A1")]).is_err());
    }
}

#[cfg(test)]
mod version_tests {
    use super::stage_version;

    #[test]
    fn cold_and_warm_tool_versions_match_without_losing_version_details() {
        let version = "Project Trellis ecppack Version 1.4\nDevice database revision 42";
        let cold =
            format!("Preparing to run yowasp-ecppack. This might take a while...\n{version}\n");
        assert_eq!(stage_version(&cold), stage_version(version));
        assert_eq!(stage_version(&cold), version);
    }
}
