//! Compare two technology netlists. Assign each gate to the set of synchronous
//! destinations it feeds, stopping at state boundaries; shared logic counts once.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
struct Cell {
    #[serde(rename = "type")]
    kind: String,
    connections: BTreeMap<String, Vec<Value>>,
    port_directions: BTreeMap<String, String>,
}
#[derive(Deserialize)]
struct Signal {
    bits: Vec<Value>,
}
#[derive(Deserialize)]
struct Module {
    netnames: BTreeMap<String, Signal>,
    cells: BTreeMap<String, Cell>,
    ports: BTreeMap<String, Signal>,
}
fn role(name: &str) -> Option<&'static str> {
    match name {
        "slot" | "phase" => Some("sample_timebase"),
        "first" | "second" | "sync1" | "sync2" | "prepared" | "published" | "published_oe"
        | "stored_pad_data" | "stored_pad_oe" => Some("gpio"),
        _ => None,
    }
}
fn inventory(path: &str, top: &str, areas: &BTreeMap<String, f64>) -> Result<Value> {
    let mut net: Value = serde_json::from_slice(&fs::read(path)?)?;
    let m: Module = serde_json::from_value(net["modules"][top].take())?;
    let mut names = BTreeMap::<u64, BTreeSet<&str>>::new();
    for (name, signal) in &m.netnames {
        if let Some(r) = role(name) {
            for id in signal.bits.iter().filter_map(Value::as_u64) {
                names.entry(id).or_default().insert(r);
            }
        }
    }
    let mut driver = BTreeMap::new();
    let mut queue = VecDeque::new();
    let mut roles = BTreeMap::<&str, BTreeSet<&str>>::new();
    for (name, c) in &m.cells {
        let outputs = c
            .connections
            .iter()
            .filter(|(p, _)| c.port_directions[*p] == "output")
            .flat_map(|(_, bits)| bits.iter().filter_map(Value::as_u64));
        let mut destinations = BTreeSet::new();
        for id in outputs {
            if driver.insert(id, name.as_str()).is_some() {
                return Err("multiple cell drivers".into());
            }
            if let Some(rs) = names.get(&id) {
                destinations.extend(rs);
            }
        }
        if c.kind == "DFFR" {
            if destinations.is_empty() {
                destinations.insert("functional_state");
            }
            roles.entry(name).or_default().insert("storage");
            for r in destinations {
                for id in c.connections["D"].iter().filter_map(Value::as_u64) {
                    queue.push_back((id, r));
                }
            }
        }
    }
    for p in ["oe", "data"] {
        for id in m.ports[p].bits.iter().filter_map(Value::as_u64) {
            queue.push_back((id, "gpio"));
        }
    }
    while let Some((id, r)) = queue.pop_front() {
        let Some(&name) = driver.get(&id) else {
            continue;
        };
        let c = &m.cells[name];
        if c.kind == "DFFR" || !roles.entry(name).or_default().insert(r) {
            continue;
        }
        for (p, bits) in &c.connections {
            if c.port_directions[p] == "input" {
                for id in bits.iter().filter_map(Value::as_u64) {
                    queue.push_back((id, r));
                }
            }
        }
    }
    let mut hist = BTreeMap::new();
    let mut groups = BTreeMap::<&str, (usize, f64)>::new();
    let mut total = 0.;
    for (name, c) in &m.cells {
        let area = *areas
            .get(&c.kind)
            .ok_or_else(|| format!("unmapped cell {}", c.kind))?;
        *hist.entry(&c.kind).or_insert(0usize) += 1;
        let group = match roles.get(name.as_str()) {
            None => "unattributed",
            Some(rs) if rs.len() == 1 => rs.first().unwrap(),
            Some(_) => "shared",
        };
        let g = groups.entry(group).or_default();
        g.0 += 1;
        g.1 += area;
        total += area;
    }
    let rounded = |n: f64| (n * 100.).round() / 100.;
    Ok(
        json!({"count":m.cells.len(),"by_type":hist,"area_um2":rounded(total),
        "by_destination":groups.into_iter().map(|(role,(n,a))|(role,json!({"count":n,"area_um2":rounded(a)}))).collect::<BTreeMap<_,_>>(),
        "netlist_sha256":bio2rtl::file_hash::sha256(path.as_ref())?}),
    )
}
fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (gen_file, gen_top, manifest, hand) = match args.as_slice() {
        [net, top, record] => (net, top, record, None),
        [net, top, hand_net, hand_top, record] => (net, top, record, Some((hand_net, hand_top))),
        _ => {
            return Err(
                "expected generated net and top, optional hand net and top, compiler record".into(),
            );
        }
    };
    let lib: Value = serde_json::from_str(include_str!("../technology/tr1um_cell_area.json"))?;
    let areas = serde_json::from_value(lib["cell_area_um2"].clone())?;
    let generated = inventory(gen_file, gen_top, &areas)?;
    let source: Value = serde_json::from_slice(&fs::read(manifest)?)?;
    if source["status"] != "PASS"
        || generated["count"] != source["total_cells"]
        || generated["by_type"] != source["by_type"]
        || generated["area_um2"] != source["area_um2"]
    {
        return Err("compiler inventory differs".into());
    }
    let scope = "Sequential cells are storage, including embedded reset. Combinational cells are attributed to the register D or pad output cones they feed. Shared logic counted once; functional_state includes arithmetic and protocol logic.";
    let result = if let Some((net, top)) = hand {
        json!({"generated": generated, "handwritten": inventory(net, top, &areas)?,
            "scope": format!("Same vector GPIO, output enables, external reset/time reference, synth -noabc and TR-1um techmap. {scope}")})
    } else {
        json!({"generated": generated, "scope": scope})
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
