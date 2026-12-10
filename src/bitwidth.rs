//! Record how stack state is observed before propagating widths across its definitions.
use crate::integer::{json_number, literal};
use crate::lower::{IrBlock, IrOp, OpKind};
use crate::ssa::Namespace;
use crate::ssa_opt::{used_values, versioned_base};
use num_bigint::{BigInt, BigUint, Sign};
use num_traits::One;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static BRANCH_LITERAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:0x[0-9A-Fa-f]+|\d+)\b").unwrap());

#[derive(Debug, Serialize)]
pub struct Evidence {
    pub block_id: usize,
    pub address: Option<u64>,
    pub kind: &'static str,
    pub detail: String,
    #[serde(serialize_with = "json_number")]
    pub required_bits: BigUint,
}
#[derive(Debug, Serialize)]
pub struct Family {
    pub family: String,
    #[serde(serialize_with = "json_number")]
    pub required_bits: BigUint,
    pub evidence: Vec<Evidence>,
}
#[derive(Debug, Serialize)]
pub struct Observations {
    pub families: BTreeMap<String, Family>,
    #[serde(serialize_with = "json_number")]
    pub total_bits: BigUint,
    pub unresolved_families: Vec<String>,
}

pub(crate) fn stack(value: &str) -> Option<&str> {
    versioned_base(value).and_then(|(base, ns)| (ns == Namespace::State).then_some(base))
}

fn literal_width(n: &BigInt) -> BigUint {
    (n.bits() + u64::from(n.sign() == Sign::Minus))
        .max(1)
        .into()
}

impl Family {
    fn record(
        &mut self,
        block: usize,
        op: &IrOp,
        kind: &'static str,
        detail: String,
        bits: BigUint,
    ) {
        if self.required_bits < bits {
            self.required_bits.clone_from(&bits);
        }
        self.evidence.push(Evidence {
            block_id: block,
            address: op.address,
            kind,
            detail,
            required_bits: bits,
        });
    }

    pub fn lower_bound(&self) -> BigUint {
        self.evidence
            .iter()
            .filter(|e| matches!(e.kind, "BRANCH_CONST" | "SHIFT_RIGHT"))
            .map(|e| &e.required_bits)
            .max()
            .cloned()
            .unwrap_or_else(BigUint::one)
    }

    fn observe_use(&mut self, block: usize, op: &IrOp) {
        use OpKind::*;
        match op.kind {
            And => {
                for arg in &op.args {
                    if let Some(mask) = literal(arg).and_then(|n| n.to_biguint()) {
                        self.record(
                            block,
                            op,
                            "AND_MASK",
                            format!("mask={arg}"),
                            mask.bits().max(1).into(),
                        );
                    }
                }
            }
            Shl | Shr => {
                if let Some(shift) = op
                    .args
                    .iter()
                    .rev()
                    .find_map(|s| literal(s))
                    .and_then(|n| n.to_biguint())
                {
                    let (kind, bits) = if op.kind == Shl {
                        ("SHIFT_LEFT", BigUint::one())
                    } else {
                        ("SHIFT_RIGHT", &shift + 1u8)
                    };
                    self.record(block, op, kind, format!("shift={shift}"), bits);
                }
            }
            Branch => {
                for m in BRANCH_LITERAL.find_iter(&op.comment) {
                    if let Some(n) = literal(m.as_str()) {
                        self.record(
                            block,
                            op,
                            "BRANCH_CONST",
                            op.comment.clone(),
                            literal_width(&n),
                        );
                    }
                }
            }
            GpioWrite | GpioSet | GpioClearN | GpioDirSet | GpioDirClear | GpioMask => {
                let name = match op.kind {
                    GpioWrite => "GPIO_WRITE",
                    GpioSet => "GPIO_SET",
                    GpioClearN => "GPIO_CLEAR_N",
                    GpioDirSet => "GPIO_DIR_SET",
                    GpioDirClear => "GPIO_DIR_CLEAR",
                    _ => "GPIO_MASK",
                };
                self.record(block, op, "GPIO_USE", name.into(), BigUint::one());
            }
            Add | Or => {
                let (kind, symbol) = if op.kind == Add {
                    ("ADD", "+")
                } else {
                    ("OR", "|")
                };
                let addr = op
                    .address
                    .map(|a| format!("0x{a:04x}: "))
                    .unwrap_or_default();
                let detail = format!(
                    "{addr}{} := {} {symbol} {}",
                    op.dst.as_deref().unwrap_or("None"),
                    op.args[0],
                    op.args[1]
                );
                self.record(block, op, kind, detail, BigUint::one());
            }
            _ => {}
        }
    }
}

pub fn observe(blocks: &[IrBlock], candidates: &BTreeSet<String>) -> Observations {
    let mut families: BTreeMap<_, _> = candidates
        .iter()
        .map(|f| {
            (
                f.clone(),
                Family {
                    family: f.clone(),
                    required_bits: BigUint::one(),
                    evidence: Vec::new(),
                },
            )
        })
        .collect();
    for block in blocks {
        for op in &block.ops {
            if op.kind == OpKind::Phi {
                if let Some(f) = op
                    .dst
                    .as_deref()
                    .and_then(stack)
                    .and_then(|f| families.get_mut(f))
                {
                    for arg in &op.args {
                        if let Some((_, text)) = arg.split_once('=')
                            && let Some(n) = literal(text)
                        {
                            f.record(block.id, op, "PHI_CONST", text.into(), literal_width(&n));
                        }
                    }
                }
            } else {
                for value in used_values(op).collect::<BTreeSet<_>>() {
                    if let Some(f) = stack(value).and_then(|f| families.get_mut(f)) {
                        f.observe_use(block.id, op);
                    }
                }
            }
        }
    }
    let total_bits = families.values().map(|f| &f.required_bits).sum();
    let unresolved_families = families
        .values()
        .filter(|f| f.evidence.is_empty())
        .map(|f| f.family.clone())
        .collect();
    Observations {
        families,
        total_bits,
        unresolved_families,
    }
}
