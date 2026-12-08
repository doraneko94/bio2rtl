//! Feasible symbolic executor expressions name distinct samples of the GPIO word.
use super::*;
use crate::event_dependencies::constant;
use crate::event_expr::{Expression, Registers};
#[derive(Clone)]
pub(super) struct Expr {
    pub states: Set<String>,
    pub samples: Map<String, u32>,
    pub raw: Value,
    exec: Result<Expression>,
}
fn translate(e: &Value) -> Result<Value> {
    match e[0].as_str() {
        Some("STATE" | "HW_STATE") => {
            let n = name(&e[1])?;
            Ok(json!(["REG", n]))
        }
        Some("GPIO_SAMPLE" | "GPIO_VALUE") => Ok(json!([
            "SCHED_REG",
            name(items(e).last().ok_or("empty GPIO sample")?)?
        ])),
        Some("CONST") => Ok(e.clone()),
        Some("BOOL") => Ok(json!(["CONST", i64::from(truthy(&e[1]))])),
        Some("OP") => {
            let op = name(&e[1])?;
            if !matches!(op, "AND" | "OR" | "XOR" | "ADD" | "SUB" | "SHL" | "SHR") {
                return Err(format!("unsupported FSE operation {op}"));
            }
            let args = array(&e[2])?
                .iter()
                .map(translate)
                .collect::<Result<Vec<_>>>()?;
            Ok(json!(["OP", op, args]))
        }
        Some(tag @ ("EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT")) => {
            Ok(json!([tag, translate(&e[1])?, translate(&e[2])?]))
        }
        _ => Err(format!("unsupported FSE expression {e}")),
    }
}
fn demanded(e: &Value, mask: u32, out: &mut Map<String, u32>) -> Result<()> {
    match e[0].as_str() {
        Some("GPIO_SAMPLE" | "GPIO_VALUE") => {
            *out.entry(name(items(e).last().ok_or("empty GPIO sample")?)?.into())
                .or_default() |= mask;
        }
        Some("OP") => {
            let args = array(&e[2])?;
            let op = name(&e[1])?;
            if let [a, b] = args {
                if let Some(v) = constant(b)? {
                    let d = match op {
                        "SHR" => Some(mask << (v & 31)),
                        "SHL" => Some(mask >> (v & 31)),
                        "AND" => Some(mask & v),
                        "OR" => Some(mask & !v),
                        "XOR" => Some(mask),
                        _ => None,
                    };
                    if let Some(d) = d {
                        return demanded(a, d, out);
                    }
                }
                if matches!(op, "AND" | "OR" | "XOR") {
                    if let Some(v) = constant(a)? {
                        return demanded(
                            b,
                            match op {
                                "AND" => mask & v,
                                "OR" => mask & !v,
                                _ => mask,
                            },
                            out,
                        );
                    }
                    demanded(a, mask, out)?;
                    return demanded(b, mask, out);
                }
            }
            for a in args {
                demanded(a, u32::MAX, out)?;
            }
        }
        Some("EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT") => {
            demanded(&e[1], u32::MAX, out)?;
            demanded(&e[2], u32::MAX, out)?;
        }
        Some("CONST" | "BOOL" | "STATE" | "HW_STATE") => (),
        _ => {
            for child in items(e).iter().skip(1) {
                demanded(child, mask, out)?;
            }
        }
    }
    Ok(())
}
impl Expr {
    pub fn new(raw: Value) -> Result<Self> {
        let mut states = Set::new();
        let mut samples = Map::new();
        demanded(&raw, u32::MAX, &mut samples)?;
        fn collect(e: &Value, states: &mut Set<String>) -> Result<()> {
            if matches!(e[0].as_str(), Some("STATE" | "HW_STATE")) {
                states.insert(name(&e[1])?.into());
            } else {
                for child in items(e) {
                    collect(child, states)?;
                }
            }
            Ok(())
        }
        collect(&raw, &mut states)?;
        // An operation in an infeasible transition is never evaluated.
        let exec = translate(&raw).and_then(|e| Expression::parse(&e));
        Ok(Self {
            raw,
            exec,
            states,
            samples,
        })
    }
    pub fn eval(&self, states: &Registers, gpio: &Registers) -> Result<i64> {
        self.exec
            .as_ref()
            .map_err(Clone::clone)?
            .eval(states, gpio, 0)
    }
}
fn hold(e: &Value, s: &str) -> bool {
    matches!(e[0].as_str(), Some("STATE" | "HW_STATE")) && items(e).len() == 2 && e[1] == s
}
fn recurrence(e: &Value, s: &str) -> &'static str {
    if hold(e, s) {
        return "HOLD";
    }
    match e[0].as_str() {
        Some("CONST") => "CONST",
        Some("STATE" | "HW_STATE") => "COPY",
        Some("OP") => {
            let args = items(&e[2]);
            let op = e[1].as_str().unwrap_or_default();
            if matches!(op, "ADD" | "SUB")
                && args.iter().any(|x| hold(x, s))
                && args.iter().any(|x| x[0] == "CONST")
            {
                "COUNT"
            } else if matches!(op, "SHL" | "SHR")
                || matches!(op, "OR" | "ADD")
                    && args
                        .iter()
                        .any(|x| x[0] == "OP" && matches!(x[1].as_str(), Some("SHL" | "SHR")))
            {
                "SHIFT"
            } else {
                "GENERAL"
            }
        }
        _ => "GENERAL",
    }
}
pub(super) struct Transition {
    pub constraints: Vec<(Expr, bool)>,
    pub changed: Map<String, Expr>,
    pub classes: Map<String, &'static str>,
}
impl Transition {
    pub fn new(row: &Value, states: &Map<String, super::analysis::Spec>) -> Result<Self> {
        let mut constraints = Vec::new();
        for c in items(&row["constraints"]) {
            let e = Expr::new(crate::semantic_literal::read(name(&c["predicate"])?)?)?;
            constraints.push((e, truthy(&c["polarity"])));
        }
        constraints.sort_by_key(|(e, _)| !e.samples.is_empty());
        let mut outcomes = Map::new();
        for field in ["physical_outcome", "semantic_outcome"] {
            for item in items(&row[field]) {
                let s = name(&item["state"])?;
                if states.contains_key(s) {
                    outcomes.insert(s.to_owned(), item["expr"].clone());
                }
            }
        }
        let mut changed = Map::new();
        let mut classes = Map::new();
        for (s, e) in outcomes {
            let kind = recurrence(&e, &s);
            classes.insert(s.clone(), kind);
            if kind != "HOLD" {
                changed.insert(s, Expr::new(e)?);
            }
        }
        Ok(Self {
            constraints,
            changed,
            classes,
        })
    }
}
