//! Accumulate standard-cell areas in mapping order.
use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};
use serde_json::{Number, Value};
use std::collections::BTreeMap;

pub(crate) fn total<'a>(
    kinds: impl Iterator<Item = &'a str>,
    table: &BTreeMap<String, f64>,
) -> Result<f64, String> {
    let costs = kinds.map(|kind| {
        table
            .get(kind)
            .copied()
            .ok_or_else(|| format!("missing area for {kind}"))
    });
    accumulate(0., costs, false)
}

fn accumulate<E>(
    mut total: f64,
    costs: impl Iterator<Item = Result<f64, E>>,
    compensated: bool,
) -> Result<f64, E> {
    let mut correction = 0.;
    for cost in costs {
        let value = cost?;
        let next = total + value;
        if compensated {
            correction += if total.abs() >= value.abs() {
                (total - next) + value
            } else {
                (value - next) + total
            };
        }
        total = next;
    }
    if correction.is_finite() && correction != 0. {
        total += correction;
    }
    Ok(total)
}

// The object API accepts integer costs and uses the caller's Python float-sum convention.
// A null result delegates nonfinite arithmetic and its language-specific exceptions to the caller.
pub(crate) fn object_total(costs: &[Number], compensated: bool) -> Value {
    let mut integers = BigInt::zero();
    let mut costs = costs.iter().peekable();
    while let Some(cost) = costs.next_if(|c| !c.is_f64()) {
        let Ok(value) = cost.to_string().parse::<BigInt>() else {
            return Value::Null;
        };
        integers += value;
    }
    if costs.peek().is_none() {
        return Value::Number(integers.to_string().parse().expect("valid decimal integer"));
    }
    let total = integers
        .to_f64()
        .and_then(|start| accumulate(start, costs.map(|c| c.as_f64().ok_or(())), compensated).ok());
    total
        .and_then(Number::from_f64)
        .map_or(Value::Null, Value::Number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn object_costs_preserve_integer_precision_and_float_summation_order() {
        let small: Vec<Number> = serde_json::from_str("[1e16,1.0,-1e16]").unwrap();
        assert_eq!(object_total(&small, false), json!(0.0));
        assert_eq!(object_total(&small, true), json!(1.0));
        let big: Vec<Number> = serde_json::from_str("[123456789012345678901234567890,10]").unwrap();
        assert_eq!(
            object_total(&big, false).to_string(),
            "123456789012345678901234567900"
        );
        assert_eq!(object_total(&[], true), json!(0));
    }
}
