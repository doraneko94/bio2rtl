//! Connect independently recovered component interfaces to the configured digital-core boundary.
mod order;
use crate::{
    event_relation::write_json,
    interface, recipe_keys,
    semantic_json::{int, items, name, truthy},
    semantic_literal::repr,
    xschem::read_json,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;
struct Contract {
    data: Value,
    inputs: Set<String>,
    outputs: Set<String>,
}
fn names(row: &Value) -> Result<Set<String>> {
    items(row)
        .iter()
        .map(|x| name(x).map(str::to_owned))
        .collect()
}
fn read_contracts(b: &Path) -> Result<Map<String, Contract>> {
    let dir = b.join("semantic_neutral_contracts");
    let mut cs = Map::new();
    if dir.exists() {
        let mut files = fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .map(|r| r.map(|x| x.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        files.sort();
        for p in files
            .iter()
            .filter(|p| p.extension().is_some_and(|s| s == "json"))
        {
            let data: Value = read_json(p)?;
            let comp = data["component_class"].as_str().unwrap_or("");
            if comp.is_empty() {
                return Err(format!(
                    "neutral contract without component_class: {}",
                    p.display()
                ));
            }
            if cs.contains_key(comp) {
                return Err(format!("duplicate neutral component contract: {comp}"));
            }
            let inputs = names(&data["interface_inputs"])?;
            let mut outputs = names(&data["interface_outputs"])?;
            if let Some(m) = data["combinational_outputs"].as_object() {
                outputs.extend(m.keys().cloned());
            }
            for (group, pins) in [
                ("dffs", &["q", "qb"][..]),
                ("latches", &["q", "qb"][..]),
                ("primitives", &["output"][..]),
            ] {
                for x in items(&data[group]) {
                    for &pin in pins {
                        if let Some(n) = x[pin].as_str().filter(|s| !s.is_empty()) {
                            outputs.insert(n.into());
                        }
                    }
                }
            }
            cs.insert(
                comp.to_owned(),
                Contract {
                    data,
                    inputs,
                    outputs,
                },
            );
        }
    }
    if cs.is_empty() {
        return Err("semantic neutral contracts have not been generated".into());
    }
    Ok(cs)
}
pub(crate) fn boundary(ps: &Value) -> Result<(Set<String>, Set<String>)> {
    let mut ins = Set::new();
    let mut outs = Set::new();
    if let Some(r) = ps["reset"]["core_net"].as_str().filter(|s| !s.is_empty()) {
        ins.insert(r.into());
    }
    for pad in items(&ps["pads"]) {
        let kind = name(&pad["kind"])?;
        if kind == "direct_input" {
            ins.insert(
                pad["core_net"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("direct_input pad lacks core_net: {}", repr(pad)))?
                    .into(),
            );
            continue;
        }
        if !matches!(kind, "open_drain" | "bidirectional_gpio" | "gpio_output") {
            return Err(format!(
                "unsupported core interface kind {} for pad {}",
                repr(&pad["kind"]),
                pad["name"].as_str().unwrap_or("None")
            ));
        }
        if let Some(bindings) = pad["bindings"].as_object() {
            for (pin, value) in bindings {
                let n = name(value)?.trim();
                let input = match (kind, pin.as_str()) {
                    ("open_drain", "IN")
                    | ("bidirectional_gpio" | "gpio_output", "INPUT_VALUE") => Some(true),
                    ("open_drain", "LOW")
                    | ("bidirectional_gpio" | "gpio_output", "OUT" | "OUT_B" | "DIR" | "DIR_B") => {
                        Some(false)
                    }
                    _ => None,
                };
                if matches!(n, "1'b0" | "1'h0" | "1'd0" | "1'b1" | "1'h1" | "1'd1") {
                    if input != Some(false) {
                        return Err(format!(
                            "constant binding is only valid for a core-driven support input: {kind}.{pin}={n}"
                        ));
                    }
                } else {
                    match input {
                        Some(true) => {
                            ins.insert(n.into());
                        }
                        Some(false) => {
                            outs.insert(n.into());
                        }
                        None => {
                            return Err(format!(
                                "unsupported/missing core interface role {kind}.{pin}: None"
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok((ins, outs))
}
fn selector(arch: &Value, core: &Value, clock: &Value) -> Result<String> {
    let mut states = Vec::new();
    for x in items(&arch["physical_state"]) {
        let bits = x.get("bits").map_or(Ok(0), int)?;
        states.push(json!({"role":x["role"],"bits":bits,"clock_domain":x["clock_domain"],"proof":x["proof"],"requires_phase_split_realization":truthy(&x["requires_phase_split_realization"])}));
    }
    states.sort_by(|a, b| {
        let key = |r: &Value| {
            (
                r["role"].as_str().unwrap_or("None").to_string(),
                r["bits"].as_i64(),
                r["clock_domain"].as_str().unwrap_or("None").to_string(),
                r["proof"].as_str().unwrap_or("None").to_string(),
            )
        };
        key(a).cmp(&key(b))
    });
    let non=items(&arch["non_dff_state"]).iter().map(|x|json!({"bits":x["bits"],"role":x["role"],"implementation_class":x["implementation_class"],"proof":x["proof"]})).collect::<Vec<_>>();
    let mut pads = Vec::new();
    for p in items(&core["pads"]) {
        let keys = p["bindings"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.keys().cloned())
            .collect::<Vec<_>>();
        pads.push((
            p["kind"].as_str().unwrap_or("None").to_string(),
            keys,
            truthy(&p["core_net"]),
            &p["kind"],
        ));
    }
    pads.sort_by(|a, b| (&a.0, &a.1, a.2).cmp(&(&b.0, &b.1, b.2)));
    let pads = pads
        .into_iter()
        .map(|(_, bindings, net, kind)| json!({"kind":kind,"bindings":bindings,"has_core_net":net}))
        .collect::<Vec<_>>();
    Ok(recipe_keys::hash(
        &json!({"architecture_state_shape":states,"non_dff_state_shape":non,"clock":{"mode":clock["mode"],"source":clock["source"]},
        "core_interface_shape":{"has_reset":truthy(&core["reset"]["core_net"]),"pads":pads}}),
    ))
}
fn plan(cs: &Map<String, Contract>, core: &Value, selector: &str) -> Result<Value> {
    let (mut ins, mut outs) = boundary(core)?;
    let mut produced = Set::new();
    let mut external = Set::new();
    let mut has_state = false;
    let mut static_outputs = Set::new();
    let mut literals = Map::new();
    for c in cs.values() {
        produced.extend(c.outputs.iter().cloned());
        external.extend(c.inputs.iter().cloned());
        has_state |= truthy(&c.data["dffs"]) || truthy(&c.data["latches"]);
        if c.data["derivation"]["kind"] == "proof-constant-gpio" {
            static_outputs.extend(names(&c.data["interface_outputs"])?);
            if let Some(m) = c.data["combinational_outputs"].as_object() {
                for (n, e) in m {
                    if e.as_array()
                        .is_some_and(|a| a.len() >= 2 && a[0] == "CONST")
                    {
                        literals.insert(n.as_str(), format!("1'b{}", int(&e[1])?));
                    }
                }
            }
        }
    }
    external.retain(|s| !produced.contains(s));
    if outs.is_empty() {
        outs.extend(static_outputs);
    }
    if !has_state {
        ins.remove("reset");
    }
    for (diff, reason) in [
        (
            &ins - &external,
            "core interface requests inputs not consumed by semantic contracts",
        ),
        (
            &external - &ins,
            "semantic contracts expose external inputs without core-interface binding",
        ),
    ] {
        if !diff.is_empty() {
            return Err(format!("{reason}: {}", repr(&json!(diff))));
        }
    }
    let aliases = core["core_aliases"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut assignments = Vec::new();
    for n in &outs {
        let rhs = if let Some(v) = literals.get(n.as_str()) {
            v.as_str()
        } else if produced.contains(n) {
            continue;
        } else {
            let value = aliases.get(n).ok_or_else(|| {
                format!(
                    "core output {} is not produced by contracts and has no core-interface alias",
                    repr(&json!(n))
                )
            })?;
            let rhs = name(value)?;
            if !produced.contains(rhs) {
                return Err(format!(
                    "core alias {}->{} points to an undriven semantic net",
                    repr(&json!(n)),
                    repr(value)
                ));
            }
            rhs
        };
        assignments.push(json!({"lhs":n,"rhs":rhs}));
    }
    let unused = aliases
        .keys()
        .filter(|n| !outs.contains(*n))
        .collect::<Vec<_>>();
    if !unused.is_empty() {
        return Err(format!(
            "core interface contains unused public aliases: {}",
            repr(&json!(unused))
        ));
    }
    let ports = ins
        .iter()
        .map(|n| json!({"name":n,"direction":"input"}))
        .chain(outs.iter().map(|n| json!({"name":n,"direction":"output"})))
        .collect::<Vec<_>>();
    Ok(
        json!({"component_order":order::order(cs),"ports":ports,"assignments":assignments,"selector":selector,"resolved_from":"semantic_contracts+core_interface",
        "audit":{"contract_components":cs.keys().collect::<Vec<_>>(),"semantic_external_inputs":external,"core_boundary_inputs":ins,"core_boundary_outputs":outs,"produced_nets":produced.len(),"public_aliases":aliases}}),
    )
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Boundary,
    Selector,
    Plan,
    Emit,
}
#[derive(Deserialize)]
pub(crate) struct Query {
    root: PathBuf,
    config: PathBuf,
    action: Action,
}
pub(crate) fn emit(root: &Path, config: &Path) -> Result<Value> {
    evaluate(Query {
        root: root.into(),
        config: config.into(),
        action: Action::Emit,
    })
}
pub(crate) fn evaluate(q: Query) -> Result<Value> {
    let b = q.root.join("build");
    let project = crate::project::load(&q.config)?;
    let contracts = match q.action {
        Action::Plan | Action::Emit => Some(read_contracts(&b)?),
        _ => None,
    };
    let inputs = interface::Inputs::from_project(&q.root, interface::Mode::Core, project)?;
    let write = matches!(q.action, Action::Plan | Action::Emit) && !inputs.project.physical_support;
    let core = inputs.resolve(write)?;
    if matches!(q.action, Action::Boundary) {
        return Ok(json!(boundary(&core)?));
    }
    let hash = selector(&inputs.architecture, &core, inputs.clock())?;
    let Some(contracts) = contracts else {
        return Ok(json!(hash));
    };
    let plan = plan(&contracts, &core, &hash)?;
    if matches!(q.action, Action::Plan) {
        return Ok(plan);
    }
    let keys = recipe_keys::selectors(&q.root)?;
    let mut selected = json!({});
    let mut missing = Vec::new();
    for v in items(&plan["component_order"]) {
        let k = name(v)?;
        if let Some(key) = keys.get(k) {
            selected[k] = key.clone()
        } else {
            missing.push(k);
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "neutral graph references components without semantic selectors: {}",
            repr(&json!(missing))
        ));
    }
    let module = inputs
        .project
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let graph = json!({"version":"bio2rtl-neutral-component-graph-v2","status":"PASS","module":module,"selector":hash,
        "component_order":plan["component_order"],"component_selectors":selected,"ports":plan["ports"],"assignments":plan["assignments"],
        "resolved_from":plan["resolved_from"],"derivation_audit":plan["audit"],"technology_specific_cell_choices":false,"benchmark_graph_cache_read":false});
    write_json(&b.join("neutral_component_graph.json"), &graph)?;
    Ok(graph)
}
