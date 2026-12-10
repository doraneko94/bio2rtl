//! Exact bit-parallel truth tables in least-significant-variable-first valuation order.
use super::Expr;
use num_bigint::BigUint;
use num_traits::{One, Zero};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set, HashMap};

impl Expr {
    pub fn variables(&self, out: &mut Set<String>) {
        match self {
            Self::Const(_) => (),
            Self::Var(v) => {
                out.insert(v.clone());
            }
            Self::Not(x) => x.variables(out),
            Self::And(xs) | Self::Or(xs) => xs.iter().for_each(|x| x.variables(out)),
            Self::Xor(a, b) | Self::Xnor(a, b) => {
                a.variables(out);
                b.variables(out);
            }
            Self::Mux(s, a, b) => {
                s.variables(out);
                a.variables(out);
                b.variables(out);
            }
        }
    }
}
/// Collect referenced names from serialized contracts. Optional or unrecognized nodes can
/// still contain nested expressions, as in partially recovered latch and primitive drivers.
pub fn input_names(v: &Value, out: &mut Set<String>) {
    let Some(xs) = v.as_array() else { return };
    match xs.first().and_then(Value::as_str) {
        Some("VAR") => {
            if let Some(n) = xs.get(1) {
                out.insert(
                    n.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| crate::semantic_literal::repr(n)),
                );
            }
        }
        Some("AND" | "OR") => {
            for x in crate::semantic_json::items(&v[1]) {
                input_names(x, out)
            }
        }
        _ => {
            for x in xs.iter().skip(1) {
                input_names(x, out)
            }
        }
    }
}

pub struct Domain {
    pub count: usize,
    mask: BigUint,
    inputs: Map<String, BigUint>,
}
impl Domain {
    pub fn new(variables: &[String], max_vars: i64) -> Result<Self, String> {
        let n = variables.len();
        if n as i128 > i128::from(max_vars) {
            return Err(format!(
                "bit-parallel truth support {n} exceeds bound {max_vars}"
            ));
        }
        let count = 1usize
            .checked_shl(n as u32)
            .ok_or("truth table exceeds addressable size")?;
        let mask = (BigUint::one() << count) - 1u8;
        // Each column has alternating zero and one runs. Above the first five variables
        // the run covers whole limbs, so a large table needs no per-valuation loop.
        const LOW: [u32; 5] = [0xaaaaaaaa, 0xcccccccc, 0xf0f0f0f0, 0xff00ff00, 0xffff0000];
        let mut inputs = Map::new();
        for (i, v) in variables.iter().enumerate() {
            let words = (0..count.div_ceil(32))
                .map(|word| {
                    if let Some(&pattern) = LOW.get(i) {
                        pattern
                    } else if word >> (i - 5) & 1 != 0 {
                        u32::MAX
                    } else {
                        0
                    }
                })
                .collect::<Vec<_>>();
            inputs.insert(v.clone(), BigUint::from_slice(&words) & &mask);
        }
        Ok(Self {
            count,
            mask,
            inputs,
        })
    }
    fn bits<'a>(
        &self,
        e: &'a Expr,
        memo: &mut HashMap<&'a Expr, BigUint>,
    ) -> Result<BigUint, String> {
        if let Some(v) = memo.get(e) {
            return Ok(v.clone());
        }
        let v = match e {
            Expr::Const(true) => self.mask.clone(),
            Expr::Const(false) => BigUint::zero(),
            Expr::Var(v) => self
                .inputs
                .get(v)
                .ok_or_else(|| format!("unknown proof input {v}"))?
                .clone(),
            Expr::Not(x) => &self.mask ^ self.bits(x, memo)?,
            Expr::And(xs) => {
                let mut v = self.mask.clone();
                for x in xs {
                    v &= self.bits(x, memo)?
                }
                v
            }
            Expr::Or(xs) => {
                let mut v = BigUint::zero();
                for x in xs {
                    v |= self.bits(x, memo)?
                }
                v
            }
            Expr::Xor(a, b) => self.bits(a, memo)? ^ self.bits(b, memo)?,
            Expr::Xnor(a, b) => &self.mask ^ (self.bits(a, memo)? ^ self.bits(b, memo)?),
            Expr::Mux(s, a, b) => {
                let s = self.bits(s, memo)?;
                ((&self.mask ^ &s) & self.bits(a, memo)?) | (s & self.bits(b, memo)?)
            }
        };
        memo.insert(e, v.clone());
        Ok(v)
    }
    pub fn table(&self, e: &Expr) -> Result<BigUint, String> {
        self.bits(e, &mut HashMap::new())
    }
}

