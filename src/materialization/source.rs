//! Recover architectural outcomes and guard literals directly from the original FSE transition rows.
use super::{Map, Result, Value, items, name, truthy};
use crate::event_dependencies::word;
use crate::event_expr::{Expression, Registers};
use crate::semantic_literal;
use serde_json::json;

pub(super) struct Layout<'a> {
    pub arch: Map<&'a str, &'a str>,
    pub scheduler: Map<&'a str, &'a str>,
    pub data: &'a str,
    pub direction: &'a str,
    pub mask: u32,
}
impl<'a> Layout<'a> {
    pub fn read(ir: &'a Value) -> Result<Self> {
        let mut arch = Map::new();
        let mut gpio = Map::new();
        let mut scheduler = Map::new();
        for r in items(&ir["architectural_registers"]) {
            let src = name(&r["provenance"])?;
            let id = name(&r["id"])?;
            if arch.insert(src, id).is_some() {
                return Err(format!("duplicate architectural provenance {src}"));
            }
            if r["kind"] == "GPIO" {
                gpio.insert(src, id);
            }
        }
        for r in items(&ir["scheduler_owned_sources"]) {
            let src = name(&r["source"])?;
            if arch.contains_key(src) || scheduler.insert(src, name(&r["id"])?).is_some() {
                return Err(format!("duplicate or overlapping scheduler source {src}"));
            }
        }
        Ok(Self {
            arch,
            scheduler,
            data: *gpio.get("gpio_data").ok_or("missing GPIO data register")?,
            direction: *gpio
                .get("gpio_direction")
                .ok_or("missing GPIO direction register")?,
            mask: word(&ir["startup"]["gpio_mask_constant"])?,
        })
    }
    pub fn convert(&self, e: &Value) -> Result<Value> {
        let tag = name(&e[0])?;
        Ok(match tag {
            "CONST" => json!(["CONST", crate::semantic_json::int(&e[1])?]),
            "STATE" | "HW_STATE" => {
                let src = name(&e[1])?;
                if let Some(id) = self.arch.get(src) {
                    json!(["REG", id])
                } else if let Some(id) = self.scheduler.get(src) {
                    json!(["SCHED_REG", id])
                } else {
                    return Err(format!("unmapped state provenance {src}"));
                }
            }
            "GPIO_SAMPLE" | "GPIO_VALUE" => json!(["GPIO_INPUT"]),
            "OP" => {
                let [a, b] = items(&e[2]) else {
                    return Err(format!("expected two operands in {e}"));
                };
                let op = name(&e[1])?;
                if !matches!(
                    op,
                    "OR" | "AND" | "ADD" | "SUB" | "XOR" | "ULT" | "SHL" | "SHR"
                ) {
                    return Err(format!("unsupported FSE operation {op}"));
                }
                simplify(op, self.convert(a)?, self.convert(b)?)?
            }
            "EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT" => {
                json!([tag, self.convert(&e[1])?, self.convert(&e[2])?])
            }
            _ => return Err(format!("unsupported FSE expression {e}")),
        })
    }
    pub fn constraints(&self, tr: &Value) -> Result<Vec<(Value, bool)>> {
        items(&tr["constraints"])
            .iter()
            .map(|c| {
                Ok((
                    self.convert(&semantic_literal::read(name(&c["predicate"])?)?)?,
                    truthy(&c["polarity"]),
                ))
            })
            .collect()
    }
    pub fn outcomes(&self, tr: &Value) -> Result<Map<String, Value>> {
        let mut out = Map::new();
        for key in ["physical_outcome", "semantic_outcome"] {
            for r in items(&tr[key]) {
                let src = name(&r["state"])?;
                if self.scheduler.contains_key(src) {
                    continue;
                }
                let target = self
                    .arch
                    .get(src)
                    .ok_or_else(|| format!("unmapped outcome {src}"))?;
                out.insert(target.to_string(), self.convert(&r["expr"])?);
            }
        }
        let mut data = json!(["REG", self.data]);
        let mut dir = json!(["REG", self.direction]);
        for e in items(&tr["gpio_effects"]) {
            let kind = name(&e["kind"])?;
            let c = constant_control(&semantic_literal::control(name(&e["expression"])?)?)?
                .ok_or_else(|| format!("non-constant GPIO effect {kind}"))?;
            match kind {
                "GPIO_MASK" if c != self.mask => {
                    return Err("steady-state transition changes specialized GPIO mask".into());
                }
                "GPIO_MASK" => (),
                "GPIO_WRITE" => {
                    let kept = simplify("AND", data, json!(["CONST", !self.mask]))?;
                    data = simplify("OR", kept, json!(["CONST", c & self.mask]))?;
                }
                "GPIO_SET" => data = simplify("OR", data, json!(["CONST", c & self.mask]))?,
                "GPIO_CLEAR_N" => data = simplify("AND", data, json!(["CONST", c | !self.mask]))?,
                "GPIO_DIR_SET" => dir = simplify("OR", dir, json!(["CONST", c & self.mask]))?,
                "GPIO_DIR_CLEAR" => dir = simplify("AND", dir, json!(["CONST", !(c & self.mask)]))?,
                _ => return Err(format!("unsupported GPIO effect {kind}")),
            }
        }
        out.insert(self.data.into(), data);
        out.insert(self.direction.into(), dir);
        Ok(out)
    }
}
fn simplify(op: &str, a: Value, b: Value) -> Result<Value> {
    if a[0] == "CONST" && b[0] == "CONST" {
        let expr = Expression::parse(&json!(["OP", op, [a, b]]))?;
        return Ok(json!([
            "CONST",
            expr.eval(&Registers::new(), &Registers::new(), 0)?
        ]));
    }
    let neutral = |x: &Value, n: u32| x == &json!(["CONST", n]);
    Ok(match op {
        "OR" | "ADD" | "SUB" | "SHL" | "SHR" if neutral(&b, 0) => a,
        "OR" if neutral(&a, 0) => b,
        "AND" if neutral(&a, u32::MAX) => b,
        "AND" if neutral(&b, u32::MAX) => a,
        _ => json!(["OP", op, [a, b]]),
    })
}
fn constant_control(c: &Value) -> Result<Option<u32>> {
    match name(&c["kind"])? {
        "CONST" => {
            if c["value"].is_null() {
                Ok(Some(0))
            } else {
                Ok(Some(word(&c["value"])?))
            }
        }
        "OP" => {
            let args = items(&c["args"])
                .iter()
                .map(constant_control)
                .collect::<Result<Option<Vec<_>>>>()?;
            let Some(args) = args else { return Ok(None) };
            let [a, b, ..] = args.as_slice() else {
                return Err("missing arithmetic operands in ControlExpr".into());
            };
            let op = name(&c["operation"])?;
            if !matches!(
                op,
                "ADD" | "SUB" | "AND" | "OR" | "XOR" | "ULT" | "SHL" | "SHR"
            ) {
                return Err(format!("unsupported constant ControlExpr operation {op}"));
            }
            Ok(Some(word(
                &simplify(op, json!(["CONST", a]), json!(["CONST", b]))?[1],
            )?))
        }
        _ => Ok(None),
    }
}
pub fn canonical(constraints: &[(Value, bool)]) -> Vec<(Value, bool)> {
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for (e, p) in constraints {
        let mut e = e.clone();
        let mut p = *p;
        if let Some(op) = match e[0].as_str() {
            Some("NE") => Some("EQ"),
            Some("UGE") => Some("ULT"),
            Some("NOT_SLT") => Some("SLT"),
            _ => None,
        } {
            e[0] = json!(op);
            p = !p;
        }
        if seen.insert((e.clone(), p)) {
            result.push((e, p));
        }
    }
    result
}
pub fn event(tr: &Value) -> Result<String> {
    let mut ls = items(&tr["events"])
        .iter()
        .map(name)
        .collect::<Result<Vec<_>>>()?;
    ls.sort();
    Ok(if ls.is_empty() {
        "EVENT_FREE".into()
    } else {
        ls.join("+")
    })
}
pub const FORBIDDEN: [(&str, &str); 7] = [
    ("reach_", "reach_"),
    ("edge_", "edge_"),
    ("BB_identity", "BB"),
    ("GPIO_SAMPLE", "GPIO_SAMPLE"),
    ("GPIO_VALUE", "GPIO_VALUE"),
    ("NORMALIZATION_RESIDUAL", "NORMALIZATION_RESIDUAL"),
    ("UNRESOLVED_VALUE_MUX", "UNRESOLVED_VALUE_MUX"),
];
pub fn identity_counts(ir: &Value) -> (Value, bool) {
    let text = json!({"predicate_basis":ir["predicate_basis"],"update_rules":ir["update_rules"]})
        .to_string();
    let counts: Map<_, _> = FORBIDDEN
        .iter()
        .map(|(k, s)| (*k, text.matches(s).count()))
        .collect();
    let valid = counts.values().all(|v| *v == 0);
    (json!(counts), valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_pad_write_only_replaces_enabled_data_bits() {
        for mask in [0, 0x0ff0_00ff, u32::MAX] {
            let layout = Layout {
                arch: Map::new(),
                scheduler: Map::new(),
                data: "data",
                direction: "oe",
                mask,
            };
            let value = 0x5566_aacc_u32;
            let row = json!({"gpio_effects": [{"kind": "GPIO_WRITE",
                "expression": format!("ControlExpr(kind='CONST',value={value})")}]});
            let outputs = layout.outcomes(&row).unwrap();
            let old = 0xaaaa_aa55_u32;
            let state = Registers::from([("data".into(), old.into()), ("oe".into(), 23)]);
            let eval = |key: &str| {
                Expression::parse(&outputs[key])
                    .unwrap()
                    .eval(&state, &Registers::new(), 0)
                    .unwrap()
            };
            assert_eq!(eval("data"), i64::from((old & !mask) | (value & mask)));
            assert_eq!(eval("oe"), 23);
        }
    }
}
