//! Canonical Boolean expression trees shared by logic synthesis and cell selection.
mod expand;
mod infix;
pub mod proof;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Expr {
    Const(bool),
    Var(String),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Xor(Box<Expr>, Box<Expr>),
    Xnor(Box<Expr>, Box<Expr>),
    Mux(Box<Expr>, Box<Expr>, Box<Expr>),
}

impl Expr {
    pub fn evaluate(&self, env: &std::collections::BTreeMap<String, u8>) -> Result<bool, String> {
        Ok(match self {
            Self::Const(b) => *b,
            Self::Var(n) => {
                *env.get(n)
                    .ok_or_else(|| format!("unknown proof input {n}"))?
                    != 0
            }
            Self::Not(x) => !x.evaluate(env)?,
            Self::And(xs) => {
                for x in xs {
                    if !x.evaluate(env)? {
                        return Ok(false);
                    }
                }
                true
            }
            Self::Or(xs) => {
                for x in xs {
                    if x.evaluate(env)? {
                        return Ok(true);
                    }
                }
                false
            }
            Self::Xor(a, b) => a.evaluate(env)? ^ b.evaluate(env)?,
            Self::Xnor(a, b) => a.evaluate(env)? == b.evaluate(env)?,
            Self::Mux(s, a, b) => if s.evaluate(env)? { b } else { a }.evaluate(env)?,
        })
    }

