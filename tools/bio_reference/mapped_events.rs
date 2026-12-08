//! Prove the same event contract on the exported structural Verilog. At a
//! boundary every effective delayed assignment has settled and all nets (including DFF and delay-cell
//! pins) form the state key. Absolute time is absent from these cell functions.
use super::{Args, Contract, Result, pads};
use bio2rtl::{file_hash::sha256, physical::Circuit};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

type PadObservations = Vec<(u64, u32, u32)>;

pub(super) fn check(args: &Args, contract: &Contract) -> Result<Value> {
    let work = &args.scratch;
    fs::create_dir_all(work)?;
    let work = work.canonicalize()?;
    let build = &args.build;
    let manifest: Value =
        serde_json::from_slice(&fs::read(build.join("xschem/BIO2RTL_CLI_MANIFEST.json"))?)?;
    if manifest["input_dis_sha256"] != sha256(&args.dis)?
        || manifest["verified"] != true
        || manifest["status"] != "PASS"
    {
        return Err("listing or build verification differs from the manifest".into());
    }
    let image = pads::image_from_listing(&args.dis)?;
    if image.bytes != fs::read(&args.firmware)? {
        return Err("firmware differs from machine words of compiled input".into());
    }
    let project = pads::ident(
        manifest["project"]
            .as_str()
            .ok_or("missing verified project")?,
    )?;
    let rtl = build
        .join(format!("{project}.structural.v"))
        .canonicalize()?;
    let ir: Circuit =
        serde_json::from_slice(&fs::read(build.join("physical_dhir_v18_stage7.json"))?)?;
    if ir.verilog()? != fs::read_to_string(&rtl)? {
        return Err("structural netlist and cell inventory differ".into());
    }
    let interface = build.join("physical_support_inferred.json");
    let bindings: Value = serde_json::from_slice(&fs::read(&interface)?)?;
    if !bindings["resolved_support"]["pads"]
        .as_array()
        .ok_or("missing resolved pads")?
        .iter()
        .all(|p| matches!(p["kind"].as_str(), Some("direct_input" | "gpio_output")))
    {
        return Err(
            "UNSUPPORTED: mapped event proof requires independent input and push-pull output ports"
                .into(),
        );
    }
    let (template, mask) = pads::bench(
        project,
        serde_json::from_slice(&fs::read(&interface)?)?,
        include_str!("event_netlist.sv.in"),
    )?;
    if mask != contract.observed_gpio_mask {
        return Err("contract must observe every declared pad".into());
    }
    let mut nets = BTreeSet::new();
    for cell in &ir.cells {
        if cell.kind == "DEL4"
            && !ir
                .ports
                .iter()
                .any(|p| p.direction == "input" && cell.ports.get("A") == Some(&p.name))
        {
            return Err("UNSUPPORTED: delayed feedback or a delayed internal signal".into());
        }
        for net in cell
            .ports
            .values()
            .filter(|s| !matches!(s.as_str(), "1'b0" | "1'b1"))
        {
            nets.insert(format!("dut.{}", pads::ident(net)?));
        }
    }
    for p in &ir.ports {
        nets.insert(format!("dut.{}", pads::ident(&p.name)?));
    }
    if nets.is_empty() {
        return Err("empty circuit".into());
    }
    let template = template
        .replace("@LAST@", &(nets.len() - 1).to_string())
        .replace(
            "@STATE@",
            &format!("{{{}}}", nets.into_iter().collect::<Vec<_>>().join(",")),
        );
    let tb = work.join("event_netlist.sv");
    let driver = work.join("event_netlist.cpp");
    let cells = work.join("tr1um_functional.sv");
    fs::write(&tb, template)?;
    fs::write(&driver, include_str!("event_netlist.cpp"))?;
    fs::write(&cells, include_str!("tr1um_functional.sv"))?;
    let cmd = Command::new(std::env::var_os("VERILATOR").unwrap_or_else(|| "verilator".into()))
        .args([
            "--cc",
            "--exe",
            "--build",
            "--timing",
            "-j",
            "4",
            "-Wno-PINMISSING",
            "-Wno-UNOPTFLAT",
            "--top-module",
            "event_netlist",
            "--Mdir",
        ])
        .arg(work.join("obj"))
        .arg(&cells)
        .arg(&rtl)
        .arg(tb)
        .arg(driver)
        .output()?;
    let log = work.join("mapped-build.log");
    fs::write(&log, [cmd.stdout, cmd.stderr].concat())?;
    if !cmd.status.success() {
        return Err(format!("mapped model build failed; see {}", log.display()).into());
    }
    let mut sim = Command::new(work.join("obj/Vevent_netlist"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = sim.stdin.take().unwrap();
    let stream = BufReader::new(sim.stdout.take().unwrap());
    let mut lines = stream.lines();
    let mut settled = || -> Result<(PadObservations, String)> {
        let mut events = Vec::new();
        for line in &mut lines {
            let line = line?;
            if let Some(key) = line.strip_prefix("KEY ") {
                if events.is_empty() {
                    return Err("no observations for mapped state".into());
                }
                return Ok((events, key.to_owned()));
            }
            let words = line.split_whitespace().collect::<Vec<_>>();
            if let ["NET", t, oe, data] = words.as_slice() {
                events.push((t.parse()?, oe.parse()?, data.parse()?));
            } else {
                return Err(format!("unexpected mapped output: {line}").into());
            }
        }
        Err("mapped simulator stopped".into())
    };
    let check = (|| -> Result<Value> {
        let _asserted = settled()?;
        let (reset_samples, mut key) = settled()?;
        if reset_samples.iter().any(|&(_, oe, v)| {
            oe & mask != contract.driven_gpio_mask || v & oe & mask != contract.initial_value
        }) {
            return Ok(json!({"status":"FAIL","reason":"incorrect reset output"}));
        }
        let mut seen = HashSet::new();
        let mut phase = 0;
        let mut high = true;
        let mut old = contract.initial_value;
        let mut latest = 0;
        let mut last_scheduled = 0;
        while seen.insert((key, phase, high, old)) {
            writeln!(input, "{}", if high { 1 << contract.input_gpio } else { 0 })?;
            input.flush()?;
            let (values, next) = settled()?;
            key = next;
            let target = if high {
                contract.rising_values[phase]
            } else {
                old
            };
            let dwell = if high {
                contract.minimum_high_half_cycles
            } else {
                contract.minimum_low_half_cycles
            };
            let deadline = u64::try_from(dwell)?
                .checked_mul(500_000)
                .ok_or("dwell overflow")?;
            let mut reached = false;
            for (ps, oe, data) in values {
                last_scheduled = last_scheduled.max(ps);
                let value = data & oe & mask;
                if oe & mask != contract.driven_gpio_mask
                    || ps >= deadline
                    || value != target && (reached || value != old)
                {
                    return Ok(
                        json!({"status":"FAIL","reason":"extra change, direction or dwell violation","phase":phase,"high":high,"time_ps":ps,"value":value,"target":target,"oe":oe}),
                    );
                }
                if value == target && !reached {
                    if old != target {
                        latest = latest.max(ps)
                    }
                    reached = true;
                }
            }
            if !reached {
                return Ok(
                    json!({"status":"FAIL","reason":"missing output transition","phase":phase,"high":high,"target":target}),
                );
            }
            old = target;
            if high {
                phase = if phase + 1 == contract.rising_values.len() {
                    contract.repeat_from
                } else {
                    phase + 1
                }
            }
            high = !high;
        }
        Ok(
            json!({"status":"PASS","reachable_boundaries":seen.len(),"max_settled_output_response_ps_in_cell_model":latest,"max_observed_offset_ps_in_cell_model":last_scheduled}),
        )
    })();
    drop(input);
    let exit = sim.wait()?;
    if !exit.success() {
        return Err("mapped simulator failed".into());
    }
    let mut result = check?;
    result["structural_v_sha256"] = json!(sha256(&rtl)?);
    result["bindings_sha256"] = json!(sha256(&interface)?);
    result["cell_models_sha256"] = json!(sha256(&cells)?);
    result["listing_zero_filled_ranges"] = json!(image.zero_filled_ranges);
    result["scope"] = json!(
        "Functional TR-1um cell model, settled digital pads at every scheduled timestamp. DEL4 is 1 ns in this model. Physical timing uncharacterized."
    );
    Ok(result)
}
