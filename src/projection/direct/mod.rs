//! Lower a Phase40 update directly onto retained state bits in the active event domain.
pub(super) mod api;
mod context;
mod generate;
mod layout;
mod storage;
pub(crate) use generate::generate;
mod word;
use super::{Context, Result};
use crate::{
    boolean::Expr,
    semantic_json::{int, ints, items, name, truthy},
};
use context::Event;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use word::Word;
type Bindings = Map<(String, i64), Expr>;
fn index(v: i64) -> Result<usize> {
    usize::try_from(v)
        .ok()
        .filter(|&i| i < 32)
        .ok_or_else(|| format!("BIO bit index outside word: {v}"))
}
fn stored(row: &Value) -> Result<Vec<i64>> {
    row.get("stored_bits").map_or_else(
        || Ok((0..row.get("storage_bits").map_or(Ok(0), int)?).collect()),
        ints,
    )
}
struct Lowerer<'a> {
    event: String,
    storage: Map<&'a str, &'a Value>,
    aliases: Map<&'a str, &'a Value>,
    predicates: Map<&'a str, &'a Value>,
    active: Event,
    bindings: Bindings,
    cache: Map<String, Word>,
    guards: Map<String, Expr>,
    resolving: Set<String>,
}
impl<'a> Lowerer<'a> {
    fn new(ctx: &Context, phase: &'a Value, event: &str, bindings: Bindings) -> Result<Self> {
        Self::with_event(phase, event, bindings, Event::new(ctx, phase, event)?)
    }
    fn with_event(
        phase: &'a Value,
        event: &str,
        bindings: Bindings,
        active: Event,
    ) -> Result<Self> {
        let mut storage = Map::new();
        let mut aliases = Map::new();
        for row in items(&phase["storage_optimization"]["register_storage"]) {
            storage.insert(name(&row["register"])?, row);
        }
        for row in storage.values() {
            if let Some(map) = row["phase_local_elision"].as_object() {
                for (id, e) in map {
                    if aliases.insert(id.as_str(), e).is_some_and(|old| old != e) {
                        return Err(format!("conflicting phase-local alias for {id}"));
                    }
                }
            }
        }
        let predicates = items(&phase["predicate_basis"])
            .iter()
            .map(|r| Ok((name(&r["id"])?, &r["expression"])))
            .collect::<Result<_>>()?;
        Ok(Self {
            event: event.to_owned(),
            storage,
            aliases,
            predicates,
            active,
            bindings,
            cache: Map::new(),
            guards: Map::new(),
            resolving: Set::new(),
        })
    }
    fn register(&mut self, reg: &str) -> Result<Word> {
        let row = *self
            .storage
            .get(reg)
            .ok_or_else(|| format!("unknown semantic register {reg}"))?;
        if row["storage_kind"] == "DERIVED_EXPR" {
            return self.expr(&row["derived_expression"]);
        }
        if row["storage_kind"] == "PHASE_LOCAL_ELIDED" {
            return Err(format!(
                "phase-local-elided REG {reg} must be consumed via predicate alias"
            ));
        }
        let mut v = word::constant(0);
        for bit in items(&row["constant_one_bits"]) {
            v[index(int(bit)?)?] = Expr::Const(true);
        }
        for b in stored(row)? {
            v[index(b)?] = self
                .bindings
                .get(&(reg.into(), b))
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "unbound retained semantic storage bit {reg}[{b}] at {}",
                        self.event
                    )
                })?;
        }
        Ok(v)
    }
    fn expr(&mut self, e: &Value) -> Result<Word> {
        let key = e.to_string();
        if let Some(word) = self.cache.get(&key) {
            return Ok(word.clone());
        }
        if !self.resolving.insert(key.clone()) {
            return Err("cyclic direct phase expression".into());
        }
        let op = name(&e[0])?;
        let value =
            match op {
                "CONST" => word::constant(crate::event_dependencies::word(&e[1])?),
                "REG" => self.register(name(&e[1])?)?,
                "SCHED_REG" => {
                    let id = name(&e[1])?;
                    word::scalar(self.active.scheduler.get(id).cloned().ok_or_else(|| {
                        format!("unbound scheduler source {id} at {}", self.event)
                    })?)
                }
                "GPIO_INPUT" => self.active.gpio.clone(),
                "BIT_VALUE" => word::scalar(self.expr(&e[1])?[index(int(&e[2])?)?].clone()),
                "EQ_CONST" => word::compare(
                    op,
                    &self.expr(&e[1])?,
                    &word::constant(crate::event_dependencies::word(&e[2])?),
                )?,
                "EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT" => {
                    word::compare(op, &self.expr(&e[1])?, &self.expr(&e[2])?)?
                }
                "OP" => {
                    let args = items(&e[2])
                        .iter()
                        .map(|a| self.expr(a))
                        .collect::<Result<Vec<_>>>()?;
                    word::op(name(&e[1])?, &args)?
                }
                _ => return Err(crate::semantic_literal::repr(e)),
            };
        self.resolving.remove(&key);
        self.cache.insert(key, value.clone());
        Ok(value)
    }
    fn basis(&mut self, id: &str) -> Result<Expr> {
        if let Some(e) = self.guards.get(id) {
            return Ok(e.clone());
        }
        let key = format!("basis:{id}");
        if !self.resolving.insert(key.clone()) {
            return Err(format!("cyclic predicate alias {id}"));
        }
        let e = if let Some(alias) = self.aliases.get(id).copied() {
            if alias["kind"] == "CONST" {
                Expr::Const(int(&alias["constant"])? != 0)
            } else {
                let mut e = self.basis(name(&alias["predicate"])?)?;
                if truthy(&alias["invert"]) {
                    e = word::not(e);
                }
                e
            }
        } else {
            let expr = self
                .predicates
                .get(id)
                .copied()
                .ok_or_else(|| format!("unknown predicate {id}"))?;
            self.expr(expr)?[0].clone()
        };
        self.resolving.remove(&key);
        self.guards.insert(id.into(), e.clone());
        Ok(e)
    }
    fn enable(&mut self, r: &Value) -> Result<Expr> {
        let mut terms = Vec::new();
        for x in items(&r["enable"]) {
            let e = self.basis(name(&x["basis"])?)?;
            terms.push(if x.get("polarity").is_none_or(truthy) {
                e
            } else {
                word::not(e)
            });
        }
        Ok(word::and(terms))
    }
    fn next(&mut self, phase: &Value, reg: &str, bit: i64) -> Result<(Expr, Expr, Vec<String>)> {
        let cur = self
            .bindings
            .get(&(reg.into(), bit))
            .ok_or("missing current register bit")?
            .clone();
        let mut next = cur.clone();
        let mut ids = Vec::new();
        let event = self.event.clone();
        for rule in items(&phase["update_rules"]).iter().rev().filter(|r| {
            truthy(&r["materialize"]) && r["target"] == reg && r["event_class"] == event
        }) {
            let guard = self.enable(rule)?;
            let data = self.expr(&rule["outcome"])?[index(bit)?].clone();
            next = word::mux(guard, next, data);
            ids.push(rule["rule_id"].as_str().unwrap_or("None").to_owned());
        }
        ids.reverse();
        Ok((next.canon(), cur, ids))
    }
}
pub(super) fn next(
    ctx: &Context,
    phase: Option<&Value>,
    event: &str,
    reg: &str,
    bit: i64,
    rows: &[(String, i64, Value)],
) -> Result<Value> {
    let phase = match phase {
        Some(p) => p,
        None => ctx.phase()?,
    };
    let before = if rows
        .iter()
        .any(|(_, _, v)| v.get("mode").is_some_and(|m| m == "multi"))
    {
        layout::phase_before(ctx, phase, event)?
    } else {
        None
    };
    let mut bindings = Bindings::new();
    for (r, b, row) in rows {
        let value = if row.is_object() {
            match row["mode"].as_str() {
                Some("constant") => &row["expr"],
                Some("single" | "latch") => &row["pos"],
                Some("multi") => {
                    let high = before.ok_or_else(|| {
                        format!(
                            "cannot resolve physical phase for multi-edge state at event {event}"
                        )
                    })?;
                    &row[if high { "high_pos" } else { "low_pos" }]
                }
                _ => return Err(crate::semantic_literal::repr(row)),
            }
        } else {
            row
        };
        bindings.insert((r.clone(), *b), binding(value)?);
    }
    let mut lower = Lowerer::new(ctx, phase, event, bindings)?;
    let (next, cur, ids) = lower.next(phase, reg, bit)?;
    Ok(json!([next.json(), cur.json(), ids]))
}

fn binding(value: &Value) -> Result<Expr> {
    if let Some(n) = value.as_str() {
        Ok(Expr::Var(n.into()))
    } else {
        Expr::parse(value)
    }
}
