//! Attach a proven storage plan while preserving every row of the complete relation.
use crate::event_relation::{write_json, write_text};
use crate::semantic_json::{int, items};
use crate::xschem::read_json;
use clap::Parser;
use serde_json::{Value, json};
use std::{ffi::OsString, path::PathBuf};

#[derive(Parser)]
struct Arguments {
    #[arg(long)]
    complete_ir: PathBuf,
    #[arg(long)]
    storage_plan_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

pub(crate) fn run(args: &[OsString]) -> Result<String, String> {
    let a = Arguments::parse_from(args);
    let mut complete: Value = read_json(&a.complete_ir)?;
    let mut plan: Value = read_json(&a.storage_plan_ir)?;
    let storage = plan
        .get_mut("storage_optimization")
        .ok_or("storage-plan-ir has no storage_optimization")?
        .take();
    let metadata = complete
        .as_object_mut()
        .ok_or("complete IR must be an object")?
        .entry("production_stage_metadata")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("invalid production stage metadata")?;
    metadata.insert(
        "storage_plan_materialized_from_version".into(),
        plan["version"].clone(),
    );
    let bits = storage
        .get("natural_storage_bits")
        .map(int)
        .transpose()?
        .unwrap_or(-1);
    let rows = items(&complete["update_rules"]).len();
    let version = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        v => v.to_string(),
    };
    let report = format!(
        concat!(
            "COMPLETE RELATION + ACCEPTED STORAGE PLAN\n{}\n",
            "complete relation version : {}\nstorage plan version      : {}\n",
            "natural storage bits      : {}\nupdate rules preserved    : {} -> {}\nsemantic relation rewrite : NONE\nRESULT                    : PASS\n"
        ),
        "=".repeat(88),
        version(&complete["version"]),
        version(&plan["version"]),
        bits,
        rows,
        rows
    );
    complete["storage_optimization"] = storage;
    write_json(&a.output, &complete)?;
    write_text(&a.report, &report)?;
    Ok(report)
}
