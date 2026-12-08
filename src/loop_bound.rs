//! Track recurrence observations for persistent state that needs a loop bound.
use crate::bitwidth::stack;
use crate::integer::eval;
use crate::lower::{IrBlock, IrOp, OpKind};
use crate::ssa_opt::{branch_values, used_values};
use num_bigint::{BigInt, Sign};
use serde::{Serialize, Serializer};
use serde_json::Number;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Serialize)]
pub struct Site {
    pub family: String,
    pub block_id: usize,
    pub address: Option<u64>,
    pub destination: String,
    pub kind: OpKind,
    pub args: Vec<String>,
}

fn numbers<S: Serializer>(values: &BTreeSet<BigInt>, s: S) -> Result<S::Ok, S::Error> {
    values
        .iter()
        .map(|n| n.to_string().parse::<Number>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(serde::ser::Error::custom)?
        .serialize(s)
}

#[derive(Default, Serialize)]
pub struct Family {
    pub family: String,
    pub update_sites: Vec<Site>,
    pub branch_sites: Vec<Site>,
    #[serde(serialize_with = "numbers")]
    pub initial_constants: BTreeSet<BigInt>,
    #[serde(serialize_with = "numbers")]
    pub increment_constants: BTreeSet<BigInt>,
    #[serde(serialize_with = "numbers")]
    pub decrement_constants: BTreeSet<BigInt>,
    #[serde(serialize_with = "numbers")]
    pub shift_left_amounts: BTreeSet<BigInt>,
    #[serde(serialize_with = "numbers")]
    pub shift_right_amounts: BTreeSet<BigInt>,
}
#[derive(Serialize)]
pub struct Analysis {
    pub families: BTreeMap<String, Family>,
}

impl Family {
    fn site(&self, id: usize, op: &IrOp) -> Site {
        Site {
            family: self.family.clone(),
            block_id: id,
            address: op.address,
            destination: op.dst.clone().unwrap_or_else(|| "-".into()),
            kind: op.kind,
            args: if op.kind == OpKind::Branch {
                vec![op.comment.clone()]
            } else {
                op.args.clone()
            },
        }
    }
}

pub fn analyze(blocks: &[IrBlock], families: &[String]) -> Analysis {
    let mut defs = BTreeMap::new();
    let mut users: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut seeds: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for op in blocks.iter().flat_map(|b| &b.ops) {
        let dst = op.dst.as_deref();
        if let Some(d) = dst {
            defs.insert(d, op);
            if let Some(base) = stack(d) {
                seeds.entry(base).or_default().insert(d);
            }
        }
        for v in used_values(op) {
            if let Some(base) = stack(v) {
                seeds.entry(base).or_default().insert(v);
            }
            if let Some(d) = dst {
                users.entry(v).or_default().push(d);
            }
        }
    }
    let mut result = BTreeMap::new();
    for family in families {
        let mut info = Family {
            family: family.clone(),
            ..Family::default()
        };
        let mut dependent = seeds.get(family.as_str()).cloned().unwrap_or_default();
        let mut queue: VecDeque<_> = dependent.iter().copied().collect();
        while let Some(v) = queue.pop_front() {
            for &dst in users.get(v).into_iter().flatten() {
                if dependent.insert(dst) {
                    queue.push_back(dst);
                }
            }
        }
        for b in blocks {
            for op in &b.ops {
                if op.kind == OpKind::Branch {
                    if branch_values(op).any(|v| dependent.contains(v)) {
                        info.branch_sites.push(info.site(b.id, op));
                    }
                    continue;
                }
                let Some(dst) = op.dst.as_deref() else {
                    continue;
                };
                if stack(dst) == Some(family) {
                    if op.kind == OpKind::Phi {
                        for v in op
                            .args
                            .iter()
                            .filter_map(|a| a.split_once('=').map(|p| p.1))
                        {
                            info.initial_constants.extend(eval(v));
                            if let Some(d) = defs.get(v)
                                && d.kind == OpKind::Const
                                && let Some(arg) = d.args.first()
                            {
                                info.initial_constants.extend(eval(arg));
                            }
                        }
                    } else {
                        info.update_sites.push(info.site(b.id, op));
                    }
                }
                if !op.args.iter().any(|arg| dependent.contains(arg.as_str())) {
                    continue;
                }
                match op.kind {
                    OpKind::Add => {
                        for n in op.args.iter().filter_map(|v| eval(v)) {
                            match n.sign() {
                                Sign::Minus => {
                                    info.decrement_constants.insert(-n);
                                }
                                Sign::Plus => {
                                    info.increment_constants.insert(n);
                                }
                                _ => {}
                            }
                        }
                    }
                    OpKind::Shl | OpKind::Shr => {
                        if let Some(n) = op
                            .args
                            .get(1)
                            .and_then(|a| eval(a))
                            .filter(|n| n.sign() != Sign::Minus)
                        {
                            let set = if op.kind == OpKind::Shl {
                                &mut info.shift_left_amounts
                            } else {
                                &mut info.shift_right_amounts
                            };
                            set.insert(n);
                        }
                    }
                    _ => {}
                }
            }
        }
        result.insert(family.clone(), info);
    }
    Analysis { families: result }
}
