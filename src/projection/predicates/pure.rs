//! Enumerate a bounded pure architectural predicate on its complete physical bit cube.
use super::{Context, Result, Value, int, items, minimize, states};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
fn sources(e: &Value, out: &mut Vec<String>) -> bool {
    let xs = items(e);
    match e[0].as_str() {
        Some("REG") => {
            let Some(s) = e[1].as_str() else { return false };
            if !out.iter().any(|v| v == s) {
                out.push(s.into())
            }
            true
        }
        Some("GPIO_INPUT" | "SCHED_REG" | "GPIO_SAMPLE" | "GPIO_VALUE") => false,
        Some("CONST") => true,
        _ => xs.iter().skip(1).filter(|x| x.is_array()).all(|x| {
            if x[0].is_array() {
                items(x).iter().all(|y| sources(y, out))
            } else {
                sources(x, out)
            }
        }),
    }
}
fn evaluate(e: &Value, regs: &Map<String, u32>) -> Option<u32> {
    let shift = |n: u32, b: u32, left: bool| {
        if left {
            n.checked_shl(b).unwrap_or(0)
        } else {
            n.checked_shr(b).unwrap_or(0)
        }
    };
    match e[0].as_str()? {
        "CONST" => Some(int(&e[1]).ok()? as u32),
        "REG" => regs.get(e[1].as_str()?).copied(),
        "BIT_VALUE" => Some(
            shift(
                evaluate(&e[1], regs)?,
                u32::try_from(int(&e[2]).ok()?).ok()?,
                false,
            ) & 1,
        ),
        op @ ("EQ" | "NE") => Some(u32::from(
            (evaluate(&e[1], regs)? == evaluate(&e[2], regs)?) == (op == "EQ"),
        )),
        "OP" => {
            let mut vs = items(&e[2])
                .iter()
                .map(|x| evaluate(x, regs))
                .collect::<Option<Vec<_>>>()?
                .into_iter();
            Some(match e[1].as_str()? {
                "ADD" => vs.fold(0, u32::wrapping_add),
                "SUB" => {
                    let a = vs.next()?;
                    vs.fold(a, u32::wrapping_sub)
                }
                "AND" => vs.fold(u32::MAX, |a, b| a & b),
                "OR" => vs.fold(0, |a, b| a | b),
                "XOR" => vs.fold(0, |a, b| a ^ b),
                s @ ("SHL" | "SHR") if vs.len() == 2 => shift(vs.next()?, vs.next()?, s == "SHL"),
                _ => return None,
            })
        }
        _ => None,
    }
}
impl Context<'_> {
    pub(super) fn pure(&self, e: &Value, banks: &Value) -> Result<Option<Value>> {
        let mut src = Vec::new();
        if !sources(e, &mut src) || src.is_empty() {
            return Ok(None);
        }
        let phase = self.phase()?;
        let storage = items(&phase["storage_optimization"]["register_storage"]);
        let mut vars = Vec::new();
        let mut words = Vec::new();
        for s in src {
            let mut pairs = self.pairs(&s, banks)?;
            if pairs.is_empty() {
                return Ok(None);
            }
            pairs.sort();
            let mut ones = 0u32;
            if let Some(st) = storage.iter().rev().find(|r| r["register"] == s) {
                for b in items(&st["constant_one_bits"]) {
                    ones |= 1u32
                        .checked_shl(u32::try_from(int(b)?).map_err(|_| "negative bit")?)
                        .unwrap_or(0);
                }
            }
            let mut bits = Vec::new();
            for (bit, q, _) in pairs {
                bits.push((vars.len(), u32::try_from(bit).map_err(|_| "negative bit")?));
                vars.push(q);
            }
            words.push((s, ones, bits));
        }
        if vars.len() > 10 || vars.iter().collect::<Set<_>>().len() != vars.len() {
            return Ok(None);
        }
        let mut ones = Vec::new();
        for row in states(vars.len())? {
            let regs = words
                .iter()
                .map(|(s, constant, bits)| {
                    let v = bits.iter().fold(*constant, |w, (i, b)| {
                        w | u32::from(row[*i]).checked_shl(*b).unwrap_or(0)
                    });
                    (s.clone(), v)
                })
                .collect();
            let Some(v) = evaluate(e, &regs) else {
                return Ok(None);
            };
            if v & 1 != 0 {
                ones.push(row)
            }
        }
        minimize(vars, ones, Vec::new()).map(Some)
    }
}
