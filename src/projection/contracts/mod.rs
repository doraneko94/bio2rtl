//! Generate technology-neutral sequential and combinational component contracts.
mod basic;
mod control;
mod counter;
mod event;
mod manifest;
mod natural;
mod pipeline;
mod sequential;
mod shift;
use super::{Context, Result, bindings::Binding, predicates};
use crate::{
    boolean::proof::input_names,
    semantic_json::{int, items, name, truthy},
    semantic_literal::repr,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
fn unique(nets: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = Set::new();
    nets.into_iter()
        .filter(|n| seen.insert(n.clone()))
        .collect()
}
fn strings(v: &Value) -> Result<Vec<String>> {
    items(v).iter().map(|v| Ok(name(v)?.to_owned())).collect()
}
#[derive(Deserialize)]
#[serde(tag = "generator", rename_all = "snake_case")]
pub(super) enum Generator {
    Manifest {
        #[serde(default)]
        write: bool,
    },
    QuotientStateBank,
    FactorizedControl {
        control_encoding_plan: Value,
    },
    SingleStateRecurrence {
        control_encoding_plan: Value,
    },
    SharedCounterLatch {
        control_encoding_plan: Value,
    },
    BoundBooleanDag {
        component: String,
    },
    StaticQuiescentGpio,
    ModuloStateRecurrence,
    LoadHoldBanks,
    NaturalEventState {
        #[serde(default)]
        python_types: bool,
    },
    NaturalAsyncLatch,
    SchedulerEventDetector,
}
impl Context<'_> {
    fn key(&self, component: &str) -> Result<&Value> {
        self.keys()?
            .get(component)
            .ok_or_else(|| format!("{component} selector absent"))
    }
    fn hash_file(&self, path: &str) -> Result<String> {
        if path == "semantic/phase40.ir.json" {
            return Ok(self.phase_input()?.1.clone());
        }
        crate::file_hash::sha256(&self.root.join("build").join(path)).map_err(|e| e.to_string())
    }
    pub(super) fn lower_component(&self, g: Generator) -> Result<Value> {
        match g {
            Generator::NaturalEventState { python_types } => self.event_storage(python_types),
            Generator::FactorizedControl {
                control_encoding_plan,
            } => self.factorized_control(&control_encoding_plan),
            Generator::QuotientStateBank => self.shift_contract(),
            Generator::SingleStateRecurrence {
                control_encoding_plan,
            } => self.oe_contract(&control_encoding_plan),
            Generator::SharedCounterLatch {
                control_encoding_plan,
            } => self.shared_counter(&control_encoding_plan),
            Generator::Manifest { write } => self.manifest(write),
            Generator::BoundBooleanDag { component } => self.bound(&component),
            Generator::StaticQuiescentGpio => self.constants(),
            Generator::ModuloStateRecurrence => self.direct_component(),
            Generator::LoadHoldBanks => self.hold_component(),
            Generator::NaturalAsyncLatch => self.async_latch(),
            Generator::SchedulerEventDetector => self.event_component(),
        }
    }
}
