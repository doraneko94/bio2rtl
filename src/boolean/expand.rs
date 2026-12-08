//! Inline named combinational nets while preserving storage and primitive boundaries.
use super::Expr;
use std::collections::BTreeMap;
impl Expr {
    pub fn substitute(
        &self,
        f: &mut impl FnMut(&str) -> Result<Expr, String>,
    ) -> Result<Self, String> {
        let child = |x: &Expr, f: &mut _| x.substitute(f).map(Box::new);
        Ok(match self {
            Self::Var(v) => return f(v),
            Self::Const(_) => self.clone(),
            Self::Not(x) => Self::Not(child(x, f)?),
            Self::And(xs) => Self::And(
                xs.iter()
                    .map(|x| x.substitute(f))
                    .collect::<Result<_, _>>()?,
            ),
            Self::Or(xs) => Self::Or(
                xs.iter()
                    .map(|x| x.substitute(f))
                    .collect::<Result<_, _>>()?,
            ),
            Self::Xor(a, b) => Self::Xor(child(a, f)?, child(b, f)?),
            Self::Xnor(a, b) => Self::Xnor(child(a, f)?, child(b, f)?),
            Self::Mux(s, a, b) => Self::Mux(child(s, f)?, child(a, f)?, child(b, f)?),
        })
    }
    pub fn expand_named(&self, comb: &BTreeMap<String, Expr>) -> Result<Expr, String> {
        self.expand_from(comb, Vec::new())
    }

    pub(crate) fn expand_from(
        &self,
        comb: &BTreeMap<String, Expr>,
        mut stack: Vec<String>,
    ) -> Result<Expr, String> {
        fn expand(
            e: &Expr,
            signals: &BTreeMap<String, Expr>,
            stack: &mut Vec<String>,
            memo: &mut BTreeMap<String, Expr>,
        ) -> Result<Expr, String> {
            e.substitute(&mut |name| {
                match name {
                    "1'b0" | "0" => return Ok(Expr::Const(false)),
                    "1'b1" | "1" => return Ok(Expr::Const(true)),
                    _ => (),
                }
                if let Some(v) = memo.get(name) {
                    return Ok(v.clone());
                }
                let Some(next) = signals.get(name) else {
                    return Ok(Expr::Var(name.into()));
                };
                if stack.iter().any(|v| v == name) {
                    let path: Vec<_> = stack.iter().map(String::as_str).chain([name]).collect();
                    return Err(format!(
                        "comb expansion cycle {}",
                        crate::semantic_literal::tuple_repr(&serde_json::json!(path))
                    ));
                }
                stack.push(name.into());
                let result = expand(next, signals, stack, memo)?;
                stack.pop();
                memo.insert(name.into(), result.clone());
                Ok(result)
            })
        }
        expand(self, comb, &mut stack, &mut BTreeMap::new())
    }
    pub fn normalize_complements(&self, qb: &BTreeMap<String, String>) -> Result<Expr, String> {
        self.substitute(&mut |n| {
            Ok(match n {
                "1'b0" | "0" => Self::Const(false),
                "1'b1" | "1" => Self::Const(true),
                _ => qb.get(n).map_or_else(
                    || Self::Var(n.into()),
                    |q| Self::Not(Box::new(Self::Var(q.clone()))),
                ),
            })
        })
    }
}
