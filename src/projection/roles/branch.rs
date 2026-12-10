//! Distinguish alternative control transitions with proved predicates and shared-count tests.
use super::{Context, Result, fit, predicate, samples};
use crate::{
    file_hash::sha256,
    semantic_json::{int, items, name, truthy},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};

enum Atom {
    Basis(Value),
    Count { source: String, value: i64 },
}
struct Candidate {
    id: String,
    physical: Value,
    atom: Atom,
}
fn counter_atoms(ctx: &Context, phase: &str) -> Result<Vec<Candidate>> {
    let cert = ctx.cert("shared_counter_index_projection")?;
    let rel = &cert["relations_by_phase"][phase];
    if cert["status"] != "PASS" || truthy(&cert["counterexamples"]) || !truthy(rel) {
        return Ok(Vec::new());
    }
    let width = usize::try_from(int(&cert["physical_counter_width"])?)
        .map_err(|_| "negative counter width")?;
    let spec = ctx.binding("shared_counter_and_event_latch", "shared_counter")?;
    let bits = items(&spec["counter_bits"]);
    if bits.len() != width {
        return Ok(Vec::new());
    }
    let size = 1i64
        .checked_shl(width as u32)
        .filter(|n| *n > 0)
        .ok_or("unrepresentable shared-counter domain")?;
    let off = int(&rel["offset_mod"])?.rem_euclid(size);
    let source = name(&cert["semantic_count_source"])?;
    let mut result = Vec::new();
    for v in 0..size {
        let physical = (v - off).rem_euclid(size);
        let terms = bits
            .iter()
            .enumerate()
            .map(|(i, b)| {
                json!([
                    "VAR",
                    b[if physical >> i & 1 == 1 {
                        "net"
                    } else {
                        "complement"
                    }]
                ])
            })
            .collect::<Vec<_>>();
        let expr = if terms.len() == 1 {
            terms[0].clone()
        } else {
            json!(["AND", terms])
        };
        result.push(Candidate {
            id: format!("SHARED_{source}_EQ_{v}_{phase}"),
            physical: expr,
            atom: Atom::Count {
                source: source.into(),
                value: v,
            },
        });
    }
    Ok(result)
}

