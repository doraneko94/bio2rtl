//! Group a complete Dedicated Event relation and specialize it on a known control state.
use crate::event_expr::Registers;
use crate::semantic_json::{array, items, name};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(crate) struct Transition<'a> {
    pub event: &'a str,
    pub id: &'a str,
    pub guard: &'a [Value],
    outcomes: BTreeMap<&'a str, &'a Value>,
}

impl Transition<'_> {
    pub fn outcome(&self, reg: &str) -> Result<&Value, String> {
        self.outcomes
            .get(reg)
            .copied()
            .ok_or_else(|| format!("transition {} lacks outcome for {reg}", self.id))
    }
}

pub(crate) fn transitions(ir: &Value) -> Result<Vec<Transition<'_>>, String> {
    let mut groups = BTreeMap::new();
    for row in array(&ir["update_rules"])? {
        let [id] = items(&row["source_transition_ids"]) else {
            return Err("complete relation row must have exactly one transition id".into());
        };
        let key = (name(&row["event_class"])?, name(id)?);
        groups.entry(key).or_insert_with(Vec::new).push(row);
    }
    let count = array(&ir["architectural_registers"])?.len();
    let mut result = Vec::new();
    for ((event, id), rows) in groups {
        if rows.len() != count {
            return Err(format!(
                "transition {id} has {} rows, expected {count}",
                rows.len()
            ));
        }
        let guard = items(&rows[0]["enable"]);
        let mut outcomes = BTreeMap::new();
        for row in rows {
            if items(&row["enable"]) != guard {
                return Err(format!("transition {id} has inconsistent guards"));
            }
            outcomes.insert(name(&row["target"])?, &row["outcome"]);
        }
        result.push(Transition {
            event,
            id,
            guard,
            outcomes,
        });
    }
    Ok(result)
}

pub(crate) fn substitute(expr: &Value, known: &Registers) -> Value {
    match expr {
        Value::Array(xs) => {
            if xs.first().and_then(Value::as_str) == Some("REG")
                && let Some(value) = xs.get(1).and_then(Value::as_str).and_then(|n| known.get(n))
            {
                return json!(["CONST", value]);
            }
            Value::Array(xs.iter().map(|v| substitute(v, known)).collect())
        }
        Value::Object(d) => Value::Object(
            d.iter()
                .map(|(k, v)| (k.clone(), substitute(v, known)))
                .collect(),
        ),
        _ => expr.clone(),
    }
}

pub(crate) fn has_source(expr: &Value) -> bool {
    match expr {
        Value::Array(xs) => {
            matches!(
                xs.first().and_then(Value::as_str),
                Some("REG" | "SCHED_REG" | "GPIO_INPUT")
            ) || xs.iter().any(has_source)
        }
        Value::Object(d) => d.values().any(has_source),
        _ => false,
    }
}

pub(crate) fn write_text(path: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    crate::xschem::write_file(path, text)
}

// Proof manifests hash the Python-compatible JSON bytes, including ASCII escaping.
pub(crate) fn ascii_json(mut json: String) -> String {
    use std::fmt::Write;
    if json.bytes().any(|b| b >= 127) {
        let mut escaped = String::new();
        for c in json.chars() {
            if c < '\u{7f}' {
                escaped.push(c);
            } else {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    write!(escaped, "\\u{unit:04x}").unwrap();
                }
            }
        }
        json = escaped;
    }
    json
}

pub(crate) fn write_json<T: serde::Serialize>(
    path: &std::path::Path,
    value: &T,
) -> Result<(), String> {
    write_text(path, &json_text(value)?)
}

pub(crate) fn write_json_file<T: serde::Serialize>(
    path: &std::path::Path,
    value: &T,
) -> Result<(), String> {
    std::fs::write(path, json_text(value)?).map_err(|e| crate::file_hash::input_error(path, &e))
}

fn json_text<T: serde::Serialize>(value: &T) -> Result<String, String> {
    let mut text = ascii_json(serde_json::to_string_pretty(value).map_err(|e| e.to_string())?);
    text.push('\n');
    Ok(text)
}

/// Render a register or event identifier in the legacy plain-text proof reports.
pub(crate) fn quoted_name(name: &str) -> String {
    use std::fmt::Write;
    let quote = if name.contains('\'') && !name.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::from(quote);
    for c in name.chars() {
        match c {
            c if c == quote || c == '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() && u32::from(c) <= 255 => {
                write!(out, "\\x{:02x}", u32::from(c)).unwrap()
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}
