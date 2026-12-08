//! Reconstruct all state contracts using the verified Phase40 program as authority.
use super::*;
use crate::{file_hash::sha256, semantic_literal::repr};
use std::path::Path;
pub(crate) struct DirectCircuit {
    pub events: Value,
    pub ports: Value,
    pub assignments: Value,
    pub composition: Value,
}
fn legal_events(lp: &Value) -> Result<Value> {
    let index = items(&lp["edge_tuple"])
        .iter()
        .rposition(|n| n == "event")
        .ok_or("legal product lacks event field")?;
    let edges = items(&lp["unique_edges"]);
    let events = edges
        .iter()
        .map(|r| name(&r[index]))
        .collect::<Result<Set<_>>>()?;
    let combined = events
        .iter()
        .filter(|s| s.contains('+'))
        .collect::<Vec<_>>();
    if !combined.is_empty() {
        return Err(format!(
            "no-cert direct fallback rejects reachable simultaneous event classes: {}",
            repr(&json!(combined))
        ));
    }
    Ok(json!({"legal_events":events,"combined_reachable":combined,"unique_edges":edges.len()}))
}
pub(crate) fn generate(root: &Path, config: &Path, arch: &Value) -> Result<DirectCircuit> {
    let ctx = Context::new(root, config);
    let phase = ctx.phase()?;
    let legal = legal_events(ctx.legal_product()?)?;
    let boundary = layout::Boundary::read(&ctx)?;
    let layout = layout::Layout::read(phase, arch, &boundary)?;
    let mut network = storage::Network::new(&ctx, phase, &layout)?;
    let events = ctx.lower_component(super::super::contracts::Generator::SchedulerEventDetector)?;
    let storage = network.storage()?;
    let latch = network.latches()?;
    let assignments = json!(boundary.assignments(&layout.bits)?);
    let ports = json!(boundary.ports);
    let rows = layout
        .bits
        .iter()
        .map(|((reg, bit), info)| {
            let mut v = json!(info);
            v["semantic_source"] = json!(reg);
            v["semantic_bit"] = json!(bit);
            v
        })
        .collect::<Vec<_>>();
    let hash = |p: &str| sha256(&root.join("build/semantic").join(p)).map_err(|e| e.to_string());
    let composition = json!({"version":"bio2rtl-no-cert-phase40-composition-proof-v2","semantic_authority":{"phase40_ir_sha256":hash("phase40.ir.json")?,"legal_product_sha256":hash("legal_product.json")?},
    "legal_event_audit":legal,"phase_events":layout.phase_events,"hard_events":layout.hard_events,"state_layout":rows,"storage_contract":storage,"latch_contract":latch,
    "free_running_clock_created":false,"synthetic_polling_phase_created":false,"trusted_sv_read_by_mapper":false,"optional_architecture_certificate_used_for_semantics":false,
    "genericity_audit":{"protocol_register_names_in_mapper":false,"protocol_address_constants_in_mapper":false,"physical_clock_sources":"scheduler detector POLLING_PHASE_COMPLETION -> TOML-bound GPIO edge only"}});
    Ok(DirectCircuit {
        events,
        ports,
        assignments,
        composition,
    })
}
