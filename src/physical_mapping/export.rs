//! Export an alternate global mapping without selecting it as the production circuit.
use super::{Result, audit};
use crate::{file_hash::input_error, physical, xschem::read_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize)]
pub(crate) struct Export {
    root: PathBuf,
    candidate: Candidate,
    graph: Value,
    filename: PathBuf,
}

#[derive(Deserialize)]
struct Candidate {
    // DHIR sorts JSON keys. Verilog preserves the mapper's original pin order.
    cells: Option<Vec<InputCell>>,
    #[serde(default)]
    version: Value,
    #[serde(default)]
    connectivity_audit: Value,
}

// Partial or malformed cells still go through the same validator as the legacy object API.
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum InputCell {
    Wired {
        ports: IndexMap<String, String>,
        #[serde(flatten)]
        fields: serde_json::Map<String, Value>,
    },
    Other(Value),
}

pub(crate) fn export_candidate(job: Export) -> Result<Value> {
    let build = job.root.join("build");
    let base: Value = read_json(&build.join("physical_dhir_v18_stage7.json"))?;
    let module = base.get("module").ok_or("key:module")?;
    let ports = job.graph.get("ports").ok_or("key:ports")?;
    let cells = job.candidate.cells.ok_or("key:cells")?;
    let timescale = base
        .get("timescale")
        .cloned()
        .unwrap_or_else(|| json!("`timescale 1ns/1ps"));
    let assignments = job
        .graph
        .get("assignments")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let ir = json!({
        "version": "bio2rtl-physical-dhir-v1", "module": module, "timescale": timescale,
        "source_architecture_dhir_version": base["source_architecture_dhir_version"],
        "technology": "TR-1um", "ports": ports, "cells": cells, "assignments": assignments,
        "mapping_mode": "global_semantic_neutral_dag", "trusted_sv_read_by_mapper": false,
        "global_semantic_candidate_version": job.candidate.version,
        "global_semantic_connectivity_audit": job.candidate.connectivity_audit,
    });
    physical::validate_ir(&ir)?;
    let out = build.join(job.filename);
    crate::event_relation::write_json_file(&out, &ir)?;
    let mut circuit: physical::Circuit = serde_json::from_value(ir).map_err(|e| e.to_string())?;
    for (cell, input) in circuit.cells.iter_mut().zip(cells) {
        if let InputCell::Wired { ports, .. } = input {
            cell.ports = ports;
        }
    }
    let sv = build.join(format!("{}.global_candidate.structural.v", circuit.module));
    std::fs::write(&sv, circuit.verilog()?).map_err(|e| input_error(&sv, &e))?;
    let relative = |p: PathBuf| {
        p.strip_prefix(&job.root)
            .map(PathBuf::from)
            .map_err(|_| format!("{} is outside {}", p.display(), job.root.display()))
    };
    Ok(
        json!({"physical_dhir": relative(out)?, "structural_sv": relative(sv)?,
        "histogram": audit::histogram(&circuit.cells).into_iter().collect::<Vec<_>>(),
        "cells": circuit.cells.len()}),
    )
}
