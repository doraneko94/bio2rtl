//! Trace the SSA inputs of GPIO effects and control decisions back to their definitions.
use crate::lower::{IrBlock, OpKind};
use crate::ssa::Namespace;
use crate::ssa_opt::{used_values, versioned_base};
use crate::state_recovery::Recovery;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct Root {
    pub block_id: usize,
    pub address: Option<u64>,
    pub kind: OpKind,
    pub values: BTreeSet<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct ObservableCone {
    pub roots: Vec<Root>,
    pub root_values: BTreeSet<String>,
    pub live_values: BTreeSet<String>,
    pub live_definition_values: BTreeSet<String>,
    pub live_state_phi_destinations: BTreeSet<String>,
    pub dead_state_phi_destinations: BTreeSet<String>,
    pub live_stack_families: BTreeSet<String>,
    pub dead_stack_families: BTreeSet<String>,
    pub live_register_families: BTreeSet<String>,
    pub dead_register_families: BTreeSet<String>,
}

pub fn trace(blocks: &[IrBlock], recovered: &Recovery) -> Result<ObservableCone, String> {
    let mut cone = ObservableCone::default();
    let mut definitions = BTreeMap::new();
    for block in blocks {
        for op in &block.ops {
            if let Some(dst) = op.dst.as_deref()
                && versioned_base(dst).is_some()
                && definitions.insert(dst, op).is_some()
            {
                return Err(format!("duplicate SSA definition {dst}"));
            }
            use OpKind::*;
            if matches!(
                op.kind,
                GpioWrite | GpioSet | GpioClearN | GpioDirSet | GpioDirClear | GpioMask | Branch
            ) {
                let values: BTreeSet<_> = used_values(op).map(str::to_owned).collect();
                cone.root_values.extend(values.iter().cloned());
                cone.roots.push(Root {
                    block_id: block.id,
                    address: op.address,
                    kind: op.kind,
                    values,
                });
            }
        }
    }
    let mut work: Vec<_> = cone.root_values.iter().map(String::as_str).collect();
    while let Some(value) = work.pop() {
        if !cone.live_values.insert(value.to_owned()) || value.ends_with("_0") {
            continue;
        }
        let op = definitions
            .get(value)
            .ok_or_else(|| format!("missing observable SSA definition {value}"))?;
        cone.live_definition_values.insert(value.to_owned());
        work.extend(used_values(op));
    }

    for family in &recovered.families {
        let mut live = false;
        for &member in &family.members {
            let value = &recovered.phi_nodes[member].destination;
            if cone.live_values.contains(value) {
                live = true;
                cone.live_state_phi_destinations.insert(value.clone());
            } else {
                cone.dead_state_phi_destinations.insert(value.clone());
            }
        }
        let families = match (family.source_kind, live) {
            (Namespace::Register, true) => &mut cone.live_register_families,
            (Namespace::Register, false) => &mut cone.dead_register_families,
            (Namespace::State, true) => &mut cone.live_stack_families,
            (Namespace::State, false) => &mut cone.dead_stack_families,
        };
        families.insert(family.base_name.clone());
    }
    Ok(cone)
}
