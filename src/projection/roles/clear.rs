//! Derive a safe, clock-low clear condition on every legal row with a live event latch.
use super::{Context, Result, fit, predicate, samples};
use crate::semantic_json::{items, name, truthy};
use serde_json::{Value, json};

fn conjunction(values: impl Iterator<Item = Option<bool>>) -> Option<bool> {
    let mut result = Some(true);
    for v in values {
        match v {
            Some(false) => return Some(false),
            None => result = None,
            _ => {}
        }
    }
    result
}
pub(in crate::projection) fn discover(ctx: &Context) -> Result<Value> {
    const VER: &str = "bio2rtl-latch-residual-clear-role-v3";
    let failure = |why: String| json!({"version":VER,"status":"FAIL","reason":why});
    let Some((source, _, _)) = ctx.latch(None)? else {
        return Ok(json!({"version":VER,"status":"N_A","reason":"no unique 1-bit non-DFF state"}));
    };
    let phase = ctx.phase()?;
    let basis = predicate::basis(phase)?;
    let rules = items(&phase["update_rules"])
        .iter()
        .filter(|r| {
            r["target"] == source
                && r["event_class"] == "PHEVT_RISE"
                && truthy(&r["materialize"])
                && r["outcome"] == json!(["CONST", 0])
        })
        .collect::<Vec<_>>();
    let [rule] = rules.as_slice() else {
        return Ok(failure(format!(
            "unique phase clear rule not found ({})",
            rules.len()
        )));
    };
    let projected = predicate::projections(ctx)?;
    let guards = items(&rule["enable"])
        .iter()
        .map(|g| Ok((name(&g["basis"])?, truthy(&g["polarity"]))))
        .collect::<Result<Vec<_>>>()?;
    let candidates = guards
        .iter()
        .enumerate()
        .filter(|(_, (id, _))| {
            projected.contains_key(*id)
                && basis.get(*id) != Some(&json!(["EQ", ["REG", source], ["CONST", 0]]))
        })
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let polarity = guards
        .iter()
        .copied()
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut rows = Vec::new();
    let mut undetermined = 0;
    for row in samples::samples(ctx, Some("PHEVT_RISE"))? {
        if row.phase != "L" || row.semantic.get(&source).copied().unwrap_or(0) == 0 {
            continue;
        }
        let lits = guards
            .iter()
            .map(|(pid, _)| {
                Ok(predicate::value(
                    &row,
                    pid,
                    basis
                        .get(*pid)
                        .ok_or_else(|| format!("unknown predicate {pid}"))?,
                )
                .map(|v| v == polarity[pid]))
            })
            .collect::<Result<Vec<_>>>()?;
        if let Some(target) = conjunction(lits.iter().copied()) {
            rows.push((lits, target));
        } else {
            undetermined += 1;
        }
    }
    if rows.is_empty() || undetermined != 0 {
        return Ok(
            json!({"version":VER,"status":"FAIL","reason":"semantic clear guard not fully determined on live-latch legal rows","legal_rows":rows.len(),"undetermined_rows":undetermined}),
        );
    }
    let mut chosen = None;
    for n in 0..=candidates.len() {
        fit::combinations::<()>(candidates.len(), n, |sub| {
            if rows.iter().all(|(lits, target)| {
                conjunction(sub.iter().map(|&i| lits[candidates[i]])) == Some(*target)
            }) {
                let ids = sub
                    .iter()
                    .map(|&i| guards[candidates[i]].0)
                    .collect::<Vec<_>>();
                if chosen.as_ref().is_none_or(|best| &ids < best) {
                    chosen = Some(ids);
                }
            }
            None
        });
        if chosen.is_some() {
            break;
        }
    }
    let Some(ids) = chosen else {
        return Ok(failure("no exact projected guard subset".into()));
    };
    let terms = ids
        .iter()
        .map(|id| {
            if polarity[id] {
                projected[*id].clone()
            } else {
                json!(["NOT", projected[*id]])
            }
        })
        .collect::<Vec<_>>();
    let role = match terms.as_slice() {
        [] => json!(["CONST", 1]),
        [x] => x.clone(),
        _ => json!(["AND", terms]),
    };
    let project = ctx.project()?;
    let clock = crate::interface::input_net(project, &project.clock_source);
    Ok(
        json!({"version":VER,"status":"PASS","role":"event_latch_residual_clear","semantic_source":source,"semantic_rule_id":rule["rule_id"],"event":"PHEVT_RISE","phase":"L",
        "chosen_predicates":ids,"semantic_role_expression":role,"physical_expression":["AND",[["NOT",["VAR",clock]],role]],"clock_low_qualification":clock,
        "live_latch_legal_rows":rows.len(),"semantic_guard_on_rows":rows.iter().filter(|(_,t)|*t).count(),"idempotent_clear_dontcare_policy":"current_latch_zero",
        "counterexamples":[],"authority":["phase40 latch update rule","semantic predicate projection","legal product","idempotent clear relaxation"],"binding_cache_used":false,"protocol_names_used_for_discovery":false}),
    )
}
