//! Keep exact branch polarities and integral bounds on a common symbolic value.
use super::Map;
use super::expression::{Symbol, rv32};
use num_bigint::BigInt;
use std::collections::BTreeSet;

pub(in crate::semantic_ssa) struct Predicate {
    pub op: &'static str,
    pub a: Symbol,
    pub b: Symbol,
    pub key: String,
}
impl Predicate {
    pub fn new(op: &'static str, a: Symbol, b: Symbol) -> Self {
        let key = format!("('{op}', {}, {})", a.repr(), b.repr());
        Self { op, a, b, key }
    }
    pub fn known(&self) -> Option<bool> {
        if let (Symbol::Const(a), Symbol::Const(b)) = (&self.a, &self.b) {
            let (a, b) = (rv32(a), rv32(b));
            match self.op {
                "EQ" => Some(a == b),
                "NE" => Some(a != b),
                "ULT" => Some(a < b),
                "UGE" => Some(a >= b),
                "SLT" => Some((a as i32) < (b as i32)),
                "NOT_SLT" => Some((a as i32) >= (b as i32)),
                _ => None,
            }
        } else if self.a == self.b {
            match self.op {
                "EQ" => Some(true),
                "NE" => Some(false),
                _ => None,
            }
        } else {
            None
        }
    }
    pub fn integer_bound(&self, truth: bool) -> Option<(&Symbol, &'static str, &BigInt)> {
        let mut op = if truth {
            self.op
        } else {
            match self.op {
                "EQ" => "NE",
                "NE" => "EQ",
                "ULT" => "UGE",
                "UGE" => "ULT",
                "SLT" => "NOT_SLT",
                "NOT_SLT" => "SLT",
                _ => return None,
            }
        };
        let (x, c) = match (&self.a, &self.b) {
            (x, Symbol::Const(c)) => (x, c),
            (Symbol::Const(c), x) => {
                op = match op {
                    "EQ" | "NE" => op,
                    "ULT" => "GT",
                    "UGE" => "LE",
                    _ => return None,
                };
                (x, c)
            }
            _ => return None,
        };
        Some((x, op, c))
    }
}
#[derive(Default, Clone)]
pub(in crate::semantic_ssa) struct Bounds {
    eq: Option<BigInt>,
    ne: BTreeSet<BigInt>,
    lo: Option<BigInt>,
    hi: Option<BigInt>,
}
#[derive(Default, Clone)]
pub(super) struct Constraints {
    pub trace: Vec<(String, bool)>,
    polarities: Map<String, bool>,
    bounds: Map<Symbol, Bounds>,
}
impl Constraints {
    pub fn assume(&mut self, p: &Predicate, truth: bool) -> bool {
        if let Some(&level) = self.polarities.get(&p.key) {
            if level != truth {
                return false;
            }
            self.trace.push((p.key.clone(), truth));
            return true;
        }
        self.polarities.insert(p.key.clone(), truth);
        self.trace.push((p.key.clone(), truth));
        let Some((x, op, c)) = p.integer_bound(truth) else {
            return true;
        };
        let bounds = self.bounds.entry(x.clone()).or_default();
        bounds.require(op, &BigInt::from(rv32(c))).is_none() && bounds.conflict().is_none()
    }
}

impl Bounds {
    /// Two different exact values conflict immediately even when a later bound is tighter.
    pub fn require(&mut self, op: &str, c: &BigInt) -> Option<String> {
        match op {
            "EQ" => {
                if let Some(old) = &self.eq
                    && old != c
                {
                    return Some(format!("EQ {old} and EQ {c}"));
                }
                self.eq = Some(c.clone());
            }
            "NE" => {
                self.ne.insert(c.clone());
            }
            "UGE" | "GT" => {
                let lo = if op == "GT" { c + 1 } else { c.clone() };
                if self.lo.as_ref().is_none_or(|v| v < &lo) {
                    self.lo = Some(lo);
                }
            }
            "ULT" | "LE" => {
                let hi = if op == "LE" { c + 1 } else { c.clone() };
                if self.hi.as_ref().is_none_or(|v| v > &hi) {
                    self.hi = Some(hi);
                }
            }
            _ => {}
        }
        None
    }
    pub fn conflict(&self) -> Option<String> {
        if let (Some(lo), Some(hi)) = (&self.lo, &self.hi)
            && lo >= hi
        {
            return Some(format!("empty interval [{lo},{hi})"));
        }
        let eq = self.eq.as_ref()?;
        if self.ne.contains(eq) {
            return Some(format!("EQ {eq} and NE {eq}"));
        }
        if let Some(lo) = &self.lo
            && eq < lo
        {
            return Some(format!("EQ {eq} below lower bound {lo}"));
        }
        if let Some(hi) = &self.hi
            && eq >= hi
        {
            return Some(format!("EQ {eq} above upper bound {}", hi - 1));
        }
        None
    }
}
