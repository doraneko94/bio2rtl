//! Interpret predicate values on quotient representatives and recover direct register enables.
use super::samples::Sample;
use super::{Context, Result, fit, samples};
use crate::{
    event_relation::write_json,
    semantic_json::{int, items, name},
};
use num_bigint::BigInt;
use num_traits::{ToPrimitive, Zero};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap as Map;

pub(super) fn eval(e: &Value, regs: &Map<String, i64>) -> Option<BigInt> {
    match e.get(0)?.as_str()? {
        "CONST" => int(&e[1]).ok().map(BigInt::from),
        "REG" | "SCHED_REG" => regs.get(e[1].as_str()?).copied().map(BigInt::from),
        "GPIO_INPUT" => regs.get("GPIO_INPUT").copied().map(BigInt::from),
        "BIT_VALUE" => {
            Some((eval(&e[1], regs)? >> int(&e[2]).ok()?.to_usize()?) & BigInt::from(1u8))
        }
        "EQ" => Some(BigInt::from(u8::from(
            eval(&e[1], regs)? == eval(&e[2], regs)?,
        ))),
        "OP" => {
            let mut xs = items(&e[2])
                .iter()
                .map(|x| eval(x, regs))
                .collect::<Option<Vec<_>>>()?
                .into_iter();
            match e[1].as_str()? {
                "AND" => xs.reduce(|a, b| a & b),
                "OR" => Some(xs.fold(BigInt::zero(), |a, b| a | b)),
                "XOR" => Some(xs.fold(BigInt::zero(), |a, b| a ^ b)),
                "ADD" => Some(xs.sum()),
                "SUB" => Some(xs.next()? - xs.next()?),
                "SHR" => Some(xs.next()? >> xs.next()?.to_usize()?),
                _ => None,
            }
        }
        _ => None,
    }
}
pub(super) fn value(row: &Sample, pid: &str, e: &Value) -> Option<bool> {
    eval(e, &row.semantic)
        .map(|v| !v.is_zero())
        .or_else(|| row.guard_basis_values.get(pid).map(|&v| v != 0))
}
pub(super) fn basis(phase: &Value) -> Result<Map<String, Value>> {
    items(&phase["predicate_basis"])
        .iter()
        .map(|r| Ok((name(&r["id"])?.to_owned(), r["expression"].clone())))
        .collect()
}
pub(super) fn projections(ctx: &Context) -> Result<Map<String, Value>> {
    let p = ctx
        .root
        .join("build/generated_certificates/semantic_predicate_projection.json");
    let data = if p.exists() {
        crate::xschem::read_json(&p)?
    } else {
        let d = ctx.basis(false)?;
        write_json(&p, &d)?;
        d
    };
    projected_expressions(&data)
}

fn projected_expressions(data: &Value) -> Result<Map<String, Value>> {
    items(&data["projected"])
        .iter()
        .map(|r| {
            Ok((
                name(&r["predicate_id"])?.to_owned(),
                r["physical_expression"].clone(),
            ))
        })
        .collect()
}
const VERSION: &str = "bio2rtl-projected-role-v1";

#[derive(Deserialize)]
pub(crate) struct Role {
    role: String,
    event: String,
    phase: Option<String>,
    max_features: i64,
    candidate_predicates: Option<Vec<String>>,
}