    pub fn parse(v: &Value) -> Result<Self, String> {
        let a = v
            .as_array()
            .ok_or_else(|| format!("expected Boolean expression, got {v}"))?;
        match a.as_slice() {
            [op, c] if op == "CONST" => match c.as_u64() {
                Some(n @ 0..=1) => Ok(Self::Const(n == 1)),
                _ => Err(format!("invalid Boolean constant: {c}")),
            },
            [op, n] if op == "VAR" => n
                .as_str()
                .map(|v| Self::Var(v.into()))
                .ok_or_else(|| format!("invalid variable: {n}")),
            [op, e] if op == "NOT" => Ok(Self::Not(Box::new(Self::parse(e)?))),
            [op, args] if op == "AND" || op == "OR" => {
                let xs = args
                    .as_array()
                    .ok_or("expected Boolean operands")?
                    .iter()
                    .map(Self::parse)
                    .collect::<Result<_, _>>()?;
                Ok(if op == "AND" {
                    Self::And(xs)
                } else {
                    Self::Or(xs)
                })
            }
            [op, a, b] if op == "XOR" || op == "XNOR" => {
                let a = Box::new(Self::parse(a)?);
                let b = Box::new(Self::parse(b)?);
                Ok(if op == "XOR" {
                    Self::Xor(a, b)
                } else {
                    Self::Xnor(a, b)
                })
            }
            [op, s, a, b] if op == "MUX" => Ok(Self::Mux(
                Box::new(Self::parse(s)?),
                Box::new(Self::parse(a)?),
                Box::new(Self::parse(b)?),
            )),
            _ => Err(format!("invalid Boolean expression: {v}")),
        }
    }
    pub fn json(&self) -> Value {
        match self {
            Self::Const(b) => json!(["CONST", u8::from(*b)]),
            Self::Var(n) => json!(["VAR", n]),
            Self::Not(e) => json!(["NOT", e.json()]),
            Self::And(xs) | Self::Or(xs) => {
                json!([self.tag(), xs.iter().map(Self::json).collect::<Vec<_>>()])
            }
            Self::Xor(a, b) | Self::Xnor(a, b) => json!([self.tag(), a.json(), b.json()]),
            Self::Mux(s, a, b) => json!(["MUX", s.json(), a.json(), b.json()]),
        }
    }
    fn tag(&self) -> &'static str {
        match self {
            Self::Const(_) => "CONST",
            Self::Var(_) => "VAR",
            Self::Not(_) => "NOT",
            Self::And(_) => "AND",
            Self::Or(_) => "OR",
            Self::Xor(..) => "XOR",
            Self::Xnor(..) => "XNOR",
            Self::Mux(..) => "MUX",
        }
    }
    pub fn repr(&self) -> String {
        let arg = match self {
            Self::Const(b) => u8::from(*b).to_string(),
            Self::Var(n) => {
                let q = if n.contains('\'') && !n.contains('"') {
                    '"'
                } else {
                    '\''
                };
                let mut s = String::from(q);
                for c in n.chars() {
                    match c {
                        '\n' => s.push_str("\\n"),
                        '\r' => s.push_str("\\r"),
                        '\t' => s.push_str("\\t"),
                        '\\' => s.push_str("\\\\"),
                        _ if c == q => {
                            s.push('\\');
                            s.push(c)
                        }
                        _ if c.is_control() && u32::from(c) < 256 => {
                            s.push_str(&format!("\\x{:02x}", u32::from(c)))
                        }
                        _ => s.push(c),
                    }
                }
                s.push(q);
                s
            }
            Self::Not(e) => e.repr(),
            Self::And(xs) | Self::Or(xs) => {
                let sep = if xs.len() == 1 { "," } else { "" };
                format!(
                    "({}{sep})",
                    xs.iter().map(Self::repr).collect::<Vec<_>>().join(", ")
                )
            }
            Self::Xor(a, b) | Self::Xnor(a, b) => format!("{}, {}", a.repr(), b.repr()),
            Self::Mux(s, a, b) => format!("{}, {}, {}", s.repr(), a.repr(), b.repr()),
        };
        format!("('{}', {arg})", self.tag())
    }
    pub fn canon(self) -> Self {
        let and = matches!(self, Self::And(_));
        let xor = matches!(self, Self::Xor(..));
        match self {
            Self::Not(e) => match e.canon() {
                Self::Const(b) => Self::Const(!b),
                Self::Not(v) => v.canon(),
                v => Self::Not(Box::new(v)),
            },
            Self::And(xs) | Self::Or(xs) => {
                let mut vals = HashSet::new();
                for x in xs {
                    match x.canon() {
                        Self::And(z) if and => vals.extend(z),
                        Self::Or(z) if !and => vals.extend(z),
                        Self::Const(b) if b != and => return Self::Const(b),
                        Self::Const(_) => {}
                        v => {
                            vals.insert(v);
                        }
                    }
                }
                let mut result: Vec<_> = vals
                    .iter()
                    .filter(|v| match v {
                        Self::And(children) if !and => !children.iter().any(|x| vals.contains(x)),
                        Self::Or(children) if and => !children.iter().any(|x| vals.contains(x)),
                        _ => true,
                    })
                    .cloned()
                    .collect();
                result.sort_by_cached_key(Self::repr);
                match result.len() {
                    0 => Self::Const(and),
                    1 => result.remove(0),
                    _ if and => Self::And(result),
                    _ => Self::Or(result),
                }
            }
            Self::Xor(a, b) | Self::Xnor(a, b) => {
                let mut a = a.canon();
                let mut b = b.canon();
                if a.repr() > b.repr() {
                    std::mem::swap(&mut a, &mut b);
                }
                if a == b {
                    return Self::Const(!xor);
                }
                if let Self::Const(v) = a {
                    return if v == xor { Self::Not(Box::new(b)) } else { b };
                }
                if xor {
                    Self::Xor(Box::new(a), Box::new(b))
                } else {
                    Self::Xnor(Box::new(a), Box::new(b))
                }
            }
            Self::Mux(s, a, b) => {
                let s = s.canon();
                let a = a.canon();
                let b = b.canon();
                match s {
                    Self::Const(true) => b,
                    Self::Const(false) => a,
                    _ if a == b => a,
                    _ => Self::Mux(Box::new(s), Box::new(a), Box::new(b)),
                }
            }
            v => v,
        }
    }
}
