//! Publish the same proved gate network through the ordinary project build.
//! Re-import the final scalar HDL and check a bijection of every connected net.
use crate::{
    physical::{Assignment, Cell, Circuit, Port},
    project::{self, Project},
    timing::Mode,
    word_updates::mapping::{self, Result},
};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub(crate) fn profile(cfg: &Project) -> std::result::Result<(), String> {
    let spec = &cfg.timing;
    if cfg.mode != Mode::EventEquivalent
        || cfg.physical_support
        || spec.cycle_gpio.is_some()
        || spec.autonomous_pwm.is_some()
        || spec.sample_filter.is_some()
        || spec.quantum_divider_raw.is_some()
        || spec.gpio_sync_bypass_mask.unwrap_or(0) != 0
        || !spec.inputs.is_empty()
        || spec.output_max_delay_ps.is_some()
        || spec.tolerance_ps.unwrap_or(0) != 0
    {
        return Err("UNSUPPORTED: four-phase GPIO currently needs a core-only event project, two-stage GPIO synchronization and no additional time requirements".into());
    }
    if !cfg
        .io
        .iter()
        .any(|p| Some(&p.name) == spec.acknowledge.as_ref() && p.name != cfg.clock_source)
        || cfg.io.iter().any(|p| p.support != "auto")
    {
        return Err(
            "four-phase acknowledgement must name a distinct declared GPIO; use auto core ports"
                .into(),
        );
    }
    Ok(())
}
fn read(p: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
fn write(p: &Path, v: &Value) -> Result<()> {
    Ok(fs::write(p, serde_json::to_string_pretty(v)? + "\n")?)
}
struct Connections {
    names: BTreeMap<u64, String>,
    pins: BTreeMap<String, Value>,
    cells: Vec<(String, String)>,
}
impl Connections {
    fn net(&self, b: &Value) -> Result<String> {
        if let Some(id) = b.as_u64() {
            return self
                .names
                .get(&id)
                .cloned()
                .ok_or_else(|| format!("unconnected input net {id}").into());
        }
        match b.as_str() {
            Some("0") => Ok("1'b0".into()),
            Some("1") => Ok("1'b1".into()),
            _ => Err("undefined bit in published circuit".into()),
        }
    }
    fn verify(&self, orig: &Value, export: &Value) -> Result<()> {
        let mut uses = BTreeMap::new();
        for port in export["ports"]
            .as_object()
            .ok_or("missing exported ports")?
            .values()
            .map(|p| &p["bits"])
            .chain(
                export["cells"]
                    .as_object()
                    .ok_or("missing exported cells")?
                    .values()
                    .flat_map(|c| {
                        c["connections"]
                            .as_object()
                            .into_iter()
                            .flatten()
                            .map(|(_, b)| b)
                    }),
            )
        {
            for id in port
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
            {
                *uses.entry(id).or_insert(0usize) += 1;
            }
        }
        let mut fwd = BTreeMap::new();
        let mut rev = BTreeMap::new();
        let mut link = |a: &Value, b: &Value| -> Result<()> {
            match (a.as_u64(), b.as_u64()) {
                (Some(x), Some(y)) => {
                    if fwd.insert(x, y).is_some_and(|old| old != y)
                        || rev.insert(y, x).is_some_and(|old| old != x)
                    {
                        return Err("exported pin/net aliases differ".into());
                    }
                }
                _ if a == b && a.is_string() => (),
                _ => return Err("exported constant or net mismatch".into()),
            }
            Ok(())
        };
        if export["ports"].as_object().map(|p| p.len()) != Some(self.pins.len())
            || export["cells"].as_object().map(|p| p.len()) != Some(self.cells.len())
        {
            return Err("different exported port or cell inventory".into());
        }
        for (pin, old) in &self.pins {
            link(old, &export["ports"][pin]["bits"][0])?;
        }
        for (old, new) in &self.cells {
            let a = &orig["cells"][old];
            let b = &export["cells"][new];
            if a["type"] != b["type"] {
                return Err("changed cell type".into());
            }
            for c in [a, b] {
                for (pin, bits) in c["connections"].as_object().ok_or("missing pins")? {
                    if !bits.as_array().ok_or("invalid cell pin")?.is_empty() {
                        if a["type"] == "DFFR"
                            && matches!(pin.as_str(), "Q" | "QB")
                            && a["connections"][pin].as_array().is_none_or(Vec::is_empty)
                            && b["connections"][pin][0]
                                .as_u64()
                                .is_some_and(|id| uses.get(&id) == Some(&1))
                        {
                            continue;
                        }
                        link(&a["connections"][pin][0], &b["connections"][pin][0])?;
                    }
                }
            }
        }
        Ok(())
    }
}
pub(crate) fn compile(root: &Path, cfg: &Project) -> Result<()> {
    profile(cfg)?;
    let dir = root.join("build");
    let proofdir = dir.join("gpio_transfers");
    let reg = |s: &str| {
        cfg.io
            .iter()
            .find(|i| i.name == s)
            .map(|i| i.gpio)
            .ok_or("unknown GPIO")
    };
    let req = reg(&cfg.clock_source)?;
    let ack = reg(cfg.timing.acknowledge.as_ref().unwrap())?;
    let exe = std::env::var_os("BIO2RTL_PROOF_YOSYS")
        .map_or_else(|| PathBuf::from("yosys"), PathBuf::from);
    let exe = if exe.components().count() > 1 {
        exe.canonicalize()?
    } else {
        exe
    };
    let dis = project::workspace_dis(root)?;
    super::extract(&dis, &proofdir, Some((req, ack, &exe)), false)?;
    let proof = proofdir.join("handshake");
    let record = read(&proof.join("result.json"))?;
    let oe = record["initial"][super::OE]
        .as_u64()
        .ok_or("missing boot direction")? as u32;
    let ir = read(&proof.join("mapped.json"))?;
    let top = &ir["modules"]["gpio_transaction"];
    let (count, path) = publish(root, cfg, &proof, top, oe, &exe, "gpio_transaction")?;
    let m = &record["mapped_event_circuit"];
    let transfers = read(&proofdir.join("transfers.json"))?;
    write(
        &dir.join("stage7_declarative_mapper_report.json"),
        &json!({"status":"PASS","total_cells":count,"area_um2":m["area_um2"],"dffr":m["stored_bits"]}),
    )?;
    write(
        &dir.join("SELECTED_PHYSICAL_MAP_PROOF.json"),
        &json!({"status":"PASS","scope":m["scope"],"instruction_memory":transfers["instruction_memory"],"reset_interface":m["reset_interface"],"official_bio":"NOT_PROVED","physical_verilog_sha256":crate::file_hash::sha256(&path)?,"mapped_verilog_sha256":m["verilog_sha256"],"control":record["control_and_connection"],"scalar_export":"all cells, pins, constants and net identities matched on reimport"}),
    )?;
    Ok(())
}

pub(super) fn publish(
    root: &Path,
    cfg: &Project,
    proof: &Path,
    top: &Value,
    oe: u32,
    exe: &Path,
    component: &str,
) -> Result<(usize, PathBuf)> {
    let dir = root.join("build");
    let ports = &top["ports"];
    let cells = top["cells"].as_object().ok_or("missing mapped circuit")?;
    let mut c = Circuit {
        version: "bio2rtl-physical-dhir-v1".into(),
        module: cfg.name.clone(),
        timescale: None,
        ports: Vec::new(),
        cells: Vec::new(),
        assignments: Vec::new(),
    };
    let mut w = Connections {
        names: BTreeMap::new(),
        pins: BTreeMap::new(),
        cells: Vec::new(),
    };
    let mut used = BTreeSet::new();
    for cell in cells.values() {
        for wire in cell["connections"]
            .as_object()
            .ok_or("invalid cell")?
            .values()
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(Value::as_u64)
        {
            used.insert(wire);
        }
    }
    for p in ["data", "oe"] {
        used.extend(
            ports[p]["bits"]
                .as_array()
                .ok_or("missing data pins")?
                .iter()
                .filter_map(Value::as_u64),
        );
    }
    let mut io = Vec::new();
    let mut pin = |name: String, dir: &str, b: &Value| -> Result<()> {
        if w.pins.insert(name.clone(), b.clone()).is_some() {
            return Err(format!("duplicate published port {name}").into());
        }
        if dir == "input" {
            w.names
                .insert(b.as_u64().ok_or("constant input")?, name.clone());
        }
        c.ports.push(Port {
            name,
            direction: dir.into(),
        });
        Ok(())
    };
    let mut reset = "RESET".to_owned();
    while cfg.io.iter().any(|p| p.name == reset) || reset == cfg.clock_source {
        reset = if reset == "RESET" {
            "chip_reset".into()
        } else {
            format!("{reset}_")
        };
    }
    pin(reset, "input", &ports["reset"]["bits"][0])?;
    if let Some(reference) = ports.get("time_ref") {
        pin(cfg.clock_source.clone(), "input", &reference["bits"][0])?;
    }
    for i in 0..32 {
        let input = &ports["gpio_sample"]["bits"][i];
        let driven = oe & (1 << i) != 0;
        let consumed = used.contains(&input.as_u64().ok_or("invalid sampled GPIO")?);
        let Some(p) = cfg.io.iter().find(|p| usize::from(p.gpio) == i) else {
            if driven || consumed {
                return Err(format!("declare GPIO{i} used by the executable").into());
            }
            continue;
        };
        if driven {
            pin(format!("{}_O", p.name), "output", &ports["data"]["bits"][i])?;
            pin(format!("{}_OE", p.name), "output", &ports["oe"]["bits"][i])?;
            if consumed {
                pin(format!("{}_I", p.name), "input", input)?;
            }
        } else {
            pin(p.name.clone(), "input", input)?;
        }
        io.push(json!({"name":p.name,"bio_gpio":i,"electrical_kind":if driven{"data and active-high output enable"}else{"external input"}}));
    }
    let mut occupied: BTreeSet<_> = w.pins.keys().cloned().collect();
    for id in used {
        if let std::collections::btree_map::Entry::Vacant(e) = w.names.entry(id) {
            let mut n = format!("gpio_net_{id}");
            while !occupied.insert(n.clone()) {
                n.push('_');
            }
            e.insert(n);
        }
    }
    for (idx, (old, cell)) in cells.iter().enumerate() {
        let mut name = format!("gpio_cell_{idx}");
        while !occupied.insert(name.clone()) {
            name.push('_');
        }
        let mut pins = IndexMap::new();
        for (pin, bits) in cell["connections"].as_object().ok_or("missing pins")? {
            if let Some(b) = bits.as_array().and_then(|a| a.first()) {
                pins.insert(pin.clone(), w.net(b)?);
            }
        }
        if cell["type"] == "DFFR" {
            for rail in ["Q", "QB"] {
                if !pins.contains_key(rail) {
                    let mut unused = format!("unused_{idx}_{rail}");
                    while !occupied.insert(unused.clone()) {
                        unused.push('_');
                    }
                    pins.insert(rail.to_owned(), unused);
                }
            }
        }
        w.cells.push((old.clone(), name.clone()));
        c.cells.push(Cell {
            name,
            kind: cell["type"].as_str().ok_or("missing kind")?.into(),
            component: Some(component.into()),
            ports: pins,
            extra: Default::default(),
        });
    }
    for p in &c.ports {
        if p.direction == "output" {
            c.assignments.push(Assignment {
                lhs: p.name.clone(),
                rhs: w.net(&w.pins[&p.name])?,
            });
        }
    }
    let path = dir.join(format!("{}.structural.v", cfg.name));
    fs::write(&path, c.verilog()?)?;
    mapping::yosys(
        exe,
        proof,
        "verify_export",
        &format!(
            "read_verilog -lib cells.v\nread_verilog ../../{}.structural.v\nhierarchy -check -top {}\ncheck -assert\nwrite_json published.json\n",
            cfg.name, cfg.name
        ),
    )?;
    w.verify(
        top,
        &read(&proof.join("published.json"))?["modules"][&cfg.name],
    )?;
    write(
        &dir.join("physical_dhir_v18_stage7.json"),
        &serde_json::to_value(&c)?,
    )?;
    write(
        &dir.join("core_interface_inferred.json"),
        &json!({"status":"PASS","physical_support_enabled":false,"ports":c.ports}),
    )?;
    write(
        &dir.join("io_report.json"),
        &json!({"status":"PASS","io":io}),
    )?;
    crate::xschem::export(root)?;
    crate::routing::export(root)?;
    Ok((c.cells.len(), path))
}