#[derive(Deserialize)]
pub(crate) struct LabeledEdge {
    semantic: Map<String, i64>,
    guard_basis_values: Map<String, i64>,
    target: bool,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct RoleInputs {
    basis: Map<String, Value>,
    projected: Map<String, Value>,
}

// A user callback may observe or mutate each row, so establish projection prerequisites
// and select the eligible edges before transferring rows across the language boundary.
pub(in crate::projection) fn prepare_samples(
    ctx: &Context,
    role: &str,
    event: &str,
    phase: Option<&str>,
) -> Result<Value> {
    let basis = basis(ctx.phase()?)?;
    let path = ctx
        .root
        .join("build/generated_certificates/semantic_predicate_projection.json");
    let data = if path.exists() {
        crate::xschem::read_json(&path)?
    } else {
        let created = ctx.basis(false).and_then(|v| {
            crate::event_relation::write_json_file(&path, &v)?;
            Ok(v)
        });
        match created {
            Ok(data) => data,
            Err(reason) => {
                return Ok(
                    json!({"failure":{"version":VERSION,"status":"FAIL","role":role,
                            "reason":format!("predicate projection unavailable: {reason}")}}),
                );
            }
        }
    };
    let inputs = RoleInputs {
        basis,
        projected: projected_expressions(&data)?,
    };
    let mut rows = samples::samples(ctx, Some(event))?;
    rows.retain(|r| phase.is_none_or(|p| p == r.phase));
    Ok(json!({"rows":rows, "inputs": inputs}))
}

pub(in crate::projection) fn direct(ctx: &Context) -> Result<Value> {
    const ROLE: &str = "direct_state_advance";
    let cert = ctx.cert("direct_state_recurrence")?;
    let na = |reason: &str| json!({"version":VERSION,"status":"N_A","role":ROLE,"reason":reason});
    if cert.is_null() {
        return Ok(na("no direct-state certificate"));
    }
    if cert["status"] != "PASS" {
        return Ok(na("direct-state proof not PASS"));
    }
    let source = name(&cert["semantic_source"])?;
    let width = u32::try_from(int(&cert["width"])?).map_err(|_| "negative direct-state width")?;
    let mask = (BigInt::from(1u8) << width) - 1u8;
    let event = name(&cert["phase_event"])?;
    let spec = Role {
        role: ROLE.into(),
        event: event.into(),
        phase: Some("L".into()),
        max_features: 6,
        candidate_predicates: None,
    };
    synthesize(ctx, spec, || {
        Ok(samples::samples(ctx, Some(event))?
            .into_iter()
            .filter(|row| row.phase == "L")
            .filter_map(|row| {
                let a = *row.semantic.get(source)?;
                let b = *row.next_semantic.get(source)?;
                let target = a != b && BigInt::from(b) == ((BigInt::from(a) + 1u8) & &mask);
                Some(LabeledEdge {
                    semantic: row.semantic,
                    guard_basis_values: row.guard_basis_values,
                    target,
                })
            })
            .collect())
    })
}

pub(in crate::projection) fn synthesize(
    ctx: &Context,
    spec: Role,
    targets: impl FnOnce() -> Result<Vec<LabeledEdge>>,
) -> Result<Value> {
    let basis = basis(ctx.phase()?)?;
    let projected = match projections(ctx) {
        Ok(p) => p,
        Err(e) => {
            return Ok(
                json!({"version":VERSION,"status":"FAIL","role":spec.role,"reason":format!("predicate projection unavailable: {e}")}),
            );
        }
    };
    fit_samples(spec, RoleInputs { basis, projected }, targets()?)
}

pub(in crate::projection) fn fit_samples(
    spec: Role,
    inputs: RoleInputs,
    targets: Vec<LabeledEdge>,
) -> Result<Value> {
    let RoleInputs { basis, projected } = inputs;
    let Role {
        role,
        event,
        phase,
        max_features,
        candidate_predicates,
    } = spec;
    let candidates = projected
        .keys()
        .filter(|n| {
            basis.contains_key(*n)
                && candidate_predicates
                    .as_ref()
                    .is_none_or(|ids| ids.is_empty() || ids.contains(n))
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut rows = fit::Observations::new();
    let legal = targets.len();
    for row in targets {
        let vals = candidates
            .iter()
            .map(|n| {
                eval(&basis[n], &row.semantic)
                    .map(|v| !v.is_zero())
                    .or_else(|| row.guard_basis_values.get(n).map(|v| *v != 0))
            })
            .collect();
        *rows.entry((vals, row.target)).or_default() += 1;
    }
    if rows.is_empty() {
        return Ok(json!({"version":VERSION,"status":"N_A","role":role,"reason":"no legal rows"}));
    }
    let upto = max_features.min(candidates.len() as i64);
    let Some(fit) = usize::try_from(upto)
        .ok()
        .and_then(|n| fit::fit(&candidates, &rows, n))
    else {
        return Ok(
            json!({"version":VERSION,"status":"FAIL","role":role,"reason":format!("no conflict-free projected predicate subset through {upto} features"),"candidate_predicates":candidates,"legal_rows":legal}),
        );
    };
    let chosen = fit
        .indexes
        .iter()
        .map(|&i| candidates[i].clone())
        .collect::<Vec<_>>();
    let (abstract_expr, dc) = fit::minimize(&chosen, &fit.table)?;
    let physical = fit::substitute(&abstract_expr, &projected);
    let bad = fit::validate(&chosen, &abstract_expr, &fit.table)?;
    Ok(
        json!({"version":VERSION,"status":if bad.is_empty(){"PASS"}else{"FAIL"},"role":role,
        "event":event,"phase":phase,"chosen_predicates":chosen,"abstract_expression":abstract_expr,
        "physical_expression":physical,"legal_rows":legal,"expanded_partial_rows":fit.expanded,"unique_cared_rows":fit.table.len(),
        "on_rows":fit.table.values().filter(|&&v|v).count(),"dontcare_rows":dc,"counterexamples":bad,
        "authority":["phase40 predicate basis","semantic predicate projection","direct-FSM selected guards","legal product"],
        "binding_cache_used":false,"protocol_names_used_for_discovery":false}),
    )
}
