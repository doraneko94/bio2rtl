//! Propagate observed and defining widths to a fixed point across loop-carried state.
use crate::bitwidth::{Observations, stack};
use crate::integer::{eval, json_number};
use crate::lower::{IrBlock, IrOp, OpKind};
use num_bigint::{BigInt, BigUint, Sign};
use num_traits::One;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct FamilyWidth {
    pub family: String,
    #[serde(serialize_with = "json_number")]
    pub observed_bits: BigUint,
    #[serde(serialize_with = "json_number")]
    pub source_bits: BigUint,
    #[serde(serialize_with = "json_number")]
    pub inferred_bits: BigUint,
    pub recurrence: bool,
    pub unknown: bool,
    pub status: &'static str,
    pub evidence: BTreeSet<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Inference {
    pub families: BTreeMap<String, FamilyWidth>,
    pub proven_families: Vec<String>,
    pub bound_required_families: Vec<String>,
    pub unknown_families: Vec<String>,
    #[serde(serialize_with = "json_number")]
    pub proven_total_bits: BigUint,
    pub iterations: usize,
}

struct ValueWidth {
    bits: BigUint,
    recurrence: bool,
    unknown: bool,
    evidence: BTreeSet<String>,
}

fn unsigned_width(value: &BigInt) -> BigUint {
    if value.sign() == Sign::Plus {
        value.bits().into()
    } else {
        BigUint::one()
    }
}

impl ValueWidth {
    fn new(bits: BigUint) -> Self {
        Self {
            bits,
            recurrence: false,
            unknown: false,
            evidence: BTreeSet::new(),
        }
    }
    fn note(mut self, text: String) -> Self {
        self.evidence.insert(text);
        self
    }
    fn unknown(mut self) -> Self {
        self.unknown = true;
        self
    }
    fn recurrent(mut self) -> Self {
        self.recurrence = true;
        self
    }
    fn merge(mut values: impl Iterator<Item = Self>) -> Self {
        let Some(mut result) = values.next() else {
            return Self::new(BigUint::one()).unknown();
        };
        for value in values {
            result.bits = result.bits.max(value.bits);
            result.recurrence |= value.recurrence;
            result.unknown |= value.unknown;
            result.evidence.extend(value.evidence);
        }
        result
    }
}

type Definitions<'a> = BTreeMap<&'a str, (usize, &'a IrOp)>;

fn constant<'a>(mut value: &'a str, defs: &Definitions<'a>) -> Option<BigInt> {
    let mut visited = BTreeSet::new();
    while visited.insert(value) {
        if let Some(n) = eval(value) {
            return Some(n);
        }
        let (_, op) = defs.get(value)?;
        match (op.kind, &op.args[..]) {
            (OpKind::Const, [arg, ..]) => return eval(arg),
            (OpKind::Assign, [arg]) => value = arg,
            _ => return None,
        }
    }
    None
}

struct Evaluator<'a, 'b> {
    defs: &'b Definitions<'a>,
    widths: &'b BTreeMap<String, BigUint>,
    family: &'b str,
    executable: bool,
}

impl<'a> Evaluator<'a, '_> {
    fn literal_width(&self, n: &BigInt) -> BigUint {
        if self.executable && n.sign() == Sign::Minus {
            32u8.into()
        } else {
            unsigned_width(n)
        }
    }

    fn state_bits(&self, family: &str) -> BigUint {
        self.widths
            .get(family)
            .cloned()
            .unwrap_or_else(BigUint::one)
    }
    fn value(&self, value: &'a str, path: &mut BTreeSet<&'a str>) -> ValueWidth {
        if value == "x0" {
            return ValueWidth::new(BigUint::one()).note("ZERO".into());
        }
        if let Some(n) = eval(value) {
            return ValueWidth::new(self.literal_width(&n)).note(format!("CONST({n})"));
        }
        if let Some(f) = stack(value) {
            let w = ValueWidth::new(self.state_bits(f));
            return if f == self.family {
                w.recurrent().note(format!("SELF({f})"))
            } else {
                w.note(format!("STATE({f})"))
            };
        }
        if value.ends_with("_0") {
            return ValueWidth::new(32u8.into())
                .unknown()
                .note(format!("LIVEIN({value})"));
        }
        let Some(&(id, op)) = self.defs.get(value) else {
            return ValueWidth::new(32u8.into())
                .unknown()
                .note(format!("NO_DEF({value})"));
        };
        if !path.insert(value) {
            return ValueWidth::new(self.state_bits(self.family))
                .recurrent()
                .note(format!("SSA_CYCLE({value})"));
        }
        let loc = format!(
            "BB{id}:{}",
            op.address
                .map(|a| format!("0x{a:04x}"))
                .unwrap_or_else(|| "-".into())
        );
        let result = self.operation(op, &loc, path);
        path.remove(value);
        result
    }

    fn operation(&self, op: &'a IrOp, loc: &str, path: &mut BTreeSet<&'a str>) -> ValueWidth {
        use OpKind::*;
        match op.kind {
            Const => {
                let Some(arg) = op.args.first() else {
                    return ValueWidth::new(32u8.into())
                        .unknown()
                        .note(format!("{loc}:CONST(no-arg)"));
                };
                match eval(arg) {
                    Some(n) => {
                        ValueWidth::new(self.literal_width(&n)).note(format!("{loc}:CONST={n}"))
                    }
                    None => ValueWidth::new(32u8.into())
                        .unknown()
                        .note(format!("{loc}:CONST({arg})")),
                }
            }
            Ult => ValueWidth::new(BigUint::one()).note(format!("{loc}:unsigned comparison")),
            GpioRead => ValueWidth::new(32u8.into()).note(format!("{loc}:GPIO_READ")),
            Phi => ValueWidth::merge(
                op.args
                    .iter()
                    .filter_map(|arg| arg.split_once('='))
                    .map(|(_, v)| self.value(v, path)),
            )
            .note(format!("{loc}:PHI")),
            Assign => match op.args.first() {
                Some(arg) => self.value(arg, path).note(format!("{loc}:ASSIGN")),
                None => ValueWidth::new(32u8.into())
                    .unknown()
                    .note(format!("{loc}:ASSIGN(no-arg)")),
            },
            And => {
                let constants: Vec<_> = op.args.iter().map(|v| constant(v, self.defs)).collect();
                if let Some(mask) = constants
                    .iter()
                    .flatten()
                    .filter(|n| n.sign() != Sign::Minus)
                    .min_by_key(|n| unsigned_width(n))
                {
                    let mut data = op
                        .args
                        .iter()
                        .zip(&constants)
                        .filter(|(_, n)| n.is_none())
                        .map(|(v, _)| self.value(v, path))
                        .peekable();
                    let bits = unsigned_width(mask);
                    let mut w = if data.peek().is_some() {
                        ValueWidth::merge(data)
                    } else {
                        ValueWidth::new(bits.clone())
                    };
                    w.bits = w.bits.min(bits);
                    w.recurrence = false;
                    w.note(format!("{loc}:AND mask=0x{mask:x}"))
                } else {
                    ValueWidth::merge(op.args.iter().map(|v| self.value(v, path)))
                        .note(format!("{loc}:AND"))
                }
            }
            Shl | Shr if op.args.len() >= 2 => {
                let mut w = self.value(&op.args[0], path);
                let left = op.kind == Shl;
                let name = if left { "SHL" } else { "SHR" };
                let shift = if left && !self.executable {
                    eval(&op.args[1])
                } else {
                    constant(&op.args[1], self.defs)
                };
                let Some(mut n) = shift.and_then(|n| n.to_biguint()) else {
                    if self.executable {
                        if left {
                            w.bits = 32u8.into();
                        }
                        return w.note(format!("{loc}:{name} RV32 register shift"));
                    }
                    return w.unknown().note(format!("{loc}:{name} unknown-shift"));
                };
                if self.executable {
                    n &= BigUint::from(31u8);
                }
                if left && w.recurrence {
                    return w.note(format!("{loc}:SHL {n} (recurrence)"));
                }
                w.bits = if left {
                    (w.bits + &n).min(32u8.into())
                } else if w.bits > n {
                    w.bits - &n
                } else {
                    BigUint::one()
                };
                w.note(format!("{loc}:{name} {n}"))
            }
            _ => {
                let mut w = ValueWidth::merge(op.args.iter().map(|v| self.value(v, path)));
                match op.kind {
                    Xor => w.note(format!("{loc}:XOR")),
                    Or => w.note(format!("{loc}:OR")),
                    Add if w.recurrence => w.note(format!("{loc}:ADD recurrence")),
                    Add => {
                        w.bits = (w.bits + 1u8).min(32u8.into());
                        w.note(format!("{loc}:ADD"))
                    }
                    Shl | Shr => w.unknown(),
                    kind => {
                        let name = serde_json::to_value(kind).expect("unit enum");
                        w.unknown().note(format!(
                            "{loc}:UNSUPPORTED_WIDTH_OP({})",
                            name.as_str().expect("opcode name")
                        ))
                    }
                }
            }
        }
    }

    fn sources(&self, sources: &'a BTreeSet<String>) -> ValueWidth {
        if sources.is_empty() {
            return ValueWidth::new(BigUint::one());
        }
        let mut path = BTreeSet::new();
        ValueWidth::merge(sources.iter().map(|v| self.value(v, &mut path)))
    }
}

