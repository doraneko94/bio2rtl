//! Content-addressed component selection from certificates and the current phase IR.
mod shapes;
use crate::{
    event_relation::ascii_json,
    file_hash::{read_json_hashed, sha256},
    semantic_json::{int, items, truthy},
    xschem::read_json,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
type Result<T> = std::result::Result<T, String>;

pub(crate) fn hash(v: &Value) -> String {
    format!("{:x}", Sha256::digest(ascii_json(v.to_string()).as_bytes()))
}
fn checked<'a>(v: &'a Value, k: &str) -> Result<&'a Value> {
    v.get(k)
        .ok_or_else(|| format!("missing required selector field {k}"))
}
fn fields(v: &Value, keys: &[&str]) -> Result<Value> {
    let mut row = json!({});
    for k in keys {
        row[k] = checked(v, k)?.clone();
    }
    Ok(row)
}
fn cert(root: &Path, n: &str) -> PathBuf {
    root.join("build/generated_certificates")
        .join(format!("{n}.json"))
}
fn phase_path(root: &Path) -> PathBuf {
    root.join("build/semantic/phase40.ir.json")
}
pub(crate) fn event_selector(phase: &Value) -> Result<String> {
    Ok(hash(
        &json!({"kind":"scheduler-event-detector-semantic-shape-v1","shape":shapes::events(phase)?}),
    ))
}
fn control_shape(root: &Path) -> Result<Value> {
    let mut shape = shapes::control(&read_json(&cert(root, "control_factorization"))?)?;
    shape["phase_authority"] = json!(sha256(&phase_path(root)).map_err(|e| e.to_string())?);
    Ok(shape)
}
pub(crate) fn control_selector(root: &Path) -> Result<String> {
    Ok(hash(
        &json!({"kind":"phase-factorized-control-semantic-shape-v1","shape":control_shape(root)?}),
    ))
}
pub(super) fn encoding_plan(root: &Path) -> Result<Value> {
    let p = root.join("technology/control_encoding_plan_cache_v1.json");
    if !p.exists() {
        return Ok(Value::Null);
    }
    let cache: Value = read_json(&p)?;
    let wanted = control_selector(root)?;
    Ok(items(&cache["entries"])
        .iter()
        .find(|r| r["semantic_selector"] == wanted)
        .map_or(Value::Null, |r| r["plan"].clone()))
}

