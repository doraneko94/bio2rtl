//! Inspect a partial physical IR without requiring module ports or a technology library.
use super::*;
use crate::semantic_json::items;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(crate) enum Inspection {
    Histogram,
    Validate,
    Dump { path: PathBuf },
    Summary { area: Option<Value> },
}

#[derive(Deserialize)]
pub(crate) struct Query {
    ir: Value,
    #[serde(flatten)]
    inspection: Inspection,
}

fn required<'a>(v: &'a Value, field: &str) -> Result<&'a Value, String> {
    v.get(field).ok_or_else(|| format!("key:{field}"))
}

pub(crate) fn inspect(q: Query) -> Result<Value, String> {
    let ir = q.ir;
    if matches!(q.inspection, Inspection::Histogram) {
        let mut histogram = IndexMap::new();
        for cell in items(required(&ir, "cells")?) {
            *histogram
                .entry(
                    required(cell, "type")?
                        .as_str()
                        .ok_or("invalid cell type")?,
                )
                .or_insert(0usize) += 1;
        }
        return Ok(json!(histogram.into_iter().collect::<Vec<_>>()));
    }
    validate_ir(&ir)?;
    match q.inspection {
        Inspection::Summary { area } => {
            let cells: Vec<Cell> =
                serde_json::from_value(ir["cells"].clone()).map_err(|e| e.to_string())?;
            let area = area
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| e.to_string())?;
            crate::physical_mapping::summary(&cells, &ir["assignments"], area.as_ref())
        }
        Inspection::Dump { path } => {
            crate::event_relation::write_json_file(&path, &ir)?;
            Ok(Value::Null)
        }
        _ => Ok(Value::Null),
    }
}

pub(crate) fn validate_ir(ir: &Value) -> Result<(), String> {
    if ir["version"] != "bio2rtl-physical-dhir-v1" {
        return Err("version".into());
    }
    let cells = required(ir, "cells")?;
    let mut names = BTreeSet::new();
    for (i, c) in items(cells).iter().enumerate() {
        let name = required(c, "name")?;
        if !names.insert(name.to_string()) {
            return Err(format!("duplicate:{i}"));
        }
        if !crate::semantic_json::truthy(&c["type"]) || !c["ports"].is_object() {
            return Err(format!("cell:{i}"));
        }
    }
    for (i, a) in items(&ir["assignments"]).iter().enumerate() {
        if !required(a, "lhs")?.as_str().is_some_and(is_net) {
            return Err(format!("lhs:{i}"));
        }
        if !required(a, "rhs")?.as_str().is_some_and(is_rhs) {
            return Err(format!("rhs:{i}"));
        }
    }
    Ok(())
}
