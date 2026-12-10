//! Common readers for the serialized semantic IR and its proof tables.
use serde_json::Value;
use std::collections::BTreeSet as Set;
type Check<T> = Result<T, String>;
pub(crate) fn array(v: &Value) -> Check<&[Value]> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "expected an array".into())
}
pub(crate) fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
pub(crate) fn name(v: &Value) -> Check<&str> {
    v.as_str()
        .ok_or_else(|| format!("expected string, got {v}"))
}
pub(crate) fn int(v: &Value) -> Check<i64> {
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .or_else(|| v.as_bool().map(i64::from))
        .ok_or_else(|| format!("expected integer, got {v}"))
}
pub(crate) fn wide_int(value: &Value) -> Check<num_bigint::BigInt> {
    match value {
        Value::Bool(b) => Ok(num_bigint::BigInt::from(*b)),
        Value::String(s) => s.parse(),
        _ => value.to_string().parse(),
    }
    .map_err(|e: num_bigint::ParseBigIntError| e.to_string())
}

pub(crate) fn constant(v: &Value) -> Option<i64> {
    (v[0] == "CONST").then(|| int(&v[1]).ok()).flatten()
}
pub(crate) fn names(v: &Value) -> Check<Vec<String>> {
    array(v)?.iter().map(|x| Ok(name(x)?.to_owned())).collect()
}
pub(crate) fn ints(v: &Value) -> Check<Vec<i64>> {
    array(v)?.iter().map(int).collect()
}
pub(crate) fn refs(v: &Value, out: &mut Set<String>) {
    match v {
        Value::Array(a) if a.first().and_then(Value::as_str) == Some("REG") && a.len() > 1 => {
            if let Some(s) = a[1].as_str() {
                out.insert(s.into());
            }
        }
        Value::Array(a) => a.iter().for_each(|e| refs(e, out)),
        Value::Object(d) => d.values().for_each(|e| refs(e, out)),
        _ => {}
    }
}

pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64() != Some(0.0),
        Value::String(v) => !v.is_empty(),
        Value::Array(v) => !v.is_empty(),
        Value::Object(v) => !v.is_empty(),
    }
}
