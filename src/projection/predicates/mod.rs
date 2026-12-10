//! Translate proof-backed semantic tests to technology-neutral Boolean expressions.
mod control;
pub(super) use control::{bits, control_codes};
mod pure;
use super::{Context, Pair, Result, Value, combine, int, items, name, neg, truthy, var};
use regex::Regex;
use serde_json::json;
use std::collections::BTreeMap as Map;
use std::sync::LazyLock;
pub(super) fn minimize(
    vars: Vec<String>,
    ones: Vec<Vec<u8>>,
    dontcares: Vec<Vec<u8>>,
) -> Result<Value> {
    crate::truth_minimize::minimize(crate::truth_minimize::Table::new(vars, ones, dontcares))
}
pub(super) fn states(width: usize) -> Result<impl Iterator<Item = Vec<u8>>> {
    let limit = 1usize
        .checked_shl(width as u32)
        .ok_or("truth table exceeds addressable size")?;
    Ok((0..limit).map(move |v| (0..width).rev().map(|b| ((v >> b) & 1) as u8).collect()))
}
fn constant(e: &Value) -> Option<i64> {
    (items(e).len() == 2 && e[0] == "CONST")
        .then(|| int(&e[1]).ok())
        .flatten()
}
fn reg(e: &Value) -> Option<&str> {
    (items(e).len() == 2 && e[0] == "REG")
        .then(|| e[1].as_str())
        .flatten()
}
static NONZERO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*([A-Za-z_]\w*)\s*=\s*1\s+iff\s+([A-Za-z_]\w*)\s*!=\s*0\s*$").unwrap()
});

