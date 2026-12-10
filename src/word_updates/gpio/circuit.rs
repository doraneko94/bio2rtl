//! Emit storage only for live varying bits. Re-read the actual mapped Verilog,
//! cut every DFF at Q and compare its D, clock, reset and the output pins.
use super::{
    DATA, OE, SAMPLE, WORDS, port,
    protocol::{Design, instance, literal},
};
use crate::word_updates::mapping::{self, Result};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};
type Lane = (usize, u32);

fn lanes(d: &Design<'_>) -> BTreeMap<String, Lane> {
    let mut lanes = BTreeMap::new();
    for &i in &d.live {
        for b in 0..32 {
            if (d.bounds[i].ones ^ d.bounds[i].possible) & (1 << b) != 0
                && !(i == DATA && b == u32::from(d.ack))
            {
                lanes.insert(format!("store_{i}_{b}"), (i, b));
            }
        }
    }
    lanes
}
fn source(d: &Design<'_>, cells: &BTreeMap<String, Lane>) -> String {
    let mut v = String::from(
        "module gpio_transaction(input reset,input [31:0] gpio_sample,output [31:0] data,oe);\nwire phase=0;\n",
    );
    for i in 1..WORDS {
        writeln!(v, "wire [31:0] {};", port(i)).unwrap();
        for b in 0..32 {
            let name = format!("store_{i}_{b}");
            let w = port(i);
            let seed = (d.initial[i] >> b) & 1;
            if cells.contains_key(&name) {
                let inv = if seed == 0 { "" } else { "~" };
                let q = if seed == 0 { "Q" } else { "QB" };
                writeln!(v,"(* keep *) DFFR {name}(.CK(gpio_sample[{}]),.D({inv}take_next_{w}[{b}]),.RST(reset),.{q}({w}[{b}]));",d.req).unwrap();
            } else {
                writeln!(v, "assign {w}[{b}]=1'b{seed};").unwrap();
            }
        }
    }
    // The source of the data and all storage D pins is the decoded ready region.
    v.push_str(&instance(d.ready, "take", |i| d.step_input(i, true, true)));
    writeln!(v,"assign oe=reset ? 32'd0 : {};\nassign data=(pad_data & {}) | ((gpio_sample[{}] && !reset) ? {} : 32'd0);\nendmodule",literal(d.initial[OE]),literal(!(1u32<<d.ack)),d.req,literal(1u32<<d.ack)).unwrap();
    v
}
fn expose(map: &mut Value, d: &Design<'_>, lanes: &BTreeMap<String, Lane>) -> Result<()> {
    let top = &mut map["modules"]["gpio_transaction"];
    let req = top["ports"]["gpio_sample"]["bits"][usize::from(d.req)].clone();
    let rst = top["ports"]["reset"]["bits"].clone();
    let mut extra = BTreeMap::<String, Value>::new();
    let mut flops = 0;
    let cells = top["cells"].as_object_mut().ok_or("missing mapped cells")?;
    for (name, &(i, b)) in lanes {
        let ff = cells
            .remove(name)
            .ok_or_else(|| format!("missing mapped storage {name}"))?;
        let wires = &ff["connections"];
        if ff["type"] != "DFFR" || wires["CK"] != json!([req]) || wires["RST"] != rst {
            return Err(format!("wrong request edge or reset at {name}").into());
        }
        let q = if (d.initial[i] >> b) & 1 == 0 {
            "Q"
        } else {
            "QB"
        };
        let other = if q == "Q" { "QB" } else { "Q" };
        let qbits = wires[q].as_array().ok_or("absent Q rail")?;
        if qbits.len() != 1
            || !qbits[0].is_number()
            || wires[other].as_array().is_some_and(|v| !v.is_empty())
        {
            return Err(format!("unreviewed storage rails {name}").into());
        }
        extra.insert(
            format!("observe_{name}"),
            json!({"direction":"output","bits":wires["D"]}),
        );
        extra.insert(
            format!("prior_{name}"),
            json!({"direction":"input","bits":qbits}),
        );
        flops += 1;
    }
    if flops == 0 || cells.values().any(|c| c["type"] == "DFFR") {
        return Err("storage inventory does not match the cut".into());
    }
    top["ports"]
        .as_object_mut()
        .ok_or("missing ports")?
        .extend(extra);
    Ok(())
}
fn relation(d: &Design<'_>, lanes: &BTreeMap<String, Lane>) -> String {
    let inputs = (1..=SAMPLE as usize)
        .map(|i| format!("input [31:0] {}", port(i)))
        .collect::<Vec<_>>()
        .join(",");
    let mut v = format!(
        "module relation({inputs},input reset,output ok);\nwire phase=0;wire [31:0] data,oe;\n"
    );
    v.push_str(&instance(d.ready, "gold", |i| d.step_input(i, true, false)));
    let mut connections = vec![
        ".reset(reset)".to_owned(),
        ".gpio_sample(gpio_sample)".into(),
        ".data(data)".into(),
        ".oe(oe)".into(),
    ];
    let mut checks = Vec::new();
    for (name, &(i, b)) in lanes {
        let w = port(i);
        writeln!(v, "wire d_{name};").unwrap();
        connections.push(format!(".prior_{name}({w}[{b}]),.observe_{name}(d_{name})"));
        checks.push(format!(
            "d_{name} == (gold_next_{w}[{b}] ^ 1'b{})",
            (d.initial[i] >> b) & 1
        ));
    }
    writeln!(v, "gpio_transaction mapped({});", connections.join(",")).unwrap();
    let mask = literal(!(1u32 << d.ack));
    let ack = literal(1u32 << d.ack);
    let oe = literal(d.initial[OE]);
    let old = d.bounds[DATA].restricted("pad_data");
    checks.push(format!("oe==(reset ? 32'd0 : {oe})"));
    checks.push(format!(
        "((data ^ (({old} & {mask}) | (gpio_sample[{}] ? {ack} : 32'd0))) & oe)==0",
        d.req
    ));
    writeln!(v, "assign ok=({});\nendmodule", checks.join(") && (")).unwrap();
    v
}
pub(super) fn compile(d: &Design<'_>, dir: &Path, exe: &Path) -> Result<Value> {
    let lanes = lanes(d);
    fs::write(dir.join("implementation.v"), source(d, &lanes))?;
    fs::write(dir.join("map.v"), include_str!("../map.v"))?;
    fs::write(
        dir.join("cells.v"),
        include_str!("../../../tools/bio_reference/tr1um_functional.sv"),
    )?;
    let t = mapping::yosys(
        exe,
        dir,
        "map",
        "read_verilog -lib cells.v\nread_verilog ../transfers.v implementation.v\nsynth -top gpio_transaction -flatten -noabc\ntechmap -map map.v\nclean\ncheck -assert\nwrite_verilog -noattr mapped.v\ndesign -reset\nread_verilog -lib cells.v\nread_verilog mapped.v\nhierarchy -check -top gpio_transaction\ncheck -assert\nwrite_json mapped.json\n",
    )?;
    let mut map: Value = serde_json::from_slice(&fs::read(dir.join("mapped.json"))?)?;
    let cells = map["modules"]["gpio_transaction"]["cells"]
        .as_object()
        .ok_or("missing final cells")?;
    let n = cells.len();
    let (by_type, area) = mapping::inventory(cells)?;
    expose(&mut map, d, &lanes)?;
    fs::write(dir.join("cut.json"), serde_json::to_vec(&map)?)?;
    fs::write(dir.join("relation.v"), relation(d, &lanes))?;
    let sat = mapping::yosys(
        exe,
        dir,
        "mapped_induction",
        "read_json cut.json\nread_verilog cells.v ../transfers.v relation.v\nhierarchy -top relation\nproc\nflatten\nopt\ncheck -assert\nsat -verify -prove ok 1 -show-inputs -dump_json mapped-failure.json\n",
    )?;
    Ok(
        json!({"status":"PASS","scope":"Reimported physical Verilog; every storage cell, D input, request clock, reset and driven pad under arbitrary prior live words and GPIO inputs. Reset followed by arbitrarily many four-phase transactions in the decoded event model. Digital settled observation, no CPU or internal clock.","reset_interface":"External active-high reset on the dedicated core. OE is zero in reset. At release boot direction/value apply. Exact official startup and host sequencing are separate obligations.","stored_bits":lanes.len(),"cells":n,"by_type":by_type,"area_um2":area,"mapping_seconds":t,"induction_sat_seconds":sat,"verilog_sha256":crate::file_hash::sha256(&dir.join("mapped.v"))?}),
    )
}
