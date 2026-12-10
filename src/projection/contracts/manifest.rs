//! Discover applicable lowerings and verify that each recovered state has one owner.
use super::*;
use serde::Serialize;
#[derive(Serialize)]
struct Entry {
    component_class: &'static str,
    generator: &'static str,
    claims_physical_roles: Set<String>,
    claims_proofs: Set<String>,
    claims_non_dff_roles: Set<String>,
    discovery_reason: &'static str,
}
impl Entry {
    fn new(component: &'static str, generator: &'static str) -> Self {
        Self {
            component_class: component,
            generator,
            discovery_reason: generator,
            claims_physical_roles: Set::new(),
            claims_proofs: Set::new(),
            claims_non_dff_roles: Set::new(),
        }
    }
    fn reason(mut self, why: &'static str) -> Self {
        self.discovery_reason = why;
        self
    }
}
fn selected(states: &[Value], f: impl Fn(&Value) -> bool) -> Result<Set<String>> {
    states
        .iter()
        .filter(|x| f(x))
        .map(|x| name(&x["role"]).map(str::to_owned))
        .collect()
}
fn coverage(
    states: &[Value],
    components: &[Entry],
    get: impl Fn(&Entry) -> &Set<String>,
) -> (Vec<String>, Value, Vec<String>, Value) {
    let all = states
        .iter()
        .map(|s| s["role"].as_str().unwrap_or("None").to_owned())
        .collect::<Vec<_>>();
    let mut owners: Map<String, Vec<&str>> = Map::new();
    for c in components {
        for role in get(c) {
            owners
                .entry(role.clone())
                .or_default()
                .push(c.component_class);
        }
    }
    let missing = all
        .iter()
        .filter(|r| !owners.contains_key(*r))
        .cloned()
        .collect();
    let multiple = owners
        .iter()
        .filter(|(_, v)| v.len() != 1)
        .collect::<Map<_, _>>();
    (all, json!(owners), missing, json!(multiple))
}
impl Context<'_> {
    pub(super) fn manifest(&self, write: bool) -> Result<Value> {
        let arch = self.read("architecture_ir_v16_stage3_seedless.json")?;
        let phase = self.phase()?;
        let ps = items(&arch["physical_state"]);
        let ns = items(&arch["non_dff_state"]);
        let mut cs = Vec::new();
        if truthy(&phase["scheduler_detectors"]) {
            cs.push(
                Entry::new("event_detectors", "scheduler_event_detector")
                    .reason("phase40.scheduler_detectors non-empty"),
            );
        }
        if self.root.join("build/semantic/legal_product.json").exists() {
            self.legal_product()?;
        }
        if items(&phase["storage_optimization"]["register_storage"])
            .iter()
            .any(|r| r["kind"] == "GPIO" && r["storage_kind"] == "CONST")
        {
            cs.push(
                Entry::new("static_quiescent_gpio", "static_quiescent_gpio")
                    .reason("phase40 storage proof establishes constant GPIO register value"),
            );
        }
        let event = selected(ps, |r| {
            r["proof"] == "phase_ir_natural_storage" && r["clock_domain"] == "EVENT_ONLY"
        })?;
        if !event.is_empty() {
            let mut e = Entry::new("natural_event_state", "natural_event_state").reason(
                "unoptimized phase_ir natural storage with canonical EVENT_ONLY update domain",
            );
            e.claims_physical_roles = event.clone();
            cs.push(e);
        }
        let asynchronous = selected(ns, |r| {
            matches!(
                r["proof"].as_str(),
                Some(
                    "phase_ir_detector_free_async_recurrence"
                        | "phase_ir_event_free_hidden_state_exact_quotient"
                )
            )
        })?;
        if !asynchronous.is_empty() {
            let mut e=Entry::new("natural_async_latch","natural_async_latch").reason("detector-free input-reactive one-bit recurrence proved SET/RESET/HOLD with no TOGGLE");
            e.claims_non_dff_roles = asynchronous;
            cs.push(e);
        }
        let proved = |name: &str| -> Result<bool> {
            let v = self.cert(name)?;
            Ok(v["status"] == "PASS" && !truthy(&v["counterexamples"]))
        };
        let with_proof = |proof: &'static str,
                          comp: &'static str,
                          generator: &'static str|
         -> Result<Option<Entry>> {
            if !proved(proof)? {
                return Ok(None);
            }
            let roles = selected(ps, |r| r["proof"] == proof)?;
            if roles.is_empty() {
                return Ok(None);
            }
            let mut e = Entry::new(comp, generator);
            e.claims_proofs.insert(proof.into());
            e.claims_physical_roles = roles;
            Ok(Some(e))
        };
        cs.extend(with_proof(
            "control_factorization",
            "phase_factorized_control",
            "factorized_control",
        )?);
        for component in ["recovered_predicate_network", "observation_tx_selector"] {
            match self.combinational_binding(component) {
                Ok(b) if truthy(&b) => cs.push(Entry::new(component, "bound_boolean_dag")),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        if let Some(mut e) = with_proof(
            "shared_counter",
            "shared_counter_and_event_latch",
            "shared_counter_latch",
        )? {
            e.claims_non_dff_roles = selected(ns, |r| {
                r["implementation_class"] == "cross_coupled_latch_candidate"
            })?;
            cs.push(e);
        }
        cs.extend(with_proof(
            "shift_quotient",
            "shift_observation_quotient",
            "quotient_state_bank",
        )?);
        if proved("direct_state_recurrence")? {
            let cert = self.cert("direct_state_recurrence")?;
            let roles = selected(ps, |r| r["semantic_source"] == cert["semantic_source"])?;
            if !roles.is_empty() {
                let mut e = Entry::new("direct_protocol_state", "modulo_state_recurrence");
                e.claims_physical_roles = roles;
                e.claims_proofs.insert("direct_state_recurrence".into());
                cs.push(e);
            }
        }
        if let Ok(shape) = self.bank_shapes() {
            let roles = items(&shape["banks"])
                .iter()
                .filter_map(|b| {
                    let n = b["architecture_role"].as_str()?;
                    (b["clock_domain"] != "EVENT_ONLY" && !event.contains(n)).then(|| n.to_owned())
                })
                .collect::<Set<_>>();
            if !roles.is_empty() {
                let mut e = Entry::new("selector_snapshot_gpio_payload", "load_hold_banks")
                    .reason("architecture/proof-discovered load-hold bank shapes");
                e.claims_proofs = ps
                    .iter()
                    .filter(|r| r["role"].as_str().is_some_and(|n| roles.contains(n)))
                    .filter_map(|r| {
                        r["proof"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                    })
                    .collect();
                e.claims_physical_roles = roles;
                cs.push(e);
            }
        }
        cs.extend(with_proof(
            "oe_recurrence",
            "open_drain_oe_recurrence",
            "single_state_recurrence",
        )?);
        let (physical, claimed, missing, duplicated) =
            coverage(ps, &cs, |c| &c.claims_physical_roles);
        let (non, nc, nm, nd) = coverage(ns, &cs, |c| &c.claims_non_dff_roles);
        let pass = missing.is_empty() && nm.is_empty() && !truthy(&duplicated) && !truthy(&nd);
        let manifest = json!({"version":"bio2rtl-semantic-component-manifest-v1","status":if pass{"PASS"}else{"NEEDS_GENERIC_FALLBACK"},"components":cs,
            "coverage":{"physical_roles":physical,"claimed":claimed,"uncovered":missing,"duplicated":duplicated,"non_dff_roles":non,"non_dff_claimed":nc,"non_dff_uncovered":nm,"non_dff_duplicated":nd},
            "fixed_component_count_required":false,"protocol_names_used_for_discovery":false});
        if write {
            crate::event_relation::write_json(
                &self.root.join("build/semantic_component_manifest.json"),
                &manifest,
            )?;
        }
        Ok(manifest)
    }
}
