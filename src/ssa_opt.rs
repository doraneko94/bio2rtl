//! Copy propagation, trivial PHI removal and iterative dead pure-definition elimination.
use crate::lower::{IrBlock, IrOp, OpKind};
use regex::{Captures, Regex};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

const VALUE_PATTERN: &str = r"(?:x(?:[1-9]|[12][0-9]|3[01])|stack_[A-Za-z0-9_]+_[mp]\d+)_\d+";
static VALUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{VALUE_PATTERN}$")).unwrap());
static IN_EXPRESSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"\b{VALUE_PATTERN}\b")).unwrap());

pub(crate) fn versioned_base(value: &str) -> Option<(&str, crate::ssa::Namespace)> {
    if !VALUE.is_match(value) {
        return None;
    }
    let (base, _) = value.rsplit_once('_')?;
    let namespace = if base.starts_with("stack_") {
        crate::ssa::Namespace::State
    } else {
        crate::ssa::Namespace::Register
    };
    Some((base, namespace))
}

const OBSERVED: [OpKind; 8] = [
    OpKind::GpioRead,
    OpKind::GpioSet,
    OpKind::GpioClearN,
    OpKind::GpioDirSet,
    OpKind::GpioDirClear,
    OpKind::GpioMask,
    OpKind::Branch,
    OpKind::Jump,
];

fn count_observed(blocks: &[IrBlock]) -> BTreeMap<OpKind, usize> {
    let mut counts: BTreeMap<_, _> = OBSERVED.into_iter().map(|k| (k, 0)).collect();
    for op in blocks.iter().flat_map(|b| &b.ops) {
        if op.kind == OpKind::GpioWrite {
            *counts.entry(op.kind).or_default() += 1;
        } else if let Some(n) = counts.get_mut(&op.kind) {
            *n += 1;
        }
    }
    counts
}

type Aliases = BTreeMap<String, String>;

fn resolve<'a>(mut value: &'a str, aliases: &'a Aliases) -> &'a str {
    let mut seen = BTreeSet::new();
    while let Some(next) = aliases.get(value) {
        if !seen.insert(value) {
            break;
        }
        value = next;
    }
    value
}

fn collect_aliases(blocks: &[IrBlock]) -> Aliases {
    let mut aliases = Aliases::new();
    loop {
        let mut changed = false;
        for op in blocks.iter().flat_map(|b| &b.ops) {
            let Some(dst) = &op.dst else { continue };
            let source = match op.kind {
                OpKind::Assign if op.args.len() == 1 => {
                    let v = resolve(&op.args[0], &aliases);
                    (v != dst && (v == "x0" || VALUE.is_match(v))).then_some(v)
                }
                OpKind::Phi => {
                    let mut inputs = op
                        .args
                        .iter()
                        .filter_map(|a| a.split_once('='))
                        .map(|(_, v)| resolve(v, &aliases))
                        .filter(|&v| v != dst);
                    // A self edge contributes no new value. All other incoming
                    // edges must agree before the PHI can be replaced.
                    inputs.next().filter(|first| inputs.all(|v| v == *first))
                }
                _ => None,
            };
            if let Some(source) = source
                && aliases.get(dst).map(String::as_str) != Some(source)
            {
                let source = source.to_owned();
                aliases.insert(dst.clone(), source);
                changed = true;
            }
        }
        if !changed {
            return aliases;
        }
    }
}

fn rewrite_uses(op: &mut IrOp, aliases: &Aliases) {
    for arg in &mut op.args {
        if op.kind == OpKind::Phi {
            if let Some((pred, value)) = arg.split_once('=')
                && aliases.contains_key(value)
            {
                *arg = format!("{pred}={}", resolve(value, aliases));
            }
        } else if aliases.contains_key(arg) && (arg == "x0" || VALUE.is_match(arg)) {
            *arg = resolve(arg, aliases).to_owned();
        }
    }
    if op.kind == OpKind::Branch {
        op.comment = IN_EXPRESSION
            .replace_all(&op.comment, |m: &Captures| {
                resolve(&m[0], aliases).to_owned()
            })
            .into_owned();
    }
}

