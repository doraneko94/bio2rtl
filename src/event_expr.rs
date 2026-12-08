//! Evaluate dedicated-event IR using RV32 arithmetic and independently supplied state.
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) type Registers = BTreeMap<String, i64>;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy)]
enum Op {
    And,
    Or,
    Xor,
    Add,
    Sub,
    Shl,
    Shr,
    Eq,
    Ne,
    Ult,
    Uge,
    Slt,
    NotSlt,
}
#[derive(Clone)]
pub(crate) struct Expression(Node);
#[derive(Clone)]
enum Node {
    Constant(i64),
    Register(String),
    Scheduler(String),
    Gpio,
    Checked(Box<Expression>, Vec<Expression>),
    Bit(Box<Expression>, u32),
    Binary(Op, Box<Expression>, Box<Expression>),
}
use crate::semantic_json::int as number;
impl Expression {
    pub fn parse(v: &Value) -> Result<Self> {
        let reg = || {
            v[1].as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("invalid register {v}"))
        };
        let op = |s: &str| -> Result<Op> {
            Ok(match s {
                "AND" => Op::And,
                "OR" => Op::Or,
                "XOR" => Op::Xor,
                "ADD" => Op::Add,
                "SUB" => Op::Sub,
                "SHL" => Op::Shl,
                "SHR" => Op::Shr,
                "EQ" => Op::Eq,
                "NE" => Op::Ne,
                "ULT" => Op::Ult,
                "UGE" => Op::Uge,
                "SLT" => Op::Slt,
                "NOT_SLT" => Op::NotSlt,
                _ => return Err(format!("unsupported Dedicated Event op: {s}")),
            })
        };
        let node = match v[0].as_str() {
            Some("CONST") => Node::Constant(number(&v[1])?),
            Some("REG") => Node::Register(reg()?),
            Some("SCHED_REG") => Node::Scheduler(reg()?),
            Some("GPIO_INPUT") => Node::Gpio,
            Some("BIT_VALUE") => Node::Bit(
                Box::new(Self::parse(&v[1])?),
                u32::try_from(number(&v[2])?).map_err(|e| e.to_string())?,
            ),
            Some("EQ_CONST") => Node::Binary(
                Op::Eq,
                Box::new(Self::parse(&v[1])?),
                Box::new(Self(Node::Constant(number(&v[2])?))),
            ),
            Some("OP") => {
                let args = v[2].as_array().ok_or("invalid event arithmetic operands")?;
                if args.len() < 2 {
                    return Err(format!("expected binary arithmetic operands, got {v}"));
                }
                let value = Node::Binary(
                    op(v[1].as_str().ok_or("missing event operator")?)?,
                    Box::new(Self::parse(&args[0])?),
                    Box::new(Self::parse(&args[1])?),
                );
                if args.len() == 2 {
                    value
                } else {
                    Node::Checked(
                        Box::new(Self(value)),
                        args[2..].iter().map(Self::parse).collect::<Result<_>>()?,
                    )
                }
            }
            Some(s @ ("EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT")) => Node::Binary(
                op(s)?,
                Box::new(Self::parse(&v[1])?),
                Box::new(Self::parse(&v[2])?),
            ),
            _ => return Err(format!("unsupported Dedicated Event expression: {v}")),
        };
        Ok(Self(node))
    }
    pub fn eval(&self, regs: &Registers, sched: &Registers, gpio: i64) -> Result<i64> {
        Ok(match &self.0 {
            Node::Checked(a, args) => {
                let v = a.eval(regs, sched, gpio)?;
                for arg in args {
                    arg.eval(regs, sched, gpio)?;
                }
                v
            }
            Node::Constant(c) => *c,
            Node::Gpio => gpio,
            Node::Register(n) => *regs.get(n).ok_or_else(|| format!("unknown register {n}"))?,
            Node::Scheduler(n) => *sched
                .get(n)
                .ok_or_else(|| format!("unknown scheduler register {n}"))?,
            Node::Bit(x, b) => {
                let x = x.eval(regs, sched, gpio)?;
                x.checked_shr(*b).unwrap_or(if x < 0 { -1 } else { 0 }) & 1
            }
            Node::Binary(op, a, b) => {
                let a = a.eval(regs, sched, gpio)? as u32;
                let b = b.eval(regs, sched, gpio)? as u32;
                i64::from(match op {
                    Op::And => a & b,
                    Op::Or => a | b,
                    Op::Xor => a ^ b,
                    Op::Add => a.wrapping_add(b),
                    Op::Sub => a.wrapping_sub(b),
                    Op::Shl => a.wrapping_shl(b),
                    Op::Shr => a.wrapping_shr(b),
                    Op::Eq => u32::from(a == b),
                    Op::Ne => u32::from(a != b),
                    Op::Ult => u32::from(a < b),
                    Op::Uge => u32::from(a >= b),
                    Op::Slt => u32::from((a as i32) < (b as i32)),
                    Op::NotSlt => u32::from((a as i32) >= (b as i32)),
                })
            }
        })
    }
}

