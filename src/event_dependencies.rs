//! Bit-precise GPIO_INPUT dependencies in the dedicated-event expression language.
use num_bigint::BigInt;
use num_traits::ToPrimitive;
use serde_json::Value;
use std::collections::BTreeSet;

pub(crate) fn word(v: &Value) -> Result<u32, String> {
    if let Some(n) = v.as_u64() {
        return Ok(n as u32);
    }
    if let Some(n) = v.as_i64() {
        return Ok(n as u32);
    }
    if let Some(b) = v.as_bool() {
        return Ok(u32::from(b));
    }
    let number = v
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string());
    let n = number
        .parse::<BigInt>()
        .map_err(|_| format!("invalid integer {v}"))?;
    Ok((n & BigInt::from(u32::MAX))
        .to_u32()
        .expect("masked to 32 bits"))
}

pub(crate) fn constant(expr: &Value) -> Result<Option<u32>, String> {
    if expr.get(0).and_then(Value::as_str) == Some("CONST")
        && let Some(value) = expr.get(1)
    {
        return Ok(Some(word(value)?));
    }
    Ok(None)
}

fn contains_gpio(expr: &Value) -> bool {
    match expr {
        Value::Array(a) => {
            a.first().is_some_and(|t| t == "GPIO_INPUT") || a.iter().skip(1).any(contains_gpio)
        }
        Value::Object(m) => m.values().any(contains_gpio),
        _ => false,
    }
}

fn visit(expr: &Value, demand: &BTreeSet<i64>, all: &BTreeSet<i64>) -> Result<u32, String> {
    let Some((tag, rest)) = expr.as_array().and_then(|a| a.split_first()) else {
        return Ok(0);
    };
    let arg = |i: usize| {
        rest.get(i)
            .ok_or_else(|| format!("missing operand in {expr}"))
    };
    match tag.as_str() {
        Some("GPIO_INPUT") => Ok(demand.range(0..32).fold(0, |mask, b| mask | 1u32 << b)),
        Some("CONST" | "REG" | "SCHED_REG") => Ok(0),
        Some("BIT_VALUE") => {
            let b = arg(1)?;
            let index = b
                .as_i64()
                .or_else(|| b.as_str().and_then(|s| s.parse().ok()))
                .ok_or_else(|| format!("invalid bit index {b}"))?;
            visit(arg(0)?, &BTreeSet::from([index]), all)
        }
        Some("EQ_CONST") => visit(arg(0)?, all, all),
        Some("EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT") => {
            Ok(visit(arg(0)?, all, all)? | visit(arg(1)?, all, all)?)
        }
        Some("OP") => {
            let op = arg(0)?.as_str();
            let args = arg(1)?.as_array().ok_or("OP requires an operand list")?;
            if let [a, b] = args.as_slice() {
                if let Some("SHL" | "SHR") = op
                    && let Some(k) = constant(b)?
                {
                    let k = i64::from(k & 31);
                    let bits = demand
                        .iter()
                        .filter_map(|i| {
                            if op == Some("SHR") {
                                i.checked_add(k).filter(|j| *j < 32)
                            } else {
                                i.checked_sub(k).filter(|j| *j >= 0)
                            }
                        })
                        .collect();
                    return visit(a, &bits, all);
                }
                if let Some("AND" | "OR" | "XOR") = op {
                    let source = if let Some(n) = constant(b)? {
                        Some((a, n))
                    } else {
                        constant(a)?.map(|n| (b, n))
                    };
                    if let Some((value, mask)) = source {
                        if op == Some("XOR") {
                            return visit(value, demand, all);
                        }
                        if demand.first().is_some_and(|b| *b < 0) {
                            return Err("negative bit index for mask".into());
                        }
                        let bits = demand
                            .iter()
                            .copied()
                            .filter(|i| {
                                let one = *i < 32 && mask >> i & 1 != 0;
                                one == (op == Some("AND"))
                            })
                            .collect();
                        return visit(value, &bits, all);
                    }
                }
            }
            args.iter()
                .filter(|v| contains_gpio(v))
                .try_fold(0, |m, v| Ok(m | visit(v, all, all)?))
        }
        _ => rest
            .iter()
            .try_fold(0, |m, v| Ok(m | visit(v, demand, all)?)),
    }
}

pub fn gpio(expr: &Value, demand: u32) -> Result<u32, String> {
    let all = (0..32).collect();
    if demand == u32::MAX {
        return visit(expr, &all, &all);
    }
    let bits = (0..32).filter(|i| demand >> i & 1 != 0).collect();
    visit(expr, &bits, &all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn traces_masked_shift_but_accounts_for_carries() {
        let a = json!(["GPIO_INPUT"]);
        let shift = json!(["OP", "SHR", [a, ["CONST", 35]]]);
        assert_eq!(
            gpio(&json!(["BIT_VALUE", shift, 2]), u32::MAX).unwrap(),
            1 << 5
        );
        assert_eq!(
            gpio(&json!(["OP", "OR", [["CONST", -3], a]]), u32::MAX).unwrap(),
            2
        );
        assert_eq!(
            gpio(&json!(["OP", "ADD", [a, ["CONST", 1]]]), 1).unwrap(),
            u32::MAX
        );
        assert_eq!(word(&json!("-18446744073709551617")).unwrap(), u32::MAX);
    }
}
