//! Verify each physical mapping candidate against the live technology-neutral component contracts.
mod extract;
pub(crate) mod liveness;
mod verify;
use crate::{
    event_relation::write_json,
    file_hash::sha256,
    semantic_json::{items, name},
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

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Query {
    Merge {
        contracts: Vec<Value>,
    },
    Liveness {
        contracts: Vec<Value>,
        graph: Value,
    },
    Prune {
        contracts: Vec<Value>,
        liveness: Value,
    },
    Extract {
        recipe: extract::Recipe,
        selector_sha256: Option<String>,
        allow_primitives: bool,
        preserve_clock_nets: Set<String>,
    },
    Verify {
        root: PathBuf,
        mapfile: PathBuf,
        output_name: PathBuf,
    },
}
pub(crate) fn evaluate(q: Query) -> Result<Value> {
    match q {
        Query::Merge { contracts } => {
            let m = merge(&contracts)?;
            Ok(
                json!({"contracts":contracts,"comb":m.comb,"dffs":m.dffs,"primitives":m.prims,"latches":m.latches,"external":m.inputs,"outputs":m.outputs}),
            )
        }
        Query::Liveness { contracts, graph } => liveness::analyze(&contracts, &graph),
        Query::Prune {
            contracts,
            liveness,
        } => contracts
            .into_iter()
            .map(|c| liveness::prune(c, &liveness))
            .collect::<Result<Vec<_>>>()
            .map(Value::Array),
        Query::Extract {
            recipe,
            selector_sha256,
            allow_primitives,
            preserve_clock_nets,
        } => extract::extract(
            &recipe,
            selector_sha256.as_deref(),
            allow_primitives,
            &preserve_clock_nets,
        ),
        Query::Verify {
            root,
            mapfile,
            output_name,
        } => global(&root, &mapfile, &output_name),
    }
}

#[derive(Default)]
pub(crate) struct Merged {
    pub(crate) comb: Map<String, Value>,
    pub(crate) dffs: Vec<Value>,
    pub(crate) prims: Vec<Value>,
    pub(crate) latches: Vec<Value>,
    pub(crate) inputs: Set<String>,
    pub(crate) outputs: Set<String>,
}
pub(crate) fn merge(all: &[Value]) -> Result<Merged> {
    let mut m = Merged::default();
    for c in all {
        if let Some(outputs) = c["combinational_outputs"].as_object() {
            for (k, e) in outputs {
                if m.comb
                    .insert(k.clone(), e.clone())
                    .is_some_and(|old| old != *e)
                {
                    return Err(format!("comb collision {k}"));
                }
            }
        }
        m.dffs.extend_from_slice(items(&c["dffs"]));
        m.prims.extend_from_slice(items(&c["primitives"]));
        m.latches.extend_from_slice(items(&c["latches"]));
        for (field, set) in [
            ("interface_inputs", &mut m.inputs),
            ("interface_outputs", &mut m.outputs),
        ] {
            for n in items(&c[field]) {
                set.insert(name(n)?.into());
            }
        }
    }
    for n in m.comb.keys() {
        m.inputs.remove(n);
    }
    for d in m.dffs.iter().chain(&m.latches) {
        for k in ["q", "qb"] {
            m.inputs.remove(name(&d[k])?);
        }
    }
    for p in &m.prims {
        m.inputs.remove(name(&p["output"])?);
    }
    Ok(m)
}
fn relative(p: &Path, r: &Path) -> String {
    p.strip_prefix(r)
        .unwrap_or(p)
        .to_string_lossy()
        .into_owned()
}
#[derive(Deserialize)]
struct Candidate {
    cells: Vec<extract::Gate>,
    #[serde(default)]
    assignments: Vec<Value>,
}
pub(crate) fn global(root: &Path, mapfile: &Path, out: &Path) -> Result<Value> {
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let b = root.join("build");
    let path = root.join(mapfile);
    let dir = b.join("semantic_neutral_contracts");
    let files = crate::physical_mapping::contract_paths(&dir)?;
    let mut contracts = Vec::new();
    let mut hashes = Map::new();
    for f in files {
        contracts.push(read_json(&f)?);
        hashes.insert(relative(&f, &root), sha256(&f).map_err(|e| e.to_string())?);
    }
    merge(&contracts)?; // Detect conflicting named outputs even when a candidate would prune them.
    let graph_path = b.join("neutral_component_graph.json");
    if !graph_path.exists() {
        return Err(format!(
            "missing neutral component graph for semantic liveness proof: {}",
            graph_path.display()
        ));
    }
    let live = liveness::analyze(&contracts, &read_json(&graph_path)?)?;
    let pruned = contracts
        .into_iter()
        .map(|c| liveness::prune(c, &live))
        .collect::<Result<Vec<_>>>()?;
    let merged = merge(&pruned)?;
    let candidate: Candidate = read_json(&path)?;
    let count = candidate.cells.len();
    let clocks = merged
        .prims
        .iter()
        .filter(|p| p["kind"] == "clock_inverter")
        .map(|p| name(&p["output"]).map(str::to_owned))
        .collect::<Result<Set<_>>>()?;
    let mut outputs = merged.outputs.clone();
    outputs.extend(merged.comb.keys().cloned());
    let recipe = extract::Recipe::global(
        merged.inputs.iter().cloned().collect(),
        outputs.into_iter().collect(),
        candidate.cells,
    );
    let mut got = extract::extract(&recipe, None, true, &clocks)?;
    for row in candidate.assignments {
        if let (Some(n), Some(rhs)) = (row["lhs"].as_str(), row["rhs"].as_str()) {
            got["combinational_outputs"][n] = match rhs {
                "1'b0" => json!(["CONST", 0]),
                "1'b1" => json!(["CONST", 1]),
                _ => json!(["VAR", rhs]),
            };
        }
    }
    let proof = verify::compare(&merged, &got)?;
    let result = json!({"version":"bio2rtl-global-semantic-map-proof-v3","status":if proof.failures.is_empty(){"PASS"}else{"FAIL"},"cells":count,
        "dff_count":merged.dffs.len(),"comb_role_count":merged.comb.len(),"primitive_count":merged.prims.len(),"latch_count":merged.latches.len(),
        "truth_checks":proof.checks,"failures":proof.failures,"details":proof.details,"semantic_liveness":live,"mapped_from_neutral_contracts_only":true,
        "mapped_candidate_file":relative(&path,&root),"mapped_candidate_sha256":sha256(&path).map_err(|e|e.to_string())?,"neutral_contract_sha256":hashes});
    write_json(&b.join(out), &result)?;
    Ok(result)
}