struct Formula {
    expr: Value,
    // The truth minimizer returns an immutable expression. The historical structural
    // serializer nests this group when embedding it in a larger formula.
    minimized: bool,
}
impl Formula {
    fn encode(self, python_types: bool) -> Value {
        if self.minimized && python_types {
            json!({"$tuple": self.expr})
        } else {
            self.expr
        }
    }
    fn simple(expr: Value) -> Self {
        Self {
            expr,
            minimized: false,
        }
    }
}
impl Context<'_> {
    fn physical_pairs(&self, src: &str, banks: &Value) -> Result<Vec<Pair>> {
        let mut pairs = self.pairs(src, &Value::Null)?;
        if pairs.is_empty()
            && let Some(b) = items(banks).iter().find(|r| r["semantic_source"] == src)
        {
            pairs = super::pairs::oriented(items(&b["bits"]))?;
            pairs.sort();
        }
        Ok(pairs)
    }
    fn word_eq(&self, src: &str, v: i64, banks: &Value) -> Result<Option<Value>> {
        let pairs = self.physical_pairs(src, banks)?;
        if pairs.is_empty()
            || pairs.iter().enumerate().any(|(i, p)| p.0 != i as i64)
            || v < 0
            || (pairs.len() < 63 && v >= 1i64 << pairs.len())
        {
            return Ok(None);
        }
        Ok(Some(combine(
            "AND",
            pairs.iter().map(|(b, q, qb)| {
                var(if v.checked_shr(*b as u32).unwrap_or(0) & 1 != 0 {
                    q
                } else {
                    qb
                })
            }),
        )))
    }
    fn bit_test(&self, src: &str, b: i64, c: i64, banks: &Value) -> Result<Option<Value>> {
        let pairs = self.physical_pairs(src, banks)?;
        Ok(pairs
            .iter()
            .rev()
            .find(|p| p.0 == b)
            .map(|(_, q, qb)| var(if c != 0 { q } else { qb })))
    }
    fn main_eq(&self, src: &str, v: i64, banks: &Value) -> Result<Option<Formula>> {
        if let Some(z) = self.word_eq(src, v, banks)? {
            return Ok(Some(Formula::simple(z)));
        }
        if let Some(expr) = self.control_eq(src, v)? {
            return Ok(Some(Formula {
                expr,
                minimized: true,
            }));
        }
        Ok(self
            .latch(Some(src))?
            .map(|(_, q, qb)| Formula::simple(var(if v != 0 { &q } else { &qb }))))
    }
    fn formula(&self, f: &Value, banks: &Value, python_types: bool) -> Result<Option<Formula>> {
        match f["kind"].as_str().unwrap_or("").to_uppercase().as_str() {
            "EQ" => self.main_eq(
                f["register"].as_str().unwrap_or(""),
                f.get("value").map_or(Ok(0), int)?,
                banks,
            ),
            op @ ("AND" | "OR") => {
                let (Some(a), Some(b)) = (
                    self.formula(&f["left"], banks, python_types)?,
                    self.formula(&f["right"], banks, python_types)?,
                ) else {
                    return Ok(None);
                };
                let mut terms = Vec::new();
                for x in [a, b] {
                    if !x.minimized && x.expr[0] == op {
                        terms.extend_from_slice(items(&x.expr[1]));
                    } else {
                        terms.push(x.encode(python_types));
                    }
                }
                Ok(Some(Formula::simple(json!([op, terms]))))
            }
            "NOT" => {
                let arg = if truthy(&f["arg"]) {
                    &f["arg"]
                } else {
                    &f["operand"]
                };
                Ok(self
                    .formula(arg, banks, python_types)?
                    .map(|x| Formula::simple(neg(x.encode(python_types)))))
            }
            _ => Ok(None),
        }
    }
    fn derived_eq(
        &self,
        src: &str,
        v: i64,
        banks: &Value,
        python_types: bool,
    ) -> Result<Option<Value>> {
        let c = self.cert("canonical_elimination")?;
        let r = &c["result"];
        if c["status"] == "PASS"
            && r["classification"] == "PASS_CANONICAL_ELIMINATION"
            && r["register"] == src
            && r.get("source_storage_bits").map_or(Ok(1), int)? == 1
            && (0..=1).contains(&v)
            && let Some(e) = self.formula(&r["formula"], banks, python_types)?
        {
            let expr = e.encode(python_types);
            return Ok(Some(if v == 1 { expr } else { neg(expr) }));
        }
        let storage = self.cert("storage_relations")?;
        if let Some(rows) = storage.as_object() {
            for rel in rows.values() {
                if rel["status"] != "PASS" || truthy(&rel["counterexamples"]) {
                    continue;
                }
                if let Some(m) = rel["relation"].as_str().and_then(|s| NONZERO.captures(s))
                    && &m[1] == src
                {
                    return Ok(self
                        .word_eq(&m[2], 0, banks)?
                        .map(|z| if v == 0 { z } else { neg(z) }));
                }
            }
        }
        Ok(None)
    }
    pub(super) fn project_expression(
        &self,
        e: &Value,
        id: Option<&str>,
        banks: &Value,
        python_types: bool,
    ) -> Result<Option<Value>> {
        let minimized = |expr| {
            Formula {
                expr,
                minimized: true,
            }
            .encode(python_types)
        };
        if let Some(id) = id.filter(|s| !s.is_empty())
            && let Some(z) = self.shift_predicate(id)?
        {
            return Ok(Some(minimized(z)));
        }
        if items(e).len() != 3 || e[0] != "EQ" {
            return Ok(None);
        }
        let (mut lhs, mut rhs) = (&e[1], &e[2]);
        if constant(lhs).is_some() && constant(rhs).is_none() {
            std::mem::swap(&mut lhs, &mut rhs);
        }
        let Some(c) = constant(rhs) else {
            return Ok(None);
        };
        if let Some(src) = reg(lhs) {
            if let Some(z) = self.main_eq(src, c, banks)? {
                return Ok(Some(z.encode(python_types)));
            }
            return self.derived_eq(src, c, banks, python_types);
        }
        if items(lhs).len() == 3 && lhs[0] == "BIT_VALUE" {
            let b = int(&lhs[2])?;
            if let Some(src) = reg(&lhs[1]) {
                if let Some(z) = self.bit_test(src, b, c, banks)? {
                    return Ok(Some(z));
                }
                let stor = self.cert("storage_relations")?;
                for m in crate::architecture::maturation::mirrors(&stor)? {
                    if m.history == src {
                        if b < 0 || b > m.hi - m.lo {
                            return Ok(None);
                        }
                        return self.bit_test(m.source, m.lo + b, c ^ i64::from(m.invert), banks);
                    }
                }
                return Ok(None);
            }
            if lhs[1] == json!(["GPIO_INPUT"]) {
                return Ok(self
                    .external(b)
                    .ok()
                    .map(|n| if c != 0 { var(&n) } else { neg(var(&n)) }));
            }
        }
        if items(lhs).len() == 3
            && lhs[0] == "OP"
            && lhs[1] == "AND"
            && items(&lhs[2]).len() == 2
            && lhs[2][0] == json!(["GPIO_INPUT"])
            && let Some(mask) = constant(&lhs[2][1])
            && mask > 0
            && mask.count_ones() == 1
            && c == 0
        {
            return Ok(self
                .external(i64::from(mask.trailing_zeros()))
                .ok()
                .map(|n| neg(var(&n))));
        }
        Ok(self.pure(e, banks)?.map(minimized))
    }
    pub(super) fn basis(&self, python_types: bool) -> Result<Value> {
        let phase = self.phase()?;
        let basis = items(&phase["predicate_basis"])
            .iter()
            .map(|r| Ok((name(&r["id"])?, &r["expression"])))
            .collect::<Result<Map<_, _>>>()?;
        let mut projected = Vec::new();
        let mut unsupported = Vec::new();
        if !basis.is_empty() {
            let plan = self.load_hold()?;
            for (id, e) in basis {
                match self.project_expression(e, Some(id), &plan["banks"], python_types)? {
                    None => unsupported.push(id),
                    Some(z) => projected.push(
                        json!({"predicate_id":id,"semantic_expression":e,"physical_expression":z}),
                    ),
                }
            }
        }
        Ok(
            json!({"version":"bio2rtl-semantic-predicate-projection-v1","status":"PASS","projected":projected,"projected_count":projected.len(),"unsupported":unsupported,
            "physical_recipe_used":false,"predicate_binding_cache_used":false}),
        )
    }
}
