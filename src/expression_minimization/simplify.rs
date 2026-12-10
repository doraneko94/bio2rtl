//! Fixed point simplification of RV32 expressions using recovered register widths and value domains.
use super::*;
use crate::event_dependencies::{constant, word};
use crate::semantic_json::{int, items, name};
const ALL: u32 = u32::MAX;
fn value(x: u32) -> Value {
    json!(["CONST", x])
}
fn bits(n: u32) -> u32 {
    if n >= 32 { ALL } else { (1 << n) - 1 }
}
fn op(n: &str, a: &Value, b: &Value) -> Value {
    json!(["OP", n, [a, b]])
}
fn operands<'a>(e: &'a Value, n: &str) -> Option<(&'a Value, &'a Value)> {
    if e[0] != "OP" || e[1] != n {
        return None;
    }
    let [a, b] = items(&e[2]) else { return None };
    Some((a, b))
}
pub(super) struct Domains {
    widths: Map<String, u32>,
    pub values: Map<String, Vec<u32>>,
}
impl Domains {
    pub fn read(ir: &Value, proof: bool) -> Result<Self> {
        let mut widths: Map<String, u32> = Map::new();
        let mut values = Map::new();
        for r in items(&ir["architectural_registers"]) {
            widths.insert(
                name(&r["id"])?.into(),
                u32::try_from(int(&r["width"])?).map_err(|e| e.to_string())?,
            );
        }
        for r in items(&ir["storage_optimization"]["register_storage"]) {
            let mut vs = &r["reachable_values_upper_bound"];
            if vs.is_null() {
                vs = &r["reachable_values"];
            }
            if !vs.is_null() {
                let domain = crate::semantic_json::array(vs)?
                    .iter()
                    .map(word)
                    .collect::<Result<Set<_>>>()?;
                values.insert(name(&r["register"])?.into(), domain.into_iter().collect());
            }
        }
        for (rid, &w) in &widths {
            if !values.contains_key(rid) {
                if w <= 12 {
                    values.insert(rid.clone(), (0..1 << w).collect());
                } else if proof {
                    return Err(format!("no finite proof domain for {rid} width={w}"));
                }
            }
        }
        Ok(Self { widths, values })
    }
    fn width(&self, reg: &Value) -> u32 {
        reg[1]
            .as_str()
            .and_then(|id| self.widths.get(id))
            .copied()
            .unwrap_or(32)
    }
    fn may_one(&self, e: &Value) -> Result<u32> {
        let v = match e[0].as_str() {
            Some("CONST") => word(&e[1])?,
            Some("REG") => self
                .values
                .get(name(&e[1])?)
                .map(|vs| vs.iter().fold(0, |a, &v| a | v))
                .unwrap_or_else(|| bits(self.width(e))),
            Some("SCHED_REG" | "EQ_CONST" | "EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT") => 1,
            Some("BIT_VALUE") => self.may_one(&e[1])?.checked_shr(index(&e[2])?).unwrap_or(0) & 1,
            Some("OP") => {
                let [a, b] = items(&e[2]) else { return Ok(ALL) };
                let ma = self.may_one(a)?;
                let mb = self.may_one(b)?;
                match (e[1].as_str(), constant(b)?) {
                    (Some("AND"), _) => ma & mb,
                    (Some("OR" | "XOR"), _) => ma | mb,
                    (Some("SHL"), Some(v)) => ma.wrapping_shl(v),
                    (Some("SHR"), Some(v)) => ma.wrapping_shr(v),
                    _ => ALL,
                }
            }
            _ => ALL,
        };
        Ok(v)
    }
    pub fn simplify(&self, e: &Value) -> Result<Value> {
        let mut cur = e.clone();
        for _ in 0..64 {
            let next = self.step(&cur)?;
            if cur == next {
                return Ok(next);
            }
            cur = next;
        }
        Err(format!(
            "Dedicated expression simplification did not converge: {e}"
        ))
    }
    fn step(&self, e: &Value) -> Result<Value> {
        match e[0].as_str() {
            Some("BIT_VALUE") => self.bit(&self.simplify(&e[1])?, index(&e[2])?),
            Some("EQ_CONST") => Ok(json!(["EQ", e[1], ["CONST", int(&e[2])?]])),
            Some("OP") => {
                let n = name(&e[1])?;
                let args = crate::semantic_json::array(&e[2])?
                    .iter()
                    .map(|e| self.simplify(e))
                    .collect::<Result<Vec<_>>>()?;
                if let [a, b] = args.as_slice() {
                    self.arithmetic(n, a, b)
                } else {
                    Ok(json!(["OP", n, args]))
                }
            }
            Some(t @ ("EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT")) => {
                self.compare(t, &self.simplify(&e[1])?, &self.simplify(&e[2])?)
            }
            _ => Ok(e.clone()),
        }
    }
    fn bit(&self, a: &Value, k: u32) -> Result<Value> {
        if let Some(c) = constant(a)? {
            return Ok(value(c.checked_shr(k).unwrap_or(0) & 1));
        }
        if a[0] == "REG" && k >= self.width(a) {
            return Ok(value(0));
        }
        if a[0] == "BIT_VALUE" {
            return Ok(if k == 0 { a.clone() } else { value(0) });
        }
        if a[0] == "OP" {
            let [x, y] = items(&a[2]) else {
                return Err("invalid binary OP in BIT_VALUE".into());
            };
            let operator = name(&a[1])?;
            if matches!(operator, "AND" | "OR" | "XOR") {
                return Ok(op(
                    operator,
                    &json!(["BIT_VALUE", x, k]),
                    &json!(["BIT_VALUE", y, k]),
                ));
            }
            if let Some(shift) = constant(y)?.map(|v| v & 31) {
                if operator == "SHL" {
                    return Ok(if k < shift {
                        value(0)
                    } else {
                        json!(["BIT_VALUE", x, k - shift])
                    });
                }
                if operator == "SHR" {
                    return Ok(if u64::from(k) + u64::from(shift) >= 32 {
                        value(0)
                    } else {
                        json!(["BIT_VALUE", x, k + shift])
                    });
                }
            }
        }
        Ok(json!(["BIT_VALUE", a, k]))
    }
    fn arithmetic<'a>(&self, n: &str, mut a: &'a Value, mut b: &'a Value) -> Result<Value> {
        let (mut ca, mut cb) = (constant(a)?, constant(b)?);
        if let (Some(x), Some(y)) = (ca, cb) {
            let z = match n {
                "AND" => x & y,
                "OR" => x | y,
                "XOR" => x ^ y,
                "ADD" => x.wrapping_add(y),
                "SUB" => x.wrapping_sub(y),
                "SHL" => x.wrapping_shl(y),
                "SHR" => x.wrapping_shr(y),
                _ => return Ok(op(n, a, b)),
            };
            return Ok(value(z));
        }
        if matches!(n, "AND" | "OR") && ca.is_some() {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut ca, &mut cb);
        }
        if matches!(n, "OR" | "XOR" | "ADD") && ca == Some(0) {
            return Ok(b.clone());
        }
        if matches!(n, "OR" | "XOR" | "ADD" | "SUB") && cb == Some(0) {
            return Ok(a.clone());
        }
        if n == "ADD" && (ca == Some(ALL) || cb == Some(ALL)) {
            return Ok(op("SUB", if ca == Some(ALL) { b } else { a }, &value(1)));
        }
        if let Some(c) = cb {
            match n {
                "AND" => return self.mask(a, c, b),
                "OR" => {
                    if let Some((x, y)) = operands(a, "OR")
                        && let Some(inner) = constant(y)?
                    {
                        return Ok(op(n, x, &value(inner | c)));
                    }
                }
                "SHL" | "SHR" => {
                    let shift = c & 31;
                    if shift == 0 {
                        return Ok(a.clone());
                    }
                    if n == "SHR" {
                        if let Some((x, y)) = operands(a, "AND")
                            && constant(y)? == Some(1 << shift)
                        {
                            return Ok(json!(["BIT_VALUE", x, shift]));
                        }
                        if let Some((x, y)) = operands(a, "SHL")
                            && let Some(left) = constant(y)?.map(|v| v & 31)
                            && shift >= left
                        {
                            return Ok(op(
                                "AND",
                                &op("SHR", x, &value(shift - left)),
                                &value(bits(32 - shift)),
                            ));
                        }
                    }
                    return Ok(op(n, a, &value(shift)));
                }
                _ => (),
            }
        }
        Ok(op(n, a, b))
    }
    fn mask(&self, a: &Value, mask: u32, b: &Value) -> Result<Value> {
        if mask == 0 {
            return Ok(value(0));
        }
        if mask == ALL || a[0] == "REG" && (bits(self.width(a)) & !mask) == 0 {
            return Ok(a.clone());
        }
        if mask == 1 {
            return Ok(json!(["BIT_VALUE", a, 0]));
        }
        if a[0] == "BIT_VALUE" {
            return Ok(if mask & 1 != 0 { a.clone() } else { value(0) });
        }
        if let Some((x, y)) = operands(a, "AND")
            && let Some(inner) = constant(y)?
        {
            return Ok(op("AND", x, &value(inner & mask)));
        }
        if mask & mask.wrapping_add(1) == 0 {
            let width = mask.count_ones();
            if width <= 8
                && let Some((x, y)) = operands(a, "OR")
            {
                return Ok(op(
                    "OR",
                    &op("AND", x, &value(mask)),
                    &op("AND", y, &value(mask)),
                ));
            }
            if let Some((x, y)) = operands(a, "SHL")
                && let Some(shift) = constant(y)?.map(|i| i & 31)
            {
                return Ok(if shift >= width {
                    value(0)
                } else {
                    op(
                        "SHL",
                        &op("AND", x, &value(bits(width - shift))),
                        &value(shift),
                    )
                });
            }
        }
        Ok(op("AND", a, b))
    }
    fn compare(&self, mut n: &str, a: &Value, b: &Value) -> Result<Value> {
        let ca = constant(a)?;
        let cb = constant(b)?;
        if let (Some(x), Some(y)) = (ca, cb) {
            let yes = match n {
                "EQ" => x == y,
                "NE" => x != y,
                "ULT" => x < y,
                "UGE" => x >= y,
                "SLT" => (x as i32) < (y as i32),
                _ => (x as i32) >= (y as i32),
            };
            return Ok(value(yes.into()));
        }
        if n == "EQ"
            && let Some((x, y)) = operands(a, "ADD")
            && x[0] == "REG"
            && constant(y)? == Some(1)
            && let Some(c) = cb
            && (1..=1 << self.width(x).min(31)).contains(&c)
        {
            return Ok(json!(["EQ", x, value(c - 1)]));
        }
        if matches!(n, "SLT" | "NOT_SLT") && (self.may_one(a)? | self.may_one(b)?) >> 31 == 0 {
            n = if n == "SLT" { "ULT" } else { "UGE" };
        }
        if n == "ULT" {
            for (threshold, x, y) in [
                (cb.map(u64::from), a, 0),
                (ca.map(|i| u64::from(i) + 1), b, 1),
            ] {
                if let Some(t) = threshold
                    && t.is_power_of_two()
                {
                    let k = t.trailing_zeros();
                    if self.may_one(x)? & !bits(k + 1) == 0 {
                        return Ok(json!(["EQ", ["BIT_VALUE", x, k], value(y)]));
                    }
                }
            }
        }
        if n == "EQ"
            && let Some((x, y)) = operands(a, "SHL")
            && let (Some(shift), Some(c)) = (constant(y)?.map(|i| i & 31), cb)
            && shift != 0
            && self.may_one(x)? >> (32 - shift) == 0
        {
            return Ok(if c & bits(shift) != 0 {
                value(0)
            } else {
                json!(["EQ", x, value(c >> shift)])
            });
        }
        Ok(json!([n, a, b]))
    }
}
fn index(v: &Value) -> Result<u32> {
    u32::try_from(int(v)?).map_err(|e| e.to_string())
}
pub(super) fn nodes(v: &Value) -> usize {
    if items(v).is_empty() {
        return 0;
    }
    1 + match v[0].as_str() {
        Some("OP") => items(&v[2]).iter().map(nodes).sum(),
        Some("BIT_VALUE" | "EQ_CONST") => nodes(&v[1]),
        Some("EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT") => nodes(&v[1]) + nodes(&v[2]),
        _ => 0,
    }
}