pub(crate) fn used_values(op: &IrOp) -> impl Iterator<Item = &str> {
    let args = op
        .args
        .iter()
        .filter_map(|arg| {
            if op.kind == OpKind::Phi {
                arg.split_once('=').map(|(_, v)| v)
            } else {
                Some(arg.as_str())
            }
        })
        .filter(|s| VALUE.is_match(s));
    args.chain(branch_values(op))
}

pub(crate) fn branch_values(op: &IrOp) -> impl Iterator<Item = &str> {
    let expression = if op.kind == OpKind::Branch {
        &op.comment
    } else {
        ""
    };
    IN_EXPRESSION.find_iter(expression).map(|m| m.as_str())
}

fn check_definitions(blocks: &[IrBlock]) -> Result<(), String> {
    let mut defs = BTreeSet::new();
    for dst in blocks
        .iter()
        .flat_map(|b| &b.ops)
        .filter_map(|op| op.dst.as_deref())
        .filter(|s| VALUE.is_match(s))
    {
        if !defs.insert(dst) {
            return Err(format!("duplicate SSA definition {dst}"));
        }
    }
    for b in blocks {
        for value in b.ops.iter().flat_map(used_values) {
            if !defs.contains(value) && !value.ends_with("_0") {
                return Err(format!("BB{} uses undefined SSA value {value}", b.id));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Optimized {
    pub blocks: Vec<IrBlock>,
    pub operations_before: usize,
    pub operations_after: usize,
    pub copies_removed: usize,
    pub trivial_phis_removed: usize,
    pub dead_operations_removed: usize,
    pub iterations: usize,
    pub preserved_before: BTreeMap<OpKind, usize>,
    pub preserved_after: BTreeMap<OpKind, usize>,
}

pub fn optimize(mut blocks: Vec<IrBlock>) -> Result<Optimized, String> {
    check_definitions(&blocks)?;
    let operations_before: usize = blocks.iter().map(|b| b.ops.len()).sum();
    let preserved_before = count_observed(&blocks);
    let (mut copies_removed, mut trivial_phis_removed, mut dead_operations_removed, mut iterations) =
        (0, 0, 0, 0);

    loop {
        iterations += 1;
        let aliases = collect_aliases(&blocks);
        if aliases.is_empty() {
            break;
        }
        for block in &mut blocks {
            block.ops.retain_mut(|op| {
                if op.dst.as_ref().is_some_and(|v| aliases.contains_key(v)) {
                    match op.kind {
                        OpKind::Assign => {
                            copies_removed += 1;
                            return false;
                        }
                        OpKind::Phi => {
                            trivial_phis_removed += 1;
                            return false;
                        }
                        _ => {}
                    }
                }
                rewrite_uses(op, &aliases);
                true
            });
        }
    }

    loop {
        iterations += 1;
        let used: BTreeSet<String> = blocks
            .iter()
            .flat_map(|b| &b.ops)
            .flat_map(used_values)
            .map(str::to_owned)
            .collect();
        let mut removed = 0;
        for block in &mut blocks {
            block.ops.retain(|op| {
                use OpKind::*;
                let pure = matches!(
                    op.kind,
                    Const | Assign | Add | And | Or | Xor | Ult | Shl | Shr | Phi
                );
                let dead = pure && op.dst.as_ref().is_some_and(|dst| !used.contains(dst));
                removed += usize::from(dead);
                !dead
            });
        }
        if removed == 0 {
            break;
        }
        dead_operations_removed += removed;
    }
    check_definitions(&blocks)?;
    let preserved_after = count_observed(&blocks);
    if preserved_before != preserved_after {
        return Err("SSA optimization changed observable operation counts".into());
    }
    let operations_after = blocks.iter().map(|b| b.ops.len()).sum();
    Ok(Optimized {
        blocks,
        operations_before,
        operations_after,
        copies_removed,
        trivial_phis_removed,
        dead_operations_removed,
        iterations,
        preserved_before,
        preserved_after,
    })
}
