//! Prove packed-bit replacements using the recovered phase topology and the legal tuple schema.
use super::{Context, Sources, result_lines};
use crate::{
    event_relation::{write_json, write_text},
    semantic_frontend::hash,
    semantic_json::{items, name},
    xschem::read_json,
};
use clap::Parser;
use serde_json::{Value, json};
use std::{ffi::OsString, path::PathBuf};

#[derive(Parser)]
struct Analyze {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    quotient: PathBuf,
    #[arg(long)]
    direct_table: PathBuf,
    #[arg(long)]
    legal_product: PathBuf,
    #[arg(long)]
    phase_product: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

pub(crate) fn run(argv: &[OsString]) -> super::Result<String> {
    let a = Analyze::parse_from(argv);
    let legal: Value = read_json(&a.legal_product)?;
    let phase: Value = read_json(&a.phase_product)?;
    if legal["proof_result"] != "PASS" || items(&legal["states"]).is_empty() {
        return Err("FAIL legal ownership product is not nonempty PASS".into());
    }
    if phase["proof_result"] != "PASS" {
        return Err("FAIL recovered phase product is not PASS".into());
    }
    let fields = |k: &str| {
        items(&legal[k])
            .iter()
            .map(name)
            .collect::<super::Result<Vec<_>>>()
    };
    let states = fields("state_tuple")?;
    let edges = fields("edge_tuple")?;
    let schema = json!({"state_tuple":states,"edge_tuple":edges});
    let mut lines = Vec::new();
    let payload = if ["class", "phase", "data"]
        .iter()
        .any(|k| !states.contains(k))
        || [
            "class",
            "phase",
            "data",
            "event",
            "next_class",
            "next_phase",
            "next_data",
        ]
        .iter()
        .any(|k| !edges.contains(k))
    {
        lines.extend([
            "BIO2RTL OBSERVATION-LOCAL PACKED-BIT SPECIALIZATION".into(),
            "=".repeat(96),
            "OPTIONAL RESULT: N/A".into(),
            "reason: detector topology has no phase/data product".into(),
            "RESULT: PASS".into(),
        ]);
        json!({"version":"observation-local-packed-bit-specialization-v2","proof_model":"SCHEMA_DRIVEN_LEGAL_PRODUCT","results":[],"n_a":true,"n_a_reason":"legal product has no phase/data scheduler tuple; packed observation specialization is not applicable","legal_product_schema":schema})
    } else {
        let ir = read_json(&a.ir)?;
        let q = read_json(&a.quotient)?;
        let table = read_json(&a.direct_table)?;
        let topology = &phase["topology"];
        let sources = Sources::new(&ir, &q, &table, &legal, Context::Production { topology })?;
        let results = sources.packed_results()?;
        let count = items(&legal["states"]).len();
        let raw = &legal["raw_edge_count"];
        lines.extend([
            "BIO2RTL SCHEMA-DRIVEN OBSERVATION-LOCAL PACKED-BIT SPECIALIZATION".into(),
            "=".repeat(96),
            format!(
                "legal product             : {count} states / {} raw edges",
                crate::semantic_literal::repr(raw)
            ),
        ]);
        result_lines(&mut lines, &results)?;
        json!({"version":"observation-local-packed-bit-specialization-v2-schema-driven",
            "inputs":{"ir_sha256":hash(&a.ir)?,"quotient_sha256":hash(&a.quotient)?,"direct_table_sha256":hash(&a.direct_table)?,"legal_product_sha256":hash(&a.legal_product)?,"phase_product_sha256":hash(&a.phase_product)?},
            "proof_model":"SCHEMA_DRIVEN_CLASS_FLAG_REACHABILITY_PLUS_RECOVERED_PHASE_LEGAL_PRODUCT",
            "legal_product":{"states":count,"raw_edges":raw,"stored_unique_edges":super::array(&legal["unique_edges"])?.len(),"class_event_edges":sources.edges.len(),"state_tuple":states,"edge_tuple":edges},
            "phase_topology":topology,"results":results,
            "notes":["No counter register, event, scheduler-source, GPIO-bit, or tuple-position identity is hard-coded.","Concrete guard environments are reconstructed from legal-product edge schema and recovered phase topology.","Unknown unrelated guard state is existentially widened.","Alternative formulas use bounded one/two-atom equalities over other physical canonical tracked state."]})
    };
    let report = lines.join("\n") + "\n";
    write_json(&a.output, &payload)?;
    write_text(&a.report, &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    // The schema may contain both a tracked register and untracked auxiliary state, in any order.
    #[test]
    fn honors_reset_and_binds_observed_tuple_columns_without_counter_pair() {
        let ir = json!({"architectural_registers":[{"id":"stored"},{"id":"gate"},{"id":"aux"}],"scheduler_owned_sources":[],
            "storage_optimization":{"register_storage":[{"register":"stored","storage_kind":"PACKED_MASK_BITS","stored_bits":[3],"storage_bits":1},{"register":"gate","storage_kind":"DIRECT","storage_bits":1}]},
            "startup":{"register_values":[{"register":"stored","value":["CONST",8]}]},"update_rules":[]});
        let q = json!({"tracked_registers":["gate"],"classes":[{"code":0,"representative":[0]}]});
        let table = json!({"reset_code":0,"rows":{"0":{"tick":[{"transition_id":"t","guard":[{"expression":["REG","stored"],"polarity":1},{"expression":["REG","gate"],"polarity":1}],"next_map":[{"code":0}]}]}}});
        let legal = json!({"proof_result":"PASS","state_tuple":["aux","gate","data","phase","class"],"edge_tuple":["next_phase","gate","next_data","class","aux","event","next_class","phase","data"],
            "states":[[4,1,0,0,0],[5,1,0,0,0],[6,0,0,0,0]],"unique_edges":[[1,1,0,0,4,"tick",0,0,0],[1,1,0,0,5,"tick",0,0,0],[1,0,0,0,6,"tick",0,0,0]]});
        let topo = json!({"phase_source":"clock","data_history_source":"history","phase_input_bit":4,"data_input_bit":7,"active_phase_level":1});
        let sources = Sources::new(
            &ir,
            &q,
            &table,
            &legal,
            Context::Production { topology: &topo },
        )
        .unwrap();
        let result = &sources.packed_results().unwrap()[0];
        assert_eq!(result["observation_product_instances"], 2);
        assert_eq!(result["reset_flag"], 1);
        assert_eq!(result["formula_text"], "(gate==0)");
    }
}
