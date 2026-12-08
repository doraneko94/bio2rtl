//! Independent DFF contracts derived from guarded updates or reachable legal-product rows.
mod abstract_cube;
mod legal;
mod proof;
use super::{Context, Result, predicates};
use crate::semantic_json::{int, ints, items, name, names, truthy};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(super) enum Query {
    Abstract {
        phase: Value,
        entry: Value,
        reset: String,
    },
    Files {
        phase: std::path::PathBuf,
        architecture: std::path::PathBuf,
    },
    Legal {
        entry: Value,
        plan: Value,
        reset: String,
        split: bool,
        context: Option<Vec<String>>,
    },
    Prove {
        contract: Value,
        plan: Value,
    },
}

pub(super) fn evaluate(ctx: &Context, query: Query) -> Result<Value> {
    match query {
        Query::Abstract {
            phase,
            entry,
            reset,
        } => abstract_cube::derive(&phase, &entry, &reset),
        Query::Files {
            phase,
            architecture,
        } => {
            let p: Value = crate::xschem::read_json(&phase)?;
            let a: Value = crate::xschem::read_json(&architecture)?;
            items(&a["physical_state"])
                .iter()
                .filter(|e| e["proof"] == "phase_ir_natural_storage")
                .map(|entry| abstract_cube::derive(&p, entry, "proto_reset"))
                .collect()
        }
        Query::Legal {
            entry,
            plan,
            reset,
            split,
            context,
        } => legal::derive(ctx, &entry, &plan, &reset, split, context),
        Query::Prove { contract, plan } => proof::prove(ctx, &contract, &plan),
    }
}
fn semantic_bits(entry: &Value) -> Result<Vec<i64>> {
    match entry.get("semantic_bits") {
        Some(bits) => ints(bits),
        None => Ok((0..int(&entry["bits"])?).collect()),
    }
}
fn storage<'a>(phase: &'a Value, reg: &str) -> Result<&'a Value> {
    items(&phase["storage_optimization"]["register_storage"])
        .iter()
        .find(|row| row["register"] == reg)
        .ok_or_else(|| format!("missing storage row {reg}"))
}
fn domain(phase: &Value, reg: &str, bits: &[i64], entry: &Value) -> Result<Value> {
    if truthy(&entry["natural_update_domain"]) {
        Ok(entry["natural_update_domain"].clone())
    } else {
        crate::architecture::inventory::domain(phase, reg, storage(phase, reg)?, Some(bits))
    }
}
fn dff(q: &str, bit: i64, d: Value, clock: &str, reset: &str) -> Value {
    json!({"q":q,"qb":format!("{q}_n"),"d_expr":d,"clock":clock,"reset":reset,"cell":"DFFR","semantic_bit":bit})
}
fn pins(q: &[String]) -> Vec<String> {
    q.iter()
        .cloned()
        .chain(q.iter().map(|n| format!("{n}_n")))
        .collect()
}