/// Recompute proof-backed derived registers in the order recorded by the storage plan.
pub(crate) struct Derived(
    Vec<(
        String,
        Result<Expression>,
        std::collections::BTreeSet<String>,
    )>,
);
impl Derived {
    pub fn read(phase: &Value) -> Result<Self> {
        use crate::semantic_json::{array, name, refs};
        let mut rows = indexmap::IndexMap::new();
        let plan = &phase["storage_optimization"];
        for r in array(&plan["register_storage"])? {
            if r["storage_kind"] == "DERIVED_EXPR" && !r["derived_expression"].is_null() {
                rows.insert(name(&r["register"])?.to_owned(), &r["derived_expression"]);
            }
        }
        let der = &plan["derived_state_elimination"];
        if let Some(n) = der["target"].as_str()
            && !der["expression"].is_null()
        {
            rows.entry(n.into()).or_insert(&der["expression"]);
        }
        Ok(Self(
            rows.into_iter()
                .map(|(n, e)| {
                    let mut d = std::collections::BTreeSet::new();
                    refs(e, &mut d);
                    (n, Expression::parse(e), d)
                })
                .collect(),
        ))
    }
    pub fn targets(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|row| row.0.as_str())
    }
    pub fn augment(&self, regs: &mut Registers, sched: &Registers, gpio: i64) -> Result<()> {
        let mut pending: Vec<_> = self.0.iter().collect();
        while !pending.is_empty() {
            let size = pending.len();
            let mut later = Vec::new();
            for row in pending {
                let (n, e, deps) = row;
                if deps.iter().all(|k| regs.contains_key(k)) {
                    regs.insert(
                        n.clone(),
                        e.as_ref().map_err(Clone::clone)?.eval(regs, sched, gpio)?,
                    );
                } else {
                    later.push(row);
                }
            }
            if later.len() == size {
                break;
            }
            pending = later;
        }
        Ok(())
    }
}

/// Visit each tuple exactly once, including the singleton empty tuple for zero dimensions.
pub(crate) fn product(
    dimensions: &[&[i64]],
    mut visit: impl FnMut(&[i64]) -> Result<()>,
) -> Result<()> {
    if dimensions.iter().any(|values| values.is_empty()) {
        return Ok(());
    }
    let mut indices = vec![0; dimensions.len()];
    let mut tuple: Vec<_> = dimensions.iter().map(|d| d[0]).collect();
    loop {
        visit(&tuple)?;
        let mut column = dimensions.len();
        loop {
            if column == 0 {
                return Ok(());
            }
            column -= 1;
            indices[column] += 1;
            if indices[column] < dimensions[column].len() {
                tuple[column] = dimensions[column][indices[column]];
                break;
            }
            indices[column] = 0;
            tuple[column] = dimensions[column][0];
        }
    }
}
