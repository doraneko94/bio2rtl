//! Locate sources of observable loop-carried register updates and select storage candidates.
use crate::lower::{IrBlock, IrOp, OpKind};
use crate::observable::ObservableCone;
use crate::ssa::Namespace;
use crate::ssa_opt::{used_values, versioned_base};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LeafKind {
    Zero,
    Stack,
    Livein,
    RegisterOther,
    Const,
    Gpio,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Leaf {
    pub value: String,
    pub kind: LeafKind,
    pub family: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct RegisterUpdate {
    pub family: String,
    pub state_values: Vec<String>,
    pub nonself_sources: BTreeSet<String>,
    pub leaves: Vec<Leaf>,
    pub stack_dependencies: BTreeSet<String>,
    pub register_dependencies: BTreeSet<String>,
    pub has_gpio: bool,
    pub has_constant: bool,
    pub has_livein: bool,
    pub has_unknown: bool,
}

#[derive(Debug, Serialize)]
pub struct Storage {
    pub updates: Vec<RegisterUpdate>,
    pub carrier_candidates: BTreeSet<String>,
    pub true_state_candidates: BTreeSet<String>,
    pub stack_candidates: BTreeSet<String>,
    /// Distinct incoming values of every PHI for each candidate, excluding its own versions.
    pub width_sources: BTreeMap<String, BTreeSet<String>>,
    pub excluded_register_families: BTreeSet<String>,
    pub dead_stack_families: BTreeSet<String>,
    pub unresolved_register_families: BTreeSet<String>,
    pub unknown_values: Vec<(String, String)>,
}

fn incoming(op: &IrOp) -> impl DoubleEndedIterator<Item = &str> {
    op.args
        .iter()
        .filter_map(|arg| arg.split_once('=').map(|(_, value)| value))
}

fn trace<'a>(
    family: &str,
    root: &'a str,
    source: &'a str,
    definitions: &BTreeMap<&str, &'a IrOp>,
    emitted: &mut BTreeSet<&'a str>,
    leaves: &mut Vec<Leaf>,
) {
    // Track the active path, including the destination PHI, while walking in predecessor order.
    enum Visit<'a> {
        Enter(&'a str),
        Leave(&'a str),
    }
    let mut path = BTreeSet::from([root]);
    let mut work = vec![Visit::Enter(source)];
    while let Some(visit) = work.pop() {
        let value = match visit {
            Visit::Leave(value) => {
                path.remove(value);
                continue;
            }
            Visit::Enter(value) => value,
        };
        let base = versioned_base(value);
        let (kind, from) = match (value, base) {
            ("x0", _) => (LeafKind::Zero, None),
            (_, Some((slot, Namespace::State))) => (LeafKind::Stack, Some(slot)),
            (_, Some((reg, _))) if family == reg && path.contains(value) => continue,
            _ if value.ends_with("_0") => (LeafKind::Livein, base.map(|(name, _)| name)),
            (_, Some((reg, Namespace::Register))) if reg != family => {
                (LeafKind::RegisterOther, Some(reg))
            }
            _ if path.contains(value) => continue,
            _ => match definitions.get(value) {
                None => (LeafKind::Unknown, None),
                Some(op) if op.kind == OpKind::Const => (LeafKind::Const, None),
                Some(op) if op.kind == OpKind::GpioRead => (LeafKind::Gpio, None),
                Some(op) => {
                    path.insert(value);
                    work.push(Visit::Leave(value));
                    if op.kind == OpKind::Phi {
                        work.extend(incoming(op).rev().filter(|&v| v != value).map(Visit::Enter));
                    } else {
                        let deps: BTreeSet<_> = used_values(op).collect();
                        work.extend(deps.into_iter().rev().map(Visit::Enter));
                    }
                    continue;
                }
            },
        };
        // For a given family a value has exactly one terminal kind.
        if emitted.insert(value) {
            leaves.push(Leaf {
                value: value.into(),
                kind,
                family: from.map(str::to_owned),
            });
        }
    }
}

pub fn analyze(blocks: &[IrBlock], cone: &ObservableCone) -> Storage {
    let definitions: BTreeMap<_, _> = blocks
        .iter()
        .flat_map(|b| &b.ops)
        .filter_map(|op| Some((op.dst.as_deref()?, op)))
        .collect();
    let mut families: Vec<_> = cone.live_register_families.iter().collect();
    families.sort_by_key(|r| (r.len(), r.as_str()));
    let mut width_sources: BTreeMap<_, BTreeSet<String>> = cone
        .live_stack_families
        .iter()
        .map(|family| (family.clone(), BTreeSet::new()))
        .collect();
    for (destination, op) in &definitions {
        if op.kind == OpKind::Phi
            && let Some((family, Namespace::State)) = versioned_base(destination)
            && let Some(sources) = width_sources.get_mut(family)
        {
            sources.extend(
                incoming(op)
                    .filter(|value| versioned_base(value) != Some((family, Namespace::State)))
                    .map(str::to_owned),
            );
        }
    }
    let mut result = Storage {
        updates: Vec::new(),
        carrier_candidates: BTreeSet::new(),
        true_state_candidates: BTreeSet::new(),
        stack_candidates: cone.live_stack_families.clone(),
        width_sources,
        excluded_register_families: cone.live_register_families.clone(),
        dead_stack_families: cone.dead_stack_families.clone(),
        unresolved_register_families: cone.live_register_families.clone(),
        unknown_values: Vec::new(),
    };
    for family in families {
        let mut update = RegisterUpdate {
            family: family.clone(),
            ..RegisterUpdate::default()
        };
        let mut emitted = BTreeSet::new();
        for value in &cone.live_state_phi_destinations {
            if versioned_base(value) != Some((family.as_str(), Namespace::Register)) {
                continue;
            }
            update.state_values.push(value.clone());
            if let Some(op) = definitions
                .get(value.as_str())
                .filter(|op| op.kind == OpKind::Phi)
            {
                for source in incoming(op).filter(|&s| s != value) {
                    update.nonself_sources.insert(source.into());
                    trace(
                        family,
                        value,
                        source,
                        &definitions,
                        &mut emitted,
                        &mut update.leaves,
                    );
                }
            }
        }
        for leaf in &update.leaves {
            match leaf.kind {
                LeafKind::Stack => {
                    update
                        .stack_dependencies
                        .extend(leaf.family.iter().cloned());
                }
                LeafKind::RegisterOther => {
                    update
                        .register_dependencies
                        .extend(leaf.family.iter().cloned());
                }
                LeafKind::Const | LeafKind::Zero => update.has_constant = true,
                LeafKind::Gpio => update.has_gpio = true,
                LeafKind::Livein => update.has_livein = true,
                LeafKind::Unknown => {
                    update.has_unknown = true;
                    result
                        .unknown_values
                        .push((family.clone(), leaf.value.clone()));
                }
            }
        }
        if update.has_unknown || update.has_livein {
            result.true_state_candidates.insert(family.clone());
        } else {
            result.carrier_candidates.insert(family.clone());
        }
        result.unresolved_register_families.remove(family);
        result.updates.push(update);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phi(dst: &str, sources: &[&str]) -> IrOp {
        IrOp {
            kind: OpKind::Phi,
            dst: Some(dst.into()),
            address: None,
            target: None,
            comment: String::new(),
            args: sources
                .iter()
                .enumerate()
                .map(|(i, v)| format!("BB{i}={v}"))
                .collect(),
        }
    }

    #[test]
    fn width_sources_include_all_joins_and_exclude_all_versions_of_the_same_slot() {
        let block = IrBlock {
            id: 0,
            start: 0,
            successors: vec![],
            predecessors: vec![],
            ops: vec![
                phi("stack_main_p4_2", &["stack_main_p4_0", "x9_1", "x0"]),
                phi(
                    "stack_main_p4_3",
                    &["stack_main_p4_2", "x9_1", "stack_main_m4_0"],
                ),
                phi("stack_main_m4_2", &["stack_main_m4_0", "stack_main_m4_1"]),
                phi("stack_main_p8_3", &["x3_1"]),
            ],
        };
        let cone = ObservableCone {
            live_stack_families: ["stack_main_p4".into(), "stack_main_m4".into()].into(),
            ..ObservableCone::default()
        };
        let sources = analyze(&[block], &cone).width_sources;
        assert_eq!(sources.len(), 2);
        assert_eq!(
            sources["stack_main_p4"],
            ["x0".into(), "x9_1".into(), "stack_main_m4_0".into()].into()
        );
        assert!(sources["stack_main_m4"].is_empty());
    }

    #[test]
    fn traces_nonself_inputs_in_phi_order_and_distinguishes_storage_sources() {
        let mut constant = phi("x10_6", &[]);
        constant.kind = OpKind::Const;
        let mut read = phi("x10_7", &[]);
        read.kind = OpKind::GpioRead;
        let state = phi("x10_1", &["x10_2", "x10_3", "x10_1"]);
        let left = phi(
            "x10_2",
            &["x10_1", "x10_6", "stack_main_p4_0", "x2_0", "x0"],
        );
        let right = phi("x10_3", &["x10_6", "x10_7", "x2_1", "x10_8"]);
        let block = IrBlock {
            id: 0,
            start: 0,
            ops: vec![state, left, right, constant, read],
            successors: vec![],
            predecessors: vec![],
        };
        let cone = ObservableCone {
            live_register_families: BTreeSet::from(["x10".into()]),
            live_state_phi_destinations: BTreeSet::from(["x10_1".into()]),
            live_stack_families: BTreeSet::from(["stack_main_p4".into()]),
            ..ObservableCone::default()
        };
        let storage = analyze(&[block], &cone);
        let row = &storage.updates[0];
        let kinds: Vec<_> = row.leaves.iter().map(|v| v.kind).collect();
        use LeafKind::*;
        assert_eq!(
            kinds,
            [Const, Stack, Livein, Zero, Gpio, RegisterOther, Unknown]
        );
        assert!(row.has_gpio && row.has_livein && row.has_unknown && row.has_constant);
        assert_eq!(row.stack_dependencies, ["stack_main_p4".into()].into());
        assert_eq!(row.register_dependencies, ["x2".into()].into());
        assert_eq!(storage.true_state_candidates, ["x10".into()].into());
        assert_eq!(storage.unknown_values, [("x10".into(), "x10_8".into())]);
        assert!(storage.unresolved_register_families.is_empty());
    }
}
