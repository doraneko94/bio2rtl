//! Bind proved state and event behavior to the clocks, pins and encoding of each component.
mod event;
mod storage;
use super::{Context, Result, roles};
use crate::{
    boolean::proof::input_names,
    event_relation::write_json,
    recipe_keys,
    semantic_json::{int, items, name, truthy},
    xschem::read_json,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Binding {
    Control,
    OutputEnable,
    Event,
    Shift,
    SharedCounter,
    DirectState,
    LoadHold,
}
fn passed(cert: &Value) -> bool {
    cert["status"] == "PASS" && !truthy(&cert["counterexamples"])
}
fn remove(v: &mut Value, key: &str) {
    if let Some(d) = v.as_object_mut() {
        d.remove(key);
    }
}
fn inputs(expr: &Value) -> Value {
    let mut nets = Set::new();
    input_names(expr, &mut nets);
    json!(nets)
}
impl Context<'_> {
    pub(super) fn combinational_binding(&self, component: &str) -> Result<Value> {
        let key = &self.keys()?[component];
        if component == "observation_tx_selector"
            && let Ok(mut auto) = self.observation_tx()
            && !auto.is_null()
        {
            auto["component_selector"] = key.clone();
            return Ok(auto);
        }
        let mut plan = self.cached_plan(
            "neutral_comb_output_binding_cache",
            &[
                ("component_selector", key),
                ("component_class", &json!(component)),
            ],
        )?;
        if !plan.is_null() {
            plan["resolved_from"] = json!("neutral_comb_output_binding_cache");
            plan["component_selector"] = key.clone();
        }
        Ok(plan)
    }
    pub(super) fn cached_plan(&self, file: &str, filters: &[(&str, &Value)]) -> Result<Value> {
        let p = self.root.join("technology").join(format!("{file}_v1.json"));
        if !p.exists() {
            return Ok(Value::Null);
        }
        let entries: Value = read_json(&p)?;
        Ok(items(&entries["entries"])
            .iter()
            .find(|r| filters.iter().all(|(k, v)| r[*k] == **v))
            .map_or(Value::Null, |r| r["plan"].clone()))
    }
    fn component_plan(&self, component: &str, cache: &str) -> Result<Value> {
        let mut p = self.binding(component, cache)?;
        if !p.is_null() {
            p["component_selector"] = self.keys()?[component].clone();
            p["resolved_from"] = json!(format!("neutral_{cache}_interface_binding_cache"));
        }
        Ok(p)
    }
    fn control_plan(&self, include_roles: bool) -> Result<Value> {
        let key = json!(recipe_keys::control_selector(self.root)?);
        let mut base = self.cached_plan(
            "neutral_interface_binding_cache",
            &[
                ("kind", &json!("phase_factorized_control")),
                ("semantic_selector", &key),
            ],
        )?;
        if base.is_null() {
            return Ok(base);
        }
        base["resolved_from"] = json!("neutral_interface_binding_cache");
        base["semantic_selector"] = key;
        if !include_roles {
            return Ok(base);
        }
        let current = self.cert("control_branch_roles").ok();
        let cached = if let Some(cert) = current
            && cert["status"] == "PASS"
            && roles::anchors(self).is_ok_and(|a| a == cert["proof_anchor"])
        {
            Some(cert)
        } else {
            None
        };
        let role = match cached {
            Some(v) => Some(v),
            None => match roles::branches(self, 6) {
                Ok(v) => {
                    write_json(
                        &self
                            .root
                            .join("build/generated_certificates/control_branch_roles.json"),
                        &v,
                    )?;
                    Some(v)
                }
                Err(_) => None,
            },
        };
        if let Some(role) = role
            && role["status"] == "PASS"
            && items(&role["proofs"])
                .iter()
                .all(|r| !truthy(&r["counterexamples"]))
        {
            base["branch_roles"] = role["branch_roles"].clone();
            base["helpers"] = json!([]);
            base["branch_role_certificate"] =
                json!("build/generated_certificates/control_branch_roles.json");
            base["resolved_from"] =
                json!("bank naming/clock/reset plan + legal-domain auto branch roles");
        }
        Ok(base)
    }
    fn shift_plan(&self, include_roles: bool) -> Result<Value> {
        let mut base = self.component_plan("shift_observation_quotient", "shift")?;
        if !base.is_null()
            && include_roles
            && let Ok(role) = roles::shift(self)
            && passed(&role)
        {
            let gate = &mut base["clock_gate"];
            gate["enable_expression"] = role["expression"].clone();
            remove(gate, "enable");
            gate["enable_role"] = json!("shift_clock_enable");
            gate["enable_role_certificate"] =
                json!("build/generated_certificates/shift_clock_role.json");
            base["resolved_from"] =
                json!("encoding/interface plan + legal-domain shift-clock role");
        }
        Ok(base)
    }
    fn counter_plan(&self, include_roles: bool) -> Result<Value> {
        let mut base = self.component_plan("shared_counter_and_event_latch", "shared_counter")?;
        if base.is_null() || !include_roles {
            return Ok(base);
        }
        if let Ok(role) = roles::increment(self)
            && passed(&role)
        {
            if let Some(layout) = &self.increment_layout {
                layout.get_or_init(|| role["abstract_expression"].clone());
            }
            let e = &role["physical_expression"];
            base["increment_enable_expression"] = e.clone();
            base["increment_enable_inputs"] = inputs(e);
            base["increment_role_certificate"] =
                json!("build/generated_certificates/shared_counter_increment_role.json");
            base["resolved_from"] =
                json!("counter/latch naming-retiming plan + legal-domain increment role");
            remove(&mut base, "increment_enable");
        }
        if let Ok(role) = roles::clear_latch(self)
            && passed(&role)
        {
            let e = &role["physical_expression"];
            base["residual_latch_clear_expression"] = e.clone();
            base["residual_latch_clear_inputs"] = inputs(e);
            base["residual_latch_clear_role_certificate"] =
                json!("build/generated_certificates/event_latch_residual_clear_role.json");
            base["resolved_from"] = json!(format!(
                "{} + legal-domain residual latch-clear role",
                name(&base["resolved_from"])?
            ));
            remove(&mut base, "residual_latch_clear");
        }
        Ok(base)
    }
    fn direct_plan(&self, include_roles: bool) -> Result<Value> {
        let mut base = self.component_plan("direct_protocol_state", "direct_state")?;
        if !base.is_null()
            && include_roles
            && let Ok(role) = roles::direct(self)
            && passed(&role)
        {
            let e = &role["physical_expression"];
            base["advance_expression"] = e.clone();
            base["advance_inputs"] = inputs(e);
            base["advance_role_certificate"] =
                json!("build/generated_certificates/direct_state_advance_role.json");
            base["resolved_from"] =
                json!("state naming/clock plan + legal-domain direct-state advance role");
        }
        Ok(base)
    }
    pub(super) fn interface_binding(&self, b: Binding, roles: bool) -> Result<Value> {
        match b {
            Binding::Control => self.control_plan(roles),
            Binding::Shift => self.shift_plan(roles),
            Binding::SharedCounter => self.counter_plan(roles),
            Binding::DirectState => self.direct_plan(roles),
            Binding::Event => self.event_plan(),
            Binding::OutputEnable => self.oe_plan(),
            Binding::LoadHold => self.hold_plan(),
        }
    }
}
