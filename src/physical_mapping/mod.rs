//! Build local and shared gate mappings and publish only a verified selection.
mod audit;
pub(crate) use audit::summary;
mod direct;
pub(crate) use direct::compile_named;
mod export;
mod global;
pub(crate) use export::{Export, export_candidate};
mod local;
mod project;
use crate::{
    event_relation::write_json,
    mapping_proof,
    physical::{Cell, Circuit},
    semantic_json::{int, items, truthy},
    xschem::read_json,
};
pub(crate) use project::{Project, compile, encoding};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;
type Area = Map<String, f64>;
fn cell_area(cells: &[Cell], table: &Area) -> Result<f64> {
    crate::cell_mapper::area::total(cells.iter().map(|cell| cell.kind.as_str()), table)
}
pub(crate) fn contract_paths(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = fs::read_dir(dir)
        .map_err(|e| crate::file_hash::input_error(dir, &e))?
        .map(|r| r.map(|x| x.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    files.retain(|f| f.extension().is_some_and(|e| e == "json"));
    files.sort();
    Ok(files)
}

fn read_contracts<T>(
    root: &Path,
    components_only: bool,
    mut decode: impl FnMut(String, Value) -> T,
) -> Result<Vec<T>> {
    let dir = root.join("build/semantic_neutral_contracts");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut contracts = Vec::new();
    for path in contract_paths(&dir)? {
        let text =
            fs::read_to_string(&path).map_err(|e| crate::file_hash::input_error(&path, &e))?;
        let contract: Value = serde_json::from_str(&text)
            .map_err(|e| format!("invalid json:{}\n{e}", path.display()))?;
        if !components_only || truthy(&contract["component_class"]) {
            contracts.push(decode(text, contract));
        }
    }
    Ok(contracts)
}

fn collect(root: &Path) -> Result<Vec<Value>> {
    read_contracts(root, true, |_, contract| contract)
}

pub(crate) fn documents(root: &Path, components_only: bool) -> Result<Vec<String>> {
    // The Python object interface preserves key order, including user-provided cell pins.
    let dir = root.join("build/semantic_neutral_contracts");
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    read_contracts(root, components_only, |text, _| text)
}
#[derive(Deserialize)]
pub(crate) struct Job {
    root: PathBuf,
    config: PathBuf,
    architecture: Value,
    recipe_cache: PathBuf,
    neutral_cache: PathBuf,
    encoding_plan: Value,
    graph: Value,
    keys: Value,
}
pub(crate) fn finish(j: Job) -> Result<Value> {
    let cache: local::Recipes = read_json(&j.recipe_cache)?;
    let neutral = if j.neutral_cache.exists() {
        read_json(&j.neutral_cache)?
    } else {
        json!({})
    };
    finish_with(j, cache, neutral)
}
fn finish_with(j: Job, cache: local::Recipes, neutral: Value) -> Result<Value> {
    let b = j.root.join("build");
    let technology = j.root.join("technology");
    let (_, cfg) = crate::project::load(&j.config)?;
    let module = cfg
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

    let timescale = cache
        .timescale
        .clone()
        .unwrap_or_else(|| "`timescale 1ns/1ps".into());

    let areas: Value = read_json(&technology.join("tr1um_cell_area.json"))?;
    let area: Area =
        serde_json::from_value(areas["cell_area_um2"].clone()).map_err(|e| e.to_string())?;
    let p = technology.join("neutral_primitive_recipes_v1.json");
    let primitives = if p.exists() {
        read_json(&p)?
    } else {
        json!({"primitives":{}})
    };
    let contracts = collect(&j.root)?;
    let live = mapping_proof::liveness::analyze(&contracts, &j.graph)?;
    write_json(&b.join("SEMANTIC_LIVENESS.json"), &live)?;
    let contracts = contracts
        .into_iter()
        .map(|c| mapping_proof::liveness::prune(c, &live))
        .collect::<Result<Vec<_>>>()?;
    let local = local::select(local::Inputs {
        graph: &j.graph,
        keys: &j.keys,
        cache,
        neutral: &neutral,
        contracts: &contracts,
        liveness: &live,
        primitive: &primitives,
        area: &area,
    })?;
    let local_area = cell_area(&local.cells, &area)?;
    let local_count = local.cells.len();
    let candidate = global::map(&contracts, &live, &j.graph, &area, &primitives)?;
    let candidate_file = "global_semantic_map_candidate.json";
    write_json(&b.join(candidate_file), &candidate.json())?;
    let global_proof_file = "GLOBAL_SEMANTIC_MAP_PROOF.json";
    let proof = mapping_proof::global(
        &j.root,
        &b.join(candidate_file),
        Path::new(global_proof_file),
    )?;
    let valid = candidate.audit["status"] == "PASS" && proof["status"] == "PASS";
    let use_global = valid && candidate.area < local_area;
    let mode = if use_global {
        "global_semantic_neutral_dag"
    } else {
        "declarative_component_recipe_cache+neutral_boolean_fallback"
    };
    let global_report = json!({"admissible":valid,"selected":use_global,"candidate_cells":candidate.cells.len(),"candidate_area_um2":candidate.area,"local_cells":local_count,
        "local_area_um2":local_area,"proof_status":proof["status"],"truth_checks":proof["truth_checks"],"proof_file":global_proof_file,"candidate_file":candidate_file});
    let cells = if use_global {
        candidate.cells
    } else {
        local.cells
    };
    let audit = audit::connectivity(
        &cells,
        &audit::ports(&j.graph, "input")?,
        &audit::ports(&j.graph, "output")?,
        &j.graph["assignments"],
    )?;
    if audit["status"] != "PASS" {
        return Err(format!(
            "selected physical mapping connectivity/dead-cone audit failed: {audit}"
        ));
    }
    let circuit = Circuit {
        version: "bio2rtl-physical-dhir-v1".into(),
        module: module.clone(),
        timescale: Some(timescale),
        cells,
        ports: serde_json::from_value(j.graph["ports"].clone()).map_err(|e| e.to_string())?,
        assignments: serde_json::from_value(j.graph["assignments"].clone())
            .map_err(|e| e.to_string())?,
    };
    circuit.validate()?;
    let out = "physical_dhir_v18_stage7.json";
    let ir = json!({"version":circuit.version,"module":module,"timescale":circuit.timescale,"source_architecture_dhir_version":j.architecture["version"],
        "technology":"TR-1um","ports":j.graph["ports"],"cells":circuit.cells,"assignments":j.graph["assignments"],"mapping_mode":mode,
        "component_recipe_keys":j.keys,"control_encoding_plan":j.encoding_plan,"trusted_sv_read_by_mapper":false,
        "global_semantic_connectivity_audit":if use_global{Some(candidate.audit)}else{None},"selected_connectivity_audit":audit,"semantic_liveness":live,"global_semantic_mapping":global_report});
    write_json(&b.join(out), &ir)?;
    let selected_file = "selected_physical_map_candidate.json";
    write_json(
        &b.join(selected_file),
        &json!({"version":"bio2rtl-selected-physical-proof-candidate-v1","status":"PASS","cells":ir["cells"],"assignments":j.graph["assignments"]}),
    )?;
    let selected_proof_file = "SELECTED_PHYSICAL_MAP_PROOF.json";
    let selected = mapping_proof::global(
        &j.root,
        &b.join(selected_file),
        Path::new(selected_proof_file),
    )?;
    if selected["status"] != "PASS" {
        return Err(format!(
            "selected physical mapping proof failed: {}",
            selected["failures"]
        ));
    }
    let sv = format!("{module}.structural.v");
    crate::xschem::write_file(&b.join(&sv), &circuit.verilog()?)?;
    let hist = audit::histogram(&circuit.cells);
    let total = audit::histogram_area(&hist, &area)?;
    let expected = items(&j.architecture["physical_state"])
        .iter()
        .map(|s| int(&s["bits"]))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .sum::<i64>();
    let dffr = hist.get("DFFR").copied().unwrap_or(0);
    if expected != dffr as i64 {
        return Err(format!("DFFR mismatch {dffr} != {expected}"));
    }
    let summary = audit::summary(&circuit.cells, &j.graph["assignments"], Some(&area))?;
    let report = json!({"version":"bio2rtl-stage9-declarative-mapper-v2","status":"PASS","recipe_cache_misses":local.fallback.len(),"generic_fallback_components":local.fallback,
        "component_selections":local.selections,"components":items(&j.graph["component_order"]).len(),"neutral_component_graph_selector":j.graph["selector"],"total_cells":circuit.cells.len(),
        "dffr":dffr,"area_um2":total,"physical_dhir":out,"structural_sv":sv,"trusted_sv_read_by_mapper":false,"control_encoding_plan":j.encoding_plan,"mapping_mode":mode,
        "global_semantic_mapping":global_report,"semantic_liveness":live,"selected_connectivity_audit":audit,"selected_physical_mapping_proof":{"status":selected["status"],
        "truth_checks":selected["truth_checks"],"proof_file":selected_proof_file},"component_summary":summary,"recipe_interface_rejections":local.rejected});
    write_json(&b.join("stage7_declarative_mapper_report.json"), &report)?;
    Ok(report)
}

pub(crate) fn merged_contracts(root: &Path, contracts: Option<Vec<Value>>) -> Result<Value> {
    let contracts = match contracts {
        Some(cs) if !cs.is_empty() => cs,
        _ => collect(root)?,
    };
    let (contract, owners, _) = global::merge_contracts(&contracts)?;
    Ok(json!({"contract":contract, "producer_owners":owners, "contracts":contracts}))
}

#[derive(Deserialize)]
pub(crate) struct SharedJob {
    root: PathBuf,
    graph: Value,
    area: Area,
    primitives: Value,
    contracts: Option<Vec<Value>>,
    liveness: Option<Value>,
}
pub(crate) fn shared(j: SharedJob) -> Result<global::OrderedCandidate> {
    let raw = match j.contracts {
        Some(c) if !c.is_empty() => c,
        _ => collect(&j.root)?,
    };
    let live = match j.liveness {
        Some(v) if truthy(&v) => v,
        _ => mapping_proof::liveness::analyze(&raw, &j.graph)?,
    };
    let cs = raw
        .into_iter()
        .map(|c| mapping_proof::liveness::prune(c, &live))
        .collect::<Result<Vec<_>>>()?;
    global::map(&cs, &live, &j.graph, &j.area, &j.primitives).map(Into::into)
}

#[derive(Deserialize)]
pub(crate) struct AuditJob {
    cells: Vec<Cell>,
    external_inputs: Vec<String>,
    required_outputs: Vec<String>,
    assignments: Value,
}
pub(crate) fn audit(j: AuditJob) -> Result<Value> {
    audit::connectivity(
        &j.cells,
        &j.external_inputs,
        &j.required_outputs,
        &j.assignments,
    )
}
pub(crate) use global::OrderedCandidate;
