//! Normalize proven behavior before selecting a technology-specific implementation.
use super::{Result, Value, checked, fields};
use crate::semantic_json::{int, items, truthy};
use serde_json::json;

fn string(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| crate::semantic_literal::repr(v))
}

pub(super) fn events(phase: &Value) -> Result<Value> {
    let mut det = Vec::new();
    for d in items(&phase["scheduler_detectors"]) {
        let mut qualifiers = Vec::new();
        for q in items(&d["qualifiers"]) {
            qualifiers.push(json!({"source":string(&q["source"]),"bit":q["bit"],"level":q.get("level").map_or(Ok(0),int)?}));
        }
        qualifiers.sort_by_key(|q| (string(&q["source"]), q["bit"].as_i64(), q["level"].as_i64()));
        det.push(json!({"event_id":string(&d["event_id"]),"kind":string(&d["kind"]),"edge":d["edge"],"input_bit":d["input_bit"],
                         "qualifiers":qualifiers,"phase_before":d["phase_before"],"phase_after":d["phase_after"]}));
    }
    det.sort_by_key(|d| {
        (
            string(&d["kind"]),
            string(&d["input_bit"]),
            string(&d["edge"]),
            string(&d["event_id"]),
        )
    });
    Ok(json!({"scheduler_detectors":det}))
}

pub(super) fn control(c: &Value) -> Result<Value> {
    let rows = crate::semantic_json::array(checked(c, "state_rows")?)?
        .iter()
        .map(|r| fields(r, &["state", "rise_code", "fall_code", "reachable_phases"]))
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"total_ff_bits":checked(c,"total_ff_bits")?,"rise_bits":checked(c,"rise_clocked_bits")?,
        "fall_bits":checked(c,"fall_clocked_bits")?,"reset_code":checked(c,"reset_code")?,"encoded_states":rows}),
    )
}

pub(super) fn storage(c: &Value) -> Result<Value> {
    let g = checked(c, "gpio_mirror_fusion")?;
    let mut rel = Vec::new();
    for s in items(&g["relations"]) {
        let s = crate::semantic_json::name(s)?;
        rel.push(s.contains("= ~") || s.contains("=~"));
    }
    rel.sort();
    let relations = rel
        .into_iter()
        .map(|v| json!({"inverted":v}))
        .collect::<Vec<_>>();
    Ok(
        json!({"relation_polarities":relations,"payload_width":items(&g["payload_bits"]).len(),"unique_solution":truthy(&g["unique_solution"]),"commit_event":g["commit_event"]}),
    )
}

pub(super) fn canonical(c: &Value) -> Result<Value> {
    let result = checked(c, "result")?;
    let f = &result["formula"];
    let mut atoms = Vec::new();
    for side in ["left", "right"] {
        if f.get(side).is_none_or(Value::is_object) {
            atoms.push(json!({"kind":f[side]["kind"],"value":f[side]["value"]}));
        }
    }
    atoms.sort_by_key(|x| (string(&x["kind"]), string(&x["value"])));
    Ok(json!({"classification":result["classification"],"formula_kind":f["kind"],"atoms":atoms}))
}

pub(super) fn observation(c: &Value) -> Value {
    let mut out = Vec::new();
    for r in items(&c["results"]) {
        let mut row =
            json!({"semantic_bit":r["semantic_bit"],"classification":r["classification"]});
        if let Some(f) = r.get("formula") {
            row["formula_shape"] = json!({"kind":f["kind"],"value":f["atom"]["value"]});
        }
        out.push(row);
    }
    out.sort_by_key(|r| (r["semantic_bit"].as_i64(), string(&r["classification"])));
    json!(out)
}

pub(super) fn architectural_states(
    arch: &Value,
    phase_hash: &str,
    selectors: &mut Value,
) -> Result<()> {
    for (collection, key, group) in [
        ("physical_state", "natural_event_state", "states"),
        ("non_dff_state", "natural_async_latch", "latches"),
    ] {
        let mut rows = Vec::new();
        for r in items(&arch[collection]) {
            let mut entry = json!({"semantic_source":r["semantic_source"]});
            match (collection, r["proof"].as_str()) {
                ("physical_state", Some("phase_ir_natural_storage"))
                    if r["clock_domain"] == "EVENT_ONLY" =>
                {
                    entry["bits"] = json!(r.get("bits").map_or(Ok(0), int)?);
                    let mut events = items(&r["natural_update_domain"]["active_event_classes"])
                        .iter()
                        .map(string)
                        .collect::<Vec<_>>();
                    events.sort();
                    entry["active_event_classes"] = json!(events);
                }
                (
                    "non_dff_state",
                    Some(
                        "phase_ir_detector_free_async_recurrence"
                        | "phase_ir_event_free_hidden_state_exact_quotient",
                    ),
                ) => {
                    entry["async_recurrence"] = r["async_recurrence"].clone();
                }
                _ => continue,
            }
            let bits = items(&r["semantic_bits"])
                .iter()
                .map(int)
                .collect::<Result<Vec<_>>>()?;
            entry["semantic_bits"] = json!(bits);
            rows.push(((string(&r["semantic_source"]), bits), entry));
        }
        if !rows.is_empty() {
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            selectors[key] = json!({"phase_authority":phase_hash,group:rows.into_iter().map(|(_,v)|v).collect::<Vec<_>>()});
        }
    }
    Ok(())
}
