//! Derive proven load enables and data sources for selector, snapshot, and GPIO storage banks.
mod payload;
mod samples;
use super::observation::{Mirror, mirrors};
use super::{Files, Map, Proof, Result, Value, int, items, name, names};
use crate::architecture::storage::capture;
use crate::semantic_json::ints;
use samples::Domain;
use serde_json::json;
use std::collections::BTreeSet as Set;
pub(super) const VERSION: &str = "bio2rtl-load-hold-semantic-recurrence-v1";
pub(super) fn discover(f: &Files) -> Proof<Value> {
    let phase = f.phase.value()?;
    let q = f.quotient.value()?;
    let tab = f.read("semantic/directfsm_table.json")?;
    let lp = f.legal.value()?;
    let stor = f.cert("storage_relations")?;
    let proj = f.cert("observation_source_projection")?;
    let ctrl = f.cert("control_factorization")?;
    let snap = f.cert("observation_snapshot")?;
    let na = |reason: &str| json!({"version":VERSION,"status":"N_A","reason":reason});
    if [&stor, &proj, &ctrl, &snap]
        .iter()
        .any(|r| r["status"] != "PASS")
    {
        return Ok(na("required proofs not PASS"));
    }
    let mirrors = mirrors(&stor)?;
    let info = &stor["gpio_mirror_fusion"];
    let selector = name(&info["selector_context_candidate"])?;
    if mirrors.is_empty() || selector.is_empty() {
        return Ok(na("no mirror/selector specialization"));
    }
    let domain = Domain::new(q, &tab, lp, &ctrl, info)?;
    let event = domain.event;
    let term = name(&info["terminal_count_source"])?;
    let width = items(&info["payload_bits"]).len();
    let sample_bit = int(&info["sampled_input_bit"])?;
    let shift = name(&info["shift_source"])?;
    let signature = json!({"kind":"serial_capture_lsb_first_2bit","sampled_input_bit":sample_bit,"shift_source":shift,"shift_bit":0,"width":width});
    let mut selector_rules = Vec::new();
    for r in items(&phase["update_rules"])
        .iter()
        .filter(|r| r["target"] == selector && r["event_class"] == event)
    {
        if width == 2
            && let Some((s, b)) = capture(&r["outcome"])?
            && s == shift
            && b == sample_bit
        {
            selector_rules.push(r);
        }
    }
    let [sr] = selector_rules.as_slice() else {
        let ids = selector_rules
            .iter()
            .map(|r| r["rule_id"].clone())
            .collect::<Vec<_>>();
        return Err(format!(
            "expected unique selector serial-capture rule, got {}",
            crate::semantic_literal::repr(&json!(ids))
        )
        .into());
    };
    let stids = names(&sr["source_transition_ids"])?.into_iter().collect();
    let sc = domain.classes(&stids)?;
    let (si, sctrl) = domain.metadata(&sc)?;
    let ext = ints(&proj["external_input_selector_values"])?;
    let relax = &snap["safe_update_relaxation"];
    if relax["status"] != "PASS" {
        return Err("observation snapshot relaxation proof unavailable".into());
    }
    let rtids = items(&relax["transition_ids"])
        .iter()
        .map(|v| name(v).map(str::to_owned))
        .collect::<Result<Set<_>>>()?;
    if rtids.is_empty() {
        return Err("snapshot relaxation has empty transition provenance".into());
    }
    let rc = domain.classes(&rtids)?;
    let (ri, rctrl) = domain.metadata(&rc)?;
    let actions = payload::actions(phase, &tab, info, &domain, &mirrors)?;
    let samples = domain.samples()?;
    let direct = if f
        .build
        .join("generated_certificates/direct_state_recurrence.json")
        .exists()
    {
        f.cert("direct_state_recurrence")?
    } else {
        Value::Null
    };
    let mut pref = vec![term, selector];
    if direct["status"] == "PASS"
        && let Some(ds) = direct["semantic_source"].as_str()
        && !ds.is_empty()
        && items(&q["tracked_registers"]).iter().any(|v| v == ds)
    {
        pref.push(ds);
    }
    let terminal = json!({"source":term,"value":int(&info["terminal_value"])?});
    let mut banks = Vec::new();
    banks.push(json!({"role":"selector_context","semantic_source":selector,"width":width,"event":event,"load_semantics":{"kind":"serial_capture","capture":signature,
        "transition_ids":stids,"source_classes":sc,"tracked_invariants":si,"control_states":sctrl,"terminal_counter":terminal,"minimal_load_predicate":domain.synth(&samples,&sc,&pref)?},"data_semantics":signature}));
    let mode = ext
        .first()
        .ok_or("missing external snapshot selector value")?
        .to_string();
    banks.push(json!({"role":"observation_snapshot","semantic_source":proj["observation_register"],"semantic_bits":ints(&proj["snapshot_bits"])?,"event":event,
        "load_semantics":{"kind":"external_snapshot_relaxed","semantic_selector_values":ext,"safe_capture_selector_values":ints(&relax["selector_values"])?,"transition_ids":rtids,
        "source_classes":rc,"tracked_invariants":ri,"control_states":rctrl,"terminal_counter":terminal,"minimal_load_predicate":domain.synth(&samples,&rc,&pref)?},
        "data_semantics":proj["source_by_selector"].get(&mode).ok_or("snapshot source missing at selector value")?}));
    let mut total = 0;
    for a in &actions {
        let m = mirrors
            .iter()
            .rev()
            .find(|m| a["active_payload"] == m.source)
            .ok_or("unknown payload mirror")?;
        let cs = Set::from([int(&a["class"])?]);
        let (inv, control) = domain.metadata(&cs)?;
        let mut data = signature.clone();
        data["invert"] = json!(m.invert);
        data["history_relation"] = json!(m.relation);
        total += int(&a["context_checks"])?;
        banks.push(json!({"role":"gpio_payload","semantic_source":m.source,"semantic_bits":(m.lo..=m.hi).collect::<Vec<_>>(),"event":event,
            "load_semantics":{"kind":"selector_commit","selector_register":selector,"selector_values":[a["selector_value"]],"commit_class":a["class"],"tracked_invariants":inv,
            "control_states":control,"terminal_counter":terminal,"context_checks":a["context_checks"],"minimal_load_predicate":domain.synth(&samples,&cs,&pref)?},"data_semantics":data}));
    }
    Ok(
        json!({"version":VERSION,"status":"PASS","banks":banks,"payload_selector_actions":actions,"payload_exhaustive_checks":total,
        "authority":["phase40.update_rules","behavioral_quotient","directfsm_table","legal_product","storage_relations","observation_source_projection","observation_snapshot.safe_update_relaxation","control_factorization"],
        "physical_recipe_used":false,"interface_binding_cache_used":false,"protocol_names_used_for_discovery":false}),
    )
}
