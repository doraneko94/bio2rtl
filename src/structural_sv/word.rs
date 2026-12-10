//! Elaborate the same Verilog expression grammar into gates or Boolean functions.
use super::{
    Map, Result, Set,
    dag::Op,
    label,
    syntax::{Expr, Model},
};
use num_traits::ToPrimitive;

pub(super) trait Logic {
    type Bit: Copy;
    const ZERO: Self::Bit;
    const ONE: Self::Bit;
    fn input(&mut self, name: String) -> Result<Self::Bit>;
    fn invert(&mut self, x: Self::Bit) -> Self::Bit;
    fn reduce(&mut self, op: Op, values: impl IntoIterator<Item = Self::Bit>) -> Self::Bit;
    fn xor(&mut self, x: Self::Bit, y: Self::Bit) -> Self::Bit;
    fn mux(&mut self, s: Self::Bit, t: Self::Bit, f: Self::Bit) -> Self::Bit;
    fn carry(&mut self, x: Self::Bit, y: Self::Bit, xy: Self::Bit, carry: Self::Bit) -> Self::Bit;
    fn cycle(n: &str) -> String {
        format!("combinational loop at {n}")
    }
}
pub(super) fn pad<B: Copy>(mut v: Vec<B>, w: usize, zero: B) -> Vec<B> {
    v.resize(w, zero);
    v
}
fn shift<B: Copy>(v: &[B], n: usize, left: bool, zero: B) -> Vec<B> {
    (0..v.len())
        .map(|i| {
            (if left {
                i.checked_sub(n)
            } else {
                i.checked_add(n)
            })
            .and_then(|i| v.get(i))
            .copied()
            .unwrap_or(zero)
        })
        .collect()
}
pub(super) struct Compile<'a, G: Logic> {
    pub(super) logic: G,
    fixed_shifts: bool,
    model: &'a Model,
    cache: Map<String, Vec<G::Bit>>,
    stack: Set<String>,
}
impl<'a, G: Logic> Compile<'a, G> {
    pub(super) fn new(model: &'a Model, logic: G, fixed_shifts: bool) -> Self {
        Self {
            logic,
            model,
            fixed_shifts,
            cache: Map::new(),
            stack: Set::new(),
        }
    }
    pub(super) fn signal(&mut self, n: &str) -> Result<Vec<G::Bit>> {
        if let Some(v) = self.cache.get(n) {
            return Ok(v.clone());
        }
        if !self.stack.insert(n.into()) {
            return Err(G::cycle(n));
        }
        let result = self.resolve(n);
        self.stack.remove(n);
        if let Ok(v) = &result {
            self.cache.insert(n.into(), v.clone());
        }
        result
    }
    fn resolve(&mut self, n: &str) -> Result<Vec<G::Bit>> {
        let w = self.model.widths.get(n).copied().unwrap_or(1);
        let v = if let Some(expr) = self.model.whole.get(n) {
            pad(self.eval(expr)?, w, G::ZERO)
        } else {
            let mut out = Vec::with_capacity(w);
            for i in 0..w {
                out.push(if let Some(expr) = self.model.bits.get(&(n.into(), i)) {
                    let bits = self.eval(expr)?;
                    self.logic.reduce(Op::Or, bits)
                } else {
                    self.logic.input(label(n, i))?
                });
            }
            out
        };
        Ok(v)
    }
    fn add(&mut self, a: Vec<G::Bit>, b: Vec<G::Bit>, mut carry: G::Bit) -> Vec<G::Bit> {
        let mut out = Vec::new();
        for (x, y) in a.into_iter().zip(b) {
            let xy = self.logic.xor(x, y);
            out.push(self.logic.xor(xy, carry));
            carry = self.logic.carry(x, y, xy, carry);
        }
        out
    }
    pub(super) fn eval(&mut self, z: &Expr) -> Result<Vec<G::Bit>> {
        let v = match z {
            Expr::Num(w, n) => (0..*w)
                .map(|i| if n.bit(i as u64) { G::ONE } else { G::ZERO })
                .collect(),
            Expr::Id(n) => return self.signal(n),
            Expr::Index(e, i) => vec![*self.eval(e)?.get(*i).unwrap_or(&G::ZERO)],
            Expr::Select(e, hi, lo) => {
                let v = self.eval(e)?;
                (0..=hi.abs_diff(*lo))
                    .map(|i| {
                        v.get(if hi >= lo { lo + i } else { lo - i })
                            .copied()
                            .unwrap_or(G::ZERO)
                    })
                    .collect()
            }
            Expr::Concat(es) => {
                let values = es
                    .iter()
                    .map(|e| self.eval(e))
                    .collect::<Result<Vec<_>>>()?;
                values.into_iter().rev().flatten().collect()
            }
            Expr::Unary(op, e) => {
                let a = self.eval(e)?;
                match op.as_str() {
                    "~" => a.into_iter().map(|x| self.logic.invert(x)).collect(),
                    "!" => {
                        let x = self.logic.reduce(Op::Or, a);
                        vec![self.logic.invert(x)]
                    }
                    "-" => {
                        let w = a.len();
                        let inverted = a.into_iter().map(|x| self.logic.invert(x)).collect();
                        self.add(inverted, pad(vec![G::ONE], w, G::ZERO), G::ZERO)
                    }
                    _ => return Err(format!("unknown unary {op}")),
                }
            }
            Expr::Mux(s, t, f) => {
                let selector = self.eval(s)?;
                let selector = self.logic.reduce(Op::Or, selector);
                let a = self.eval(t)?;
                let b = self.eval(f)?;
                let w = a.len().max(b.len());
                pad(a, w, G::ZERO)
                    .into_iter()
                    .zip(pad(b, w, G::ZERO))
                    .map(|(x, y)| self.logic.mux(selector, x, y))
                    .collect()
            }
            Expr::Binary(op, x, y) => {
                let a = self.eval(x)?;
                if matches!(op.as_str(), "<<" | ">>") {
                    let left = op == "<<";
                    if let Expr::Num(_, n) = y.as_ref() {
                        return Ok(shift(&a, n.to_usize().unwrap_or(usize::MAX), left, G::ZERO));
                    }
                    if self.fixed_shifts {
                        return Err(match y.as_ref() {
                            Expr::Id(n) => format!(
                                "ValueError: invalid literal for int() with base 10: '{}'",
                                n
                            ),
                            _ => "TypeError: argument of type 'N' is not iterable".into(),
                        });
                    }
                    let mut cur = a;
                    for (j, select) in self.eval(y)?.into_iter().enumerate() {
                        let shifted = shift(
                            &cur,
                            1usize.checked_shl(j as u32).unwrap_or(usize::MAX),
                            left,
                            G::ZERO,
                        );
                        for (b, next) in cur.iter_mut().zip(shifted) {
                            *b = self.logic.mux(select, next, *b);
                        }
                    }
                    return Ok(cur);
                }
                if matches!(op.as_str(), "&&" | "||") {
                    let x = self.logic.reduce(Op::Or, a);
                    let bits = self.eval(y)?;
                    let y = self.logic.reduce(Op::Or, bits);
                    return Ok(vec![
                        self.logic
                            .reduce(if op == "&&" { Op::And } else { Op::Or }, [x, y]),
                    ]);
                }
                let b = self.eval(y)?;
                let w = a.len().max(b.len());
                let a = pad(a, w, G::ZERO);
                let b = pad(b, w, G::ZERO);
                match op.as_str() {
                    "+" => self.add(a, b, G::ZERO),
                    "-" => {
                        let neg = b.into_iter().map(|x| self.logic.invert(x)).collect();
                        self.add(a, neg, G::ONE)
                    }
                    "&" | "|" | "^" => a
                        .into_iter()
                        .zip(b)
                        .map(|(x, y)| match op.as_str() {
                            "&" => self.logic.reduce(Op::And, [x, y]),
                            "|" => self.logic.reduce(Op::Or, [x, y]),
                            _ => self.logic.xor(x, y),
                        })
                        .collect(),
                    "==" | "!=" => {
                        let bits = a
                            .into_iter()
                            .zip(b)
                            .map(|(x, y)| {
                                let diff = self.logic.xor(x, y);
                                self.logic.invert(diff)
                            })
                            .collect::<Vec<_>>();
                        let eq = self.logic.reduce(Op::And, bits);
                        vec![if op == "==" {
                            eq
                        } else {
                            self.logic.invert(eq)
                        }]
                    }
                    _ => return Err(format!("unknown binary {op}")),
                }
            }
        };
        Ok(v)
    }
}
