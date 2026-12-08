//! Recompute projected predicates and the certificates whose prerequisites are available.
use super::{Context, Operation, Result};
use crate::{
    event_relation::write_json,
    semantic_json::{items, truthy},
};
use serde_json::{Value, json};
use std::path::Path;

const ROLES: [(&str, &str, Operation); 5] = [
    (
        "control_branch_roles",
        "control_factorization",
        Operation::ControlBranches {
            max_features: Some(6),
        },
    ),
    (
        "direct_state_advance_role",
        "direct_state_recurrence",
        Operation::DirectAdvance,
    ),
    ("shift_clock_role", "shift_quotient", Operation::ShiftClock),
    (
        "shared_counter_increment_role",
        "shared_counter",
        Operation::SharedIncrement,
    ),
    (
        "event_latch_residual_clear_role",
        "shared_counter",
        Operation::ClearLatch,
    ),
];
const PROJECTION: &str = "semantic_predicate_projection";

pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once(PROJECTION).chain(ROLES.into_iter().map(|(name, _, _)| name))
}
pub(super) fn emit_role(ctx: &Context, name: &str) -> Result<Value> {
    let (_, _, operation) = ROLES
        .into_iter()
        .find(|(role, _, _)| *role == name)
        .ok_or_else(|| format!("unknown architecture role {name}"))?;
    let result = ctx.execute(operation)?;
    crate::event_relation::write_json_file(
        &ctx.root
            .join("build/generated_certificates")
            .join(format!("{name}.json")),
        &result,
    )?;
    Ok(result)
}

pub(crate) struct Inputs {
    pub phase: Result<(Value, String)>,
    pub legal: Value,
    pub quotient: Value,
}
pub(crate) fn generate(
    root: &Path,
    config: &Path,
    inputs: Inputs,
) -> Result<Vec<(&'static str, Value)>> {
    let ctx = Context {
        phase_input: inputs.phase.into(),
        legal_input: Ok(inputs.legal).into(),
        quotient_input: Ok(inputs.quotient).into(),
        ..Context::new(root, config)
    };
    let out = root.join("build/generated_certificates");
    let projection = match ctx.basis(false) {
        Ok(v) => v,
        Err(reason) => {
            let arch = ctx.read("architecture_ir_v16_stage3_seedless.json")?;
            if !items(&arch["physical_state"])
                .iter()
                .any(|r| truthy(&r["requires_phase_split_realization"]))
            {
                return Err(reason);
            }
            json!({"version":"bio2rtl-semantic-predicate-projection-v1","status":"N_A","reason":format!("phase-split conservative fallback: {reason}"),"requires_phase_split_realization":true})
        }
    };
    write_json(&out.join(format!("{PROJECTION}.json")), &projection)?;
    let mut rows = vec![(PROJECTION, projection)];
    for (name, pre, operation) in ROLES {
        let result = if ctx.cert(pre)?["status"] == "PASS" {
            ctx.execute(operation)
        } else {
            Err(format!("{pre}.json not PASS"))
        };
        let cert=result.unwrap_or_else(|reason|json!({"version":"bio2rtl-post-architecture-role-v1","status":"N_A","reason":reason}));
        write_json(&out.join(format!("{name}.json")), &cert)?;
        rows.push((name, cert));
    }
    Ok(rows)
}