pub(in crate::projection) fn branches(ctx: &Context, max_features: i64) -> Result<Value> {
    const VER: &str = "bio2rtl-control-branch-role-discovery-v1";
    let status = |st: &str, why: &str| json!({"version":VER,"status":st,"reason":why});
    let ctrl = ctx.cert("control_factorization")?;
    if ctrl.is_null() {
        return Ok(status("N_A", "no control factorization proof"));
    }
    if ctrl["status"] != "PASS" {
        return Ok(status("N_A", "control proof not PASS"));
    }
    let plan = crate::recipe_keys::encoding_plan(ctx.root)?;
    if !truthy(&plan) {
        return Ok(status("FAIL", "no control encoding plan"));
    }
    let codes = super::super::predicates::control_codes(&ctrl, &plan)?;
    let basis = predicate::basis(ctx.phase()?)?;
    let projected = predicate::projections(ctx)?;
    let mut groups: Map<_, Map<i64, Set<i64>>> = Map::new();
    for r in items(&ctrl["semantic_transition_relation"]) {
        if let Some(ev @ ("PHEVT_RISE" | "PHEVT_FALL")) = r["event"].as_str() {
            groups
                .entry(ev)
                .or_default()
                .entry(int(&r["source_state"])?)
                .or_default()
                .insert(int(&r["next_state"])?);
        }
    }

    let mut roles = Map::from([("rise", Vec::new()), ("fall", Vec::new())]);
    let mut proofs = Vec::new();
    let mut families = Vec::new();
    for (ev, mut states) in groups {
        states.retain(|_, next| next.len() > 1);
        if states.is_empty() {
            continue;
        }
        let rise = ev == "PHEVT_RISE";
        let (bank, phase) = if rise { ("rise", "L") } else { ("fall", "H") };
        let code = |st: &i64| {
            codes
                .get(st)
                .map(|&(r, f)| if rise { r } else { f })
                .ok_or_else(|| format!("unknown control state {st}"))
        };
        let mut candidates = projected
            .iter()
            .filter_map(|(id, pexpr)| {
                Some(Candidate {
                    id: id.clone(),
                    physical: pexpr.clone(),
                    atom: Atom::Basis(basis.get(id)?.clone()),
                })
            })
            .collect::<Vec<_>>();
        candidates.extend(counter_atoms(ctx, phase)?);
        let ids = candidates.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        let expressions = candidates
            .iter()
            .map(|a| (a.id.clone(), a.physical.clone()))
            .collect();
        let mut rows_by_state = Map::<_, Map<_, usize>>::new();
        samples::for_each(ctx, Some(ev), |r| {
            if let Some(src) = r.control_state
                && r.phase == phase
                && states.contains_key(&src)
            {
                let vals = candidates
                    .iter()
                    .map(|a| match &a.atom {
                        Atom::Basis(e) => predicate::value(&r, &a.id, e),
                        Atom::Count { source, value } => r.semantic.get(source).map(|v| v == value),
                    })
                    .collect::<Vec<_>>();
                let next = code(&r.next_control_state.ok_or("missing next control state")?)?;
                *rows_by_state
                    .entry(src)
                    .or_default()
                    .entry((vals, next))
                    .or_default() += 1;
            }
            Ok(())
        })?;
        for (src, next_states) in states {
            let target_codes = next_states.iter().map(code).collect::<Result<Set<_>>>()?;
            families.push(json!({"event":ev,"source_state":src,"next_states":next_states}));
            let rows = rows_by_state.remove(&src).unwrap_or_default();
            let legal_rows: usize = rows.values().sum();
            if rows.is_empty() {
                return Ok(status(
                    "FAIL",
                    &format!("no legal rows for ambiguous family {ev}/{src}"),
                ));
            }
            let width =
                u32::try_from(int(&plan["bits"][bank])?).map_err(|_| "negative control width")?;
            for bit in 0..width {
                let at = |v: i64| v.checked_shr(bit).unwrap_or(0) & 1 != 0;
                if target_codes
                    .iter()
                    .map(|&v| at(v))
                    .collect::<Set<_>>()
                    .len()
                    <= 1
                {
                    continue;
                }
                let mut obs = fit::Observations::new();
                for ((vals, target), count) in &rows {
                    *obs.entry((vals.clone(), at(*target))).or_default() += count;
                }
                let fit = usize::try_from(max_features)
                    .ok()
                    .and_then(|max| fit::fit(&ids, &obs, max));
                let Some(fit) = fit else {
                    return Ok(status(
                        "FAIL",
                        &format!(
                            "no discriminator <= {max_features} features for {ev}/{src}/bit{bit}"
                        ),
                    ));
                };
                let chosen = fit
                    .indexes
                    .iter()
                    .map(|&i| ids[i].clone())
                    .collect::<Vec<_>>();
                let (abstract_expr, dc) = fit::minimize(&chosen, &fit.table)?;
                let physical = fit::substitute(&abstract_expr, &expressions);
                roles.get_mut(bank).unwrap().push(json!({"id":format!("{bank}_s{src}_target_bit{bit}"),"target_code_bit":bit,
                "source_states":[src],"expression":physical,"semantic_features":chosen,"qualified_outside_ambiguous_family":false}));
                proofs.push(json!({"event":ev,"bank":bank,"source_state":src,"next_states":next_states,"target_code_bit":bit,"target_codes":target_codes,
                "chosen_features":chosen,"abstract_expression":abstract_expr,"physical_expression":physical,"legal_rows":legal_rows,
                "unique_cared_rows":fit.table.len(),"dontcare_rows":dc,"expanded_rows":fit.expanded,"counterexamples":[]}));
            }
        }
    }
    let anchor = anchors(ctx)?;
    Ok(
        json!({"version":VER,"status":"PASS","branch_roles":roles,"ambiguous_families":families,"proofs":proofs,
        "authority":["control_factorization semantic transition relation","legal_product","semantic_predicate_projection","shared_counter_index_projection"],
        "proof_anchor":anchor,"binding_cache_used_for_semantics":false,"protocol_names_used_for_discovery":false}),
    )
}

pub(in crate::projection) fn anchors(ctx: &Context) -> Result<Value> {
    let mut anchor = Map::new();
    for (key, file) in [
        (
            "control_factorization",
            "generated_certificates/control_factorization.json",
        ),
        ("legal_product", "semantic/legal_product.json"),
        (
            "semantic_predicate_projection",
            "generated_certificates/semantic_predicate_projection.json",
        ),
        (
            "shared_counter_index_projection",
            "generated_certificates/shared_counter_index_projection.json",
        ),
    ] {
        let path = ctx.root.join("build").join(file);
        let hash = if path.exists() {
            Some(sha256(&path).map_err(|e| e.to_string())?)
        } else {
            None
        };
        anchor.insert(format!("{key}_sha256"), hash);
    }
    Ok(json!(anchor))
}