pub fn infer(
    blocks: &[IrBlock],
    observed: &Observations,
    sources: &BTreeMap<String, BTreeSet<String>>,
) -> Inference {
    infer_machine(blocks, observed, sources, false)
}

pub(crate) fn infer_machine(
    blocks: &[IrBlock],
    observed: &Observations,
    sources: &BTreeMap<String, BTreeSet<String>>,
    executable: bool,
) -> Inference {
    let defs = blocks
        .iter()
        .flat_map(|b| {
            b.ops
                .iter()
                .filter_map(|op| Some((op.dst.as_deref()?, (b.id, op))))
        })
        .collect();
    let bounds: BTreeMap<_, _> = observed
        .families
        .iter()
        .map(|(k, v)| (k.clone(), v.lower_bound()))
        .collect();
    let mut widths = bounds.clone();
    let mut result = Inference::default();
    for i in 1..=64 {
        result.iterations = i;
        let mut changed = false;
        for (family, incoming) in sources {
            let value = Evaluator {
                defs: &defs,
                widths: &widths,
                family,
                executable,
            }
            .sources(incoming);
            let width = widths
                .get_mut(family)
                .expect("candidate has an observed lower bound");
            let next = value.bits.max(width.clone()).min(32u8.into());
            if next != *width {
                *width = next;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (family, incoming) in sources {
        let w = Evaluator {
            defs: &defs,
            widths: &widths,
            family,
            executable,
        }
        .sources(incoming);
        let observed_bits = bounds[family].clone();
        let inferred_bits = observed_bits
            .clone()
            .max(w.bits.clone())
            .max(widths[family].clone());
        let status = if w.unknown {
            result.unknown_families.push(family.clone());
            "UNKNOWN"
        } else if w.recurrence {
            result.bound_required_families.push(family.clone());
            "BOUND_REQUIRED"
        } else {
            result.proven_families.push(family.clone());
            result.proven_total_bits += &inferred_bits;
            "PROVEN"
        };
        result.families.insert(
            family.clone(),
            FamilyWidth {
                family: family.clone(),
                observed_bits,
                source_bits: w.bits,
                inferred_bits,
                recurrence: w.recurrence,
                unknown: w.unknown,
                status,
                evidence: w.evidence,
            },
        );
    }
    result
}
