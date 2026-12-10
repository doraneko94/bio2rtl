//! Reconstruct guarded semantic values on each reachable edge in the legal product.
use super::super::{Context, Result};
use crate::legal_product::EdgeSchema;
use crate::semantic_json::{array, int, ints, items, name, names, truthy};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap as Map;

type Registers = Map<String, i64>;
type GuardKey = (i64, String, i64);
pub(in crate::projection) type GuardIndex = Map<GuardKey, Registers>;

pub(in crate::projection) fn guard_values(phase: &Value, table: &Value) -> Result<GuardIndex> {
    let mut basis = Map::new();
    for r in items(&phase["predicate_basis"]) {
        basis.insert(name(&r["id"])?, &r["expression"]);
    }
    let mut ids: Map<String, Vec<&str>> = Map::new();
    for (id, expr) in basis {
        ids.entry(expr.to_string()).or_default().push(id);
    }
    let mut groups: Map<GuardKey, Map<String, u8>> = Map::new();
    if let Some(rows) = table["rows"].as_object() {
        for (class, events) in rows {
            let class = class.parse::<i64>().map_err(|e| e.to_string())?;
            for (event, branches) in events.as_object().ok_or("invalid direct-FSM events")? {
                for branch in items(branches) {
                    let mut evidence = Vec::new();
                    for guard in items(&branch["guard"]) {
                        if let Some(preds) = ids.get(&guard["expression"].to_string()) {
                            let mask = 1u8 << u8::from(truthy(&guard["polarity"]));
                            evidence.extend(preds.iter().map(|&id| (id, mask)));
                        }
                    }
                    for next in items(&branch["next_map"]) {
                        let group = groups
                            .entry((class, event.clone(), int(&next["code"])?))
                            .or_default();
                        for &(id, mask) in &evidence {
                            *group.entry(id.into()).or_default() |= mask;
                        }
                    }
                }
            }
        }
    }
    Ok(groups
        .into_iter()
        .map(|(k, g)| {
            (
                k,
                g.into_iter()
                    .filter_map(|(id, m)| match m {
                        1 => Some((id, 0)),
                        2 => Some((id, 1)),
                        _ => None,
                    })
                    .collect(),
            )
        })
        .collect())
}

#[derive(Serialize)]
pub(super) struct Sample {
    pub class: i64,
    pub next_class: i64,
    pub event: String,
    pub phase: &'static str,
    pub next_phase: &'static str,
    pub event_sample: i64,
    pub edge_inputs: Registers,
    pub semantic: Registers,
    pub next_semantic: Registers,
    pub control_state: Option<i64>,
    pub next_control_state: Option<i64>,
    pub guard_basis_values: Registers,
}
pub(super) fn samples(ctx: &Context, event: Option<&str>) -> Result<Vec<Sample>> {
    let mut rows = Vec::new();
    for_each(ctx, event, |row| {
        rows.push(row);
        Ok(())
    })?;
    Ok(rows)
}

pub(super) fn for_each(
    ctx: &Context,
    event: Option<&str>,
    mut visit: impl FnMut(Sample) -> Result<()>,
) -> Result<()> {
    let phase = ctx.phase()?;
    let q = ctx.quotient()?;
    let lp = ctx.legal_product()?;
    let guards = ctx
        .guards
        .get_or_init(|| guard_values(phase, &ctx.read("semantic/directfsm_table.json")?))
        .as_ref()
        .map_err(Clone::clone)?;
    let ctrl = ctx.read("generated_certificates/control_factorization.json")?;
    let tracked = names(&q["tracked_registers"])?;
    let reps = array(&q["classes"])?
        .iter()
        .map(|c| {
            Ok((
                int(&c["code"])?,
                tracked
                    .iter()
                    .cloned()
                    .zip(ints(&c["representative"])?)
                    .collect::<Registers>(),
            ))
        })
        .collect::<Result<Map<_, _>>>()?;
    let schema = EdgeSchema::new(lp)?;
    let regs = names(
        ctrl.get("control_registers")
            .unwrap_or(&Value::Array(vec![])),
    )?;
    let codes = items(&ctrl["state_rows"])
        .iter()
        .map(|r| Ok((ints(&r["pattern"])?, int(&r["state"])?)))
        .collect::<Result<Map<_, _>>>()?;
    let control = |sem: &Registers| -> Result<Option<i64>> {
        let pattern = regs
            .iter()
            .map(|r| {
                sem.get(r)
                    .copied()
                    .ok_or_else(|| format!("missing control register {r}"))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(codes.get(&pattern).copied())
    };
    let mut scalar = Vec::new();
    for (n, i) in &schema.fields {
        if !n.starts_with("next_")
            && !matches!(
                n.as_str(),
                "class" | "phase" | "event" | "event_sample" | "event_sda"
            )
        {
            scalar.push((n, *i, schema.fields.get(&format!("next_{n}")).copied()));
        }
    }
    let busy = schema
        .fields
        .get("busy")
        .zip(schema.fields.get("next_busy"));
    for e in items(&lp["unique_edges"]) {
        let ev = name(&e[schema.index("event")?])?;
        if event.is_some_and(|wanted| ev != wanted) {
            continue;
        }
        let c = int(&e[schema.index("class")?])?;
        let nc = int(&e[schema.index("next_class")?])?;
        let rep = |code| {
            reps.get(&code)
                .cloned()
                .ok_or_else(|| format!("unknown quotient class {code}"))
        };
        let mut sem = rep(c)?;
        let mut next = rep(nc)?;
        for &(n, i, j) in &scalar {
            if e[i].is_i64() || e[i].is_boolean() {
                sem.insert(n.clone(), int(&e[i])?);
            }
            if let Some(j) = j
                && (e[j].is_i64() || e[j].is_boolean())
            {
                next.insert(n.clone(), int(&e[j])?);
            }
        }
        let mut inputs = Registers::new();
        if let Some((a, b)) = schema.data {
            inputs.insert("data".into(), int(&e[a])?);
            inputs.insert("next_data".into(), int(&e[b])?);
        }
        if let Some((&a, &b)) = busy {
            inputs.insert("busy".into(), int(&e[a])?);
            inputs.insert("next_busy".into(), int(&e[b])?);
        }
        visit(Sample {
            class: c,
            next_class: nc,
            event: ev.into(),
            phase: schema.phase(&e[schema.index("phase")?])?,
            next_phase: schema.phase(&e[schema.index("next_phase")?])?,
            event_sample: schema.sample(e, ev)?,
            edge_inputs: inputs,
            control_state: control(&sem)?,
            next_control_state: control(&next)?,
            semantic: sem,
            next_semantic: next,
            guard_basis_values: guards.get(&(c, ev.into(), nc)).cloned().unwrap_or_default(),
        })?;
    }
    Ok(())
}