pub fn equivalence(a: &Expr, b: &Expr, max_vars: i64) -> Result<Value, String> {
    let mut names = Set::new();
    a.variables(&mut names);
    b.variables(&mut names);
    let variables = Vec::from_iter(names);
    let domain = Domain::new(&variables, max_vars)?;
    let mut memo = HashMap::new();
    let av = domain.bits(a, &mut memo)?;
    let bv = domain.bits(b, &mut memo)?;
    let mut report = json!({"equivalent":av==bv,"variables":variables,"checks":domain.count});
    if let Some(bit) = (&av ^ &bv).trailing_zeros() {
        let env = variables
            .iter()
            .enumerate()
            .map(|(i, n)| (n, (bit >> i) & 1))
            .collect::<Map<_, _>>();
        report["counterexample"] =
            json!({"env":env,"a":u8::from(av.bit(bit)),"b":u8::from(bv.bit(bit))});
    }
    Ok(report)
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Query {
    Infix {
        text: String,
    },
    Canon {
        expression: Value,
    },
    Evaluate {
        expression: Value,
        env: Map<String, u8>,
    },
    Expand {
        expression: Value,
        comb: Map<String, Value>,
        stack: Vec<String>,
    },
    Normalize {
        expression: Value,
        complements: Map<String, String>,
    },
    Variables {
        expression: Value,
    },
    Table {
        expression: Value,
        variables: Vec<String>,
        max_vars: i64,
    },
    Equivalent {
        a: Value,
        b: Value,
        max_vars: i64,
    },
}
pub(crate) fn evaluate(q: Query) -> Result<Value, String> {
    match q {
        Query::Infix { text } => Ok(super::infix::expression(&text)?.json()),
        Query::Canon { expression } => Ok(Expr::parse(&expression)?.canon().json()),
        Query::Evaluate { expression, env } => Ok(json!(u8::from(
            Expr::parse(&expression)?.canon().evaluate(&env)?
        ))),
        Query::Expand {
            expression,
            comb,
            stack,
        } => {
            let defs = comb
                .into_iter()
                .map(|(k, v)| Ok((k, Expr::parse(&v)?)))
                .collect::<Result<_, String>>()?;
            Ok(Expr::parse(&expression)?.expand_from(&defs, stack)?.json())
        }
        Query::Normalize {
            expression,
            complements,
        } => Ok(Expr::parse(&expression)?
            .normalize_complements(&complements)?
            .json()),
        Query::Variables { expression } => {
            let mut out = Set::new();
            input_names(&expression, &mut out);
            Ok(json!(out))
        }
        Query::Table {
            expression,
            variables,
            max_vars,
        } => {
            let domain = Domain::new(&variables, max_vars)?;
            let bits = domain.table(&Expr::parse(&expression)?)?;
            Ok(json!({"hex":bits.to_str_radix(16),"checks":domain.count}))
        }
        Query::Equivalent { a, b, max_vars } => {
            equivalence(&Expr::parse(&a)?, &Expr::parse(&b)?, max_vars)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bit_order_and_first_witness_cross_a_word_boundary() {
        let vars = (0..7).map(|i| format!("v{i}")).collect::<Vec<_>>();
        let domain = Domain::new(&vars, 7).unwrap();
        let x = Expr::Var(vars[6].clone());
        let f = domain.table(&x).unwrap();
        assert_eq!(f.trailing_zeros(), Some(64));
        assert_eq!(f.bits(), 128);
        let e = Expr::Mux(
            Box::new(x),
            Box::new(Expr::Const(false)),
            Box::new(Expr::And(
                vars[..6].iter().cloned().map(Expr::Var).collect(),
            )),
        );
        let r = equivalence(&e, &Expr::Const(false), 7).unwrap();
        assert_eq!(
            r["counterexample"]["env"],
            json!({"v0":1,"v1":1,"v2":1,"v3":1,"v4":1,"v5":1,"v6":1})
        );
        assert_eq!(r["checks"], 128);
        assert!(equivalence(&e, &e, 6).is_err());
    }
}