pub(crate) fn components(root: &Path, config: &Path) -> Result<Value> {
    crate::project::load(config)?;
    selectors(root)
}
/// Component keys once the workspace configuration has been validated.
pub(crate) fn selectors(root: &Path) -> Result<Value> {
    let opt = |n: &str| {
        read_json::<Value>(&cert(root, n)).ok().filter(|d| {
            (d["status"].is_null() || d["status"] == "PASS") && !truthy(&d["counterexamples"])
        })
    };
    let pp = root.join("technology/physical_realization_policy.json");
    let policy = if pp.exists() {
        read_json(&pp)?
    } else {
        json!({})
    };
    let mut plan = if cert(root, "control_factorization").exists() {
        encoding_plan(root)?
    } else {
        Value::Null
    };
    if plan.is_null() {
        plan = json!({"version":"missing-control-encoding-plan"})
    }
    let p = phase_path(root);
    if !p.exists() {
        return Ok(json!({}));
    }
    let (phase, authority) = read_json_hashed(&p)?;
    let mut selectors = json!({"event_detectors":{"event_shape":shapes::events(&phase)?,"clock_mode":crate::project::CLOCK_MODE}});
    let mut constants = Vec::new();
    for r in items(&phase["storage_optimization"]["register_storage"]) {
        if r["kind"] == "GPIO" && r["storage_kind"] == "CONST" {
            constants.push(json!({"register":r["register"],"constant_value":r.get("constant_value").map_or(Ok(0),int)?,
                "semantic_width":r.get("semantic_width").map_or(Ok(32),int)?}));
        }
    }
    if !constants.is_empty() {
        constants.sort_by(|a, b| a["register"].as_str().cmp(&b["register"].as_str()));
        selectors["static_quiescent_gpio"] =
            json!({"phase_authority":authority,"constant_gpio":constants});
    }
    let ap = root.join("build/architecture_ir_v16_stage3_seedless.json");
    if ap.exists() {
        shapes::architectural_states(&read_json(&ap)?, &authority, &mut selectors)?;
    }
    if let Some(c) = opt("control_factorization") {
        selectors["phase_factorized_control"] = json!({"control_shape":shapes::control(&c)?,"phase_authority":authority,"physical_encoding_plan":plan});
    }
    let counter = opt("shared_counter");
    if let (Some(c), Some(sync), Some(hold)) = (
        &counter,
        opt("shared_counter_sync_exit"),
        opt("shared_counter_terminal_hold"),
    ) {
        let mut shape = fields(c, &["max_value", "terminal_value", "operation_counts"])?;
        shape["width"] = checked(c, "counter_width")?.clone();
        shape["sync_exit"] = json!({"tx_exit_low_class_phase":sync["tx_exit_low_class_phase"],"operation_counts":sync["operation_counts"]});
        shape["terminal_hold"] = json!({"mismatch_semantic_edges":hold["mismatch_semantic_edges"],"terminal_edge_groups":hold["terminal_edge_groups"],"physical_consequence":hold["physical_consequence"]});
        selectors["shared_counter_and_event_latch"] = json!({"counter_shape":shape,"physical_policy":policy.get("policies").cloned().unwrap_or_else(||json!([])),"control_encoding_plan":plan});
    }
    if let Some(rx) = opt("shift_quotient") {
        let mut shape = fields(
            &rx,
            &[
                "semantic_width",
                "quotient_state_count",
                "synchronizing_depth",
                "all_observations_terminal_qualified",
            ],
        )?;
        shape["transition"] = checked(&rx, "shift_transition")?.clone();
        selectors["shift_observation_quotient"] = json!({"shift_shape":shape});
    }
    let snap = opt("observation_snapshot")
        .map(|s| -> Result<Value> {
            let mut shape = fields(
                &s,
                &[
                    "selector_values",
                    "snapshot_bits",
                    "tx_read_states",
                    "claims",
                ],
            )?;
            shape["loads"] = checked(&s, "load_edges_by_selector")?.clone();
            Ok(shape)
        })
        .transpose()?;
    let storage = opt("storage_relations")
        .as_ref()
        .map(shapes::storage)
        .transpose()?;
    let canonical = opt("canonical_elimination")
        .as_ref()
        .map(shapes::canonical)
        .transpose()?;
    let observation = opt("observation_local_bit_elimination")
        .as_ref()
        .map(shapes::observation);
    if let Some(c) = canonical {
        if let Some(obs) = &observation {
            selectors["recovered_predicate_network"] = json!({"phase_authority":authority,"canonical":c,"observation_local":obs,"control_encoding_plan":plan});
        }
        selectors["direct_protocol_state"] = json!({"phase_authority":authority,"canonical":c});
    }
    if let (Some(snap), Some(stor)) = (snap, storage) {
        selectors["selector_snapshot_gpio_payload"] =
            json!({"phase_authority":authority,"snapshot":snap,"storage":stor});
        if let Some(obs) = observation {
            selectors["observation_tx_selector"] =
                json!({"snapshot":snap,"storage":stor,"observation_local":obs});
        }
    }
    if let (Some(oe), Some(c)) = (opt("oe_recurrence"), counter) {
        selectors["open_drain_oe_recurrence"] = json!({"natural_recurrence":checked(&oe,"natural_recurrence")?,"truth_table":checked(&oe,"truth_table_by_control_state")?,
            "counter_width":checked(&c,"counter_width")?,"control_encoding_plan":plan});
    }
    let mut keys = json!({});
    for (k, v) in selectors.as_object().unwrap() {
        keys[k] = json!(hash(&json!({"component_class":k,"selector":v})))
    }
    Ok(keys)
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Selection {
    EventShape,
    ControlShape,
    EventSelector,
    ControlSelector,
    ControlEncoding,
    ComponentKeys,
}
#[derive(Deserialize)]
pub(crate) struct Query {
    selection: Selection,
    root: PathBuf,
    config: Option<PathBuf>,
}
pub(crate) fn evaluate(query: Query) -> Result<Value> {
    let root = &query.root;
    match query.selection {
        Selection::EventShape => shapes::events(&read_json(&phase_path(root))?),
        Selection::ControlShape => control_shape(root),
        Selection::EventSelector => {
            event_selector(&read_json(&phase_path(root))?).map(Value::String)
        }
        Selection::ControlSelector => control_selector(root).map(Value::String),
        Selection::ControlEncoding => encoding_plan(root),
        Selection::ComponentKeys => {
            components(root, &query.config.ok_or("missing project config")?)
        }
    }
}
