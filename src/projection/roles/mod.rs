//! Synthesize enable and branch conditions over reachable program transitions.
mod branch;
mod clear;
mod clock;
mod increment;
pub(super) use branch::{anchors, branches};
pub(super) use clock::shift;
pub(super) use increment::increment;
mod fit;
mod predicate;
mod samples;
use super::{Context, Result};
pub(super) use clear::discover as clear_latch;
pub(crate) use predicate::{LabeledEdge, Role, RoleInputs};
pub(super) use predicate::{direct, fit_samples, prepare_samples, synthesize};
pub(super) use samples::{GuardIndex, guard_values};
use serde_json::Value;
pub(super) fn sample_rows(ctx: &Context, event: Option<&str>) -> Result<Value> {
    serde_json::to_value(samples::samples(ctx, event)?).map_err(|e| e.to_string())
}
pub(super) fn source_phases(
    ctx: &Context,
    event: &str,
) -> Result<std::collections::BTreeSet<&'static str>> {
    Ok(samples::samples(ctx, Some(event))?
        .into_iter()
        .map(|r| r.phase)
        .collect())
}
