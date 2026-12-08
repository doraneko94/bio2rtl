//! Render RV32 expressions in the word or individual-bit form requested by the backend.
use super::{Map, Result, int, name};
use crate::event_dependencies::word;
use serde_json::Value;
pub(super) const ZERO: &str = "1'b0";
pub(super) const ONE: &str = "1'b1";
pub(super) fn boolean(v: bool) -> &'static str {
    if v { ONE } else { ZERO }
}
pub(super) fn id(s: &str) -> String {
    let mut output = String::new();
    if s.is_empty() || s.starts_with(|ch: char| ch.is_ascii_digit()) {
        output.push('_');
    }
    for c in s.chars() {
        output.push(if c.is_ascii_alphanumeric() || c == '$' {
            c
        } else {
            '_'
        });
    }
    output
}
pub(super) fn detector(s: &str) -> String {
    format!("det_{}", id(s))
}
pub(super) fn event(s: &str) -> String {
    format!("evt_{}", id(&s.to_lowercase().replace('+', "_and_")))
}
pub(crate) struct Renderer<'a> {
    pub widths: Map<&'a str, i64>,
    pub precise: bool,
}
impl Renderer<'_> {
    fn raw_bit(&self, e: &Value, precise: bool) -> Result<String> {
        let b = &e[1];
        let idx = int(&e[2])?;
        match b[0].as_str() {
            Some("REG" | "SCHED_REG") => Ok(format!("{}[{idx}]", self.word(b, precise)?)),
            Some("GPIO_INPUT") if precise => Ok(format!("gpio_in[{idx}]")),
            _ => Ok(format!(
                "(({} >> 32'd{idx}) & 32'd1)",
                self.word(b, precise)?
            )),
        }
    }
    pub fn render(&self, e: &Value) -> Result<String> {
        self.word(e, self.precise)
    }
    fn word(&self, e: &Value, precise: bool) -> Result<String> {
        let tag = name(&e[0])?;
        Ok(match tag {
            "CONST" => format!("32'd{}", word(&e[1])?),
            "REG" => format!("r_{}", id(name(&e[1])?)),
            "SCHED_REG" => format!("sched_{}", id(name(&e[1])?)),
            "GPIO_INPUT" => "gpio_in".into(),
            "BIT_VALUE" => {
                let raw = self.raw_bit(e, precise)?;
                if precise {
                    format!("{{{{31{{1'b0}}}}, {raw}}}")
                } else {
                    raw
                }
            }
            "OP" => {
                let op = match e[1].as_str() {
                    Some("ADD") => "+",
                    Some("SUB") => "-",
                    Some("AND") => "&",
                    Some("OR") => "|",
                    Some("XOR") => "^",
                    Some("SHL") => "<<",
                    Some("SHR") => ">>",
                    _ => return Err(format!("unsupported arithmetic {e}")),
                };
                let Some([a, b]) = e[2].as_array().map(Vec::as_slice) else {
                    return Err(format!("expected two operands in {e}"));
                };
                format!(
                    "({} {op} {})",
                    self.word(a, precise)?,
                    self.word(b, precise)?
                )
            }
            "EQ_CONST" => self.word(&serde_json::json!(["EQ", e[1], ["CONST", e[2]]]), precise)?,
            "EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT" => {
                let (a, b) = (&e[1], &e[2]);
                let eq = matches!(tag, "EQ" | "NE");
                if eq && precise {
                    for (bit, c) in [(a, b), (b, a)] {
                        if bit[0] == "BIT_VALUE" && c[0] == "CONST" && word(&c[1])? <= 1 {
                            let raw = self.raw_bit(bit, true)?;
                            return Ok(if (tag == "EQ") == (int(&c[1])? & 1 == 1) {
                                raw
                            } else {
                                format!("~({raw})")
                            });
                        }
                    }
                }
                let operand = |x: &Value, other: &Value| -> Result<String> {
                    if precise && eq && x[0] == "CONST" && other[0] == "REG" {
                        let w = *self.widths.get(name(&other[1])?).unwrap_or(&32);
                        let v = word(&x[1])?;
                        if (0..32).contains(&w) && v < 1 << w {
                            return Ok(format!("{w}'d{v}"));
                        }
                    }
                    self.word(x, precise)
                };
                let left = operand(a, b)?;
                let right = operand(b, a)?;
                match tag {
                    "EQ" => format!("({left} == {right})"),
                    "NE" => format!("({left} != {right})"),
                    "ULT" => format!("($unsigned({left}) < $unsigned({right}))"),
                    "UGE" => format!("($unsigned({left}) >= $unsigned({right}))"),
                    "SLT" => format!("($signed({left}) < $signed({right}))"),
                    _ => format!("~($signed({left}) < $signed({right}))"),
                }
            }
            _ => return Err(format!("unsupported Dedicated Event expression {e}")),
        })
    }
    pub fn bit(&self, e: &Value, bit: i64, lower: bool) -> Result<String> {
        if !(0..32).contains(&bit) {
            return Ok(ZERO.into());
        }
        let tag = name(&e[0])?;
        Ok(match tag {
            "CONST" => boolean((word(&e[1])? >> bit) & 1 != 0).into(),
            "REG" => {
                let r = name(&e[1])?;
                if bit < *self.widths.get(r).unwrap_or(&32) {
                    format!("r_{}[{bit}]", id(r))
                } else {
                    ZERO.into()
                }
            }
            "SCHED_REG" if bit == 0 => format!("sched_{}[0]", id(name(&e[1])?)),
            "BIT_VALUE" if bit == 0 => self.raw_bit(e, true)?,
            "SCHED_REG" | "BIT_VALUE" => ZERO.into(),
            "GPIO_INPUT" if lower => format!("gpio_in[{bit}]"),
            "OP" if lower && e[2].as_array().is_some_and(|x| x.len() == 2) => {
                let (a, b) = (&e[2][0], &e[2][1]);
                match name(&e[1])? {
                    op @ ("AND" | "OR" | "XOR") => {
                        logic(op, self.bit(a, bit, true)?, self.bit(b, bit, true)?)
                    }
                    op @ ("SHL" | "SHR") if b[0] == "CONST" => {
                        let n = i64::from(word(&b[1])?);
                        self.bit(a, if op == "SHL" { bit - n } else { bit + n }, true)?
                    }
                    op @ ("ADD" | "SUB") => {
                        let mut carry = boolean(op == "SUB").to_string();
                        for idx in 0..=bit {
                            let x = self.bit(a, idx, true)?;
                            let mut y = self.bit(b, idx, true)?;
                            if op == "SUB" {
                                y = not(y);
                            }
                            if idx == bit {
                                return Ok(logic("XOR", logic("XOR", x, y), carry));
                            }
                            let xy = logic("AND", x.clone(), y.clone());
                            carry = logic(
                                "OR",
                                logic("OR", xy, logic("AND", x, carry.clone())),
                                logic("AND", y, carry),
                            );
                        }
                        unreachable!()
                    }
                    _ => self.select(e, bit, true)?,
                }
            }
            _ => self.select(e, bit, lower || self.precise)?,
        })
    }
    fn select(&self, e: &Value, bit: i64, precise: bool) -> Result<String> {
        Ok(format!(
            "((({} >> 32'd{bit}) & 32'd1) != 32'd0)",
            self.word(e, precise)?
        ))
    }
}
fn not(s: String) -> String {
    match s.as_str() {
        ZERO => ONE.into(),
        ONE => ZERO.into(),
        s if s.starts_with("~(") && s.ends_with(')') => s[2..s.len() - 1].into(),
        _ => format!("~({s})"),
    }
}
fn logic(op: &str, a: String, b: String) -> String {
    match (op, a.as_str(), b.as_str()) {
        ("AND", ZERO, _) | ("AND", _, ZERO) => ZERO.into(),
        ("OR", ONE, _) | ("OR", _, ONE) => ONE.into(),
        ("AND", ONE, _) | ("OR" | "XOR", ZERO, _) => b,
        ("AND", _, ONE) | ("OR" | "XOR", _, ZERO) => a,
        ("XOR", ONE, _) => not(b),
        ("XOR", _, ONE) => not(a),
        ("XOR", _, _) if a == b => ZERO.into(),
        _ if a == b => a,
        _ => {
            let symbol = match op {
                "AND" => "&",
                "OR" => "|",
                _ => "^",
            };
            format!("({a} {symbol} {b})")
        }
    }
}
