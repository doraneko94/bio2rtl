//! Prove asynchronous SET/RESET/HOLD recurrences, including exact hidden-state projection.
use super::{Map, Result, Set, Value, int, items, name, truthy};
use crate::event_expr::product;
use crate::semantic_json::{ints, refs};
use serde_json::json;
use std::collections::VecDeque;
type State = Map<String, i64>;
fn eval(e: &Value, regs: &State, gpio: i64) -> Option<i64> {
    let arg = |i| eval(&e[i], regs, gpio);
    Some(match e[0].as_str()? {
        "CONST" => int(&e[1]).ok()?,
        "REG" => *regs.get(e[1].as_str()?)?,
        "GPIO_INPUT" => gpio,
        "BIT_VALUE" => {
            let n = arg(1)?;
            n.checked_shr(int(&e[2]).ok()?.try_into().ok()?)
                .unwrap_or(if n < 0 { -1 } else { 0 })
                & 1
        }
        "OP" => {
            let mut vals = items(&e[2])
                .iter()
                .map(|x| eval(x, regs, gpio))
                .collect::<Option<Vec<_>>>()?
                .into_iter();
            match e[1].as_str()? {
                "AND" => vals.fold(i64::from(u32::MAX), |a, b| a & b),
                "OR" => vals.fold(0, |a, b| a | b),
                "XOR" => vals.fold(0, |a, b| a ^ b),
                "ADD" => i64::from(vals.fold(0u32, |a, b| a.wrapping_add(b as u32))),
                "SUB" => {
                    let first = vals.next()? as u32;
                    i64::from(vals.fold(first, |a, b| a.wrapping_sub(b as u32)))
                }
                _ => return None,
            }
        }
        k @ ("EQ" | "NE" | "ULT" | "UGE") => {
            let a = arg(1)?;
            let b = arg(2)?;
            i64::from(match k {
                "EQ" => a == b,
                "NE" => a != b,
                "ULT" => a < b,
                _ => a >= b,
            })
        }
        _ => return None,
    })
}
struct Model<'a> {
    basis: Map<&'a str, &'a Value>,
    rules: Vec<&'a Value>,
    inputs: Vec<(i64, Value)>,
}
impl<'a> Model<'a> {
    fn read(phase: &'a Value, bits: &[i64]) -> Result<Self> {
        let basis = items(&phase["predicate_basis"])
            .iter()
            .map(|r| Ok((name(&r["id"])?, &r["expression"])))
            .collect::<Result<_>>()?;
        let rules = items(&phase["update_rules"])
            .iter()
            .filter(|r| truthy(&r["materialize"]))
            .collect();
        let mut inputs = Vec::new();
        product(&vec![&[0, 1][..]; bits.len()], |values| {
            let mut gpio = 0i64;
            let mut levels = Map::new();
            for (&b, &v) in bits.iter().zip(values) {
                gpio |= v
                    .checked_shl(b as u32)
                    .ok_or("input bit outside GPIO range")?;
                levels.insert(b.to_string(), v);
            }
            inputs.push((gpio, json!(levels)));
            Ok(())
        })?;
        Ok(Self {
            basis,
            rules,
            inputs,
        })
    }
    fn guards(&self, state: &State, gpio: i64) -> Option<Map<&str, bool>> {
        self.basis
            .iter()
            .map(|(id, e)| Some((*id, eval(e, state, gpio)? != 0)))
            .collect()
    }
    fn outcomes(
        &self,
        r: &str,
        state: &State,
        gpio: i64,
        guards: &Map<&str, bool>,
    ) -> Option<Vec<i64>> {
        self.rules
            .iter()
            .filter(|rule| {
                rule["event_class"] == "EVENT_FREE"
                    && rule["target"] == r
                    && items(&rule["enable"]).iter().all(|l| {
                        l["basis"].as_str().and_then(|k| guards.get(k)).copied()
                            == Some(l.get("polarity").is_none_or(truthy))
                    })
            })
            .map(|rule| eval(&rule["outcome"], state, gpio))
            .collect()
    }
    fn direct(&self, reg: &str, bit: i64, reset: i64) -> Option<Value> {
        if !self
            .rules
            .iter()
            .any(|r| r["target"] == reg && r["event_class"] == "EVENT_FREE")
        {
            return None;
        }
        let mut table = Vec::new();
        for (gpio, levels) in &self.inputs {
            let mut next = [0, 1];
            for (i, n) in next.iter_mut().enumerate() {
                let q = i as i64;
                let regs = State::from([(reg.into(), q << bit)]);
                let guards = self.guards(&regs, *gpio)?;
                let vs = self
                    .outcomes(reg, &regs, *gpio, &guards)?
                    .into_iter()
                    .map(|v| (v >> bit) & 1)
                    .collect::<Set<_>>();
                if vs.len() > 1 {
                    return None;
                }
                *n = vs.first().copied().unwrap_or(q);
            }
            table.push(row(levels, next)?);
        }
        recurrence(
            table,
            reset,
            bit,
            "FULL_INPUT_CUBE_SET_RESET_HOLD_NO_TOGGLE",
        )
    }
    fn projected(
        &self,
        reg: &str,
        bit: i64,
        arch: &Map<&str, &Value>,
        storage: &Map<&str, &Value>,
    ) -> Option<Value> {
        let live: Vec<_> = storage
            .iter()
            .filter(|(_, d)| d["storage_bits"].as_i64().unwrap_or(0) > 0)
            .map(|(r, _)| *r)
            .collect();
        let hidden: Set<_> = live
            .iter()
            .filter(|&&r| r != reg && arch.get(r).is_none_or(|a| a["kind"] != "GPIO"))
            .copied()
            .collect();
        if !live.contains(&reg)
            || hidden.is_empty()
            || live
                .iter()
                .map(|r| storage[r]["storage_bits"].as_i64().unwrap_or(0))
                .sum::<i64>()
                > 12
        {
            return None;
        }
        for rule in &self.rules {
            let target = rule["target"].as_str()?;
            if target == reg || hidden.contains(target) {
                continue;
            }
            let mut references = Set::new();
            refs(&rule["outcome"], &mut references);
            for lit in items(&rule["enable"]) {
                if let Some(e) = self.basis.get(lit["basis"].as_str()?) {
                    refs(e, &mut references);
                }
            }
            if references.iter().any(|r| hidden.contains(r.as_str())) {
                return None;
            }
        }
        let mut reset = State::new();
        let mut masks = Map::new();
        for &r in &live {
            let a = arch.get(r);
            let initial = a.and_then(|a| a.get("reset"));
            let raw = if let Some(e) = initial {
                eval(e, &State::from([(r.into(), 0)]), 0)?
            } else {
                0
            };
            reset.insert(r.into(), raw);
            let w = a
                .and_then(|a| a["width"].as_u64())
                .filter(|w| *w != 0)
                .or(storage[r]["semantic_width"].as_u64())
                .filter(|w| *w != 0)
                .unwrap_or(32);
            masks.insert(r, if w >= 63 { i64::MAX } else { (1i64 << w) - 1 });
        }
        let mut seen = Set::from([reset.clone()]);
        let mut queue = VecDeque::from([reset.clone()]);
        let mut checks = 0;
        let mut outputs: Vec<[Set<i64>; 2]> = vec![[Set::new(), Set::new()]; self.inputs.len()];
        while let Some(state) = queue.pop_front() {
            for (idx, (gpio, _)) in self.inputs.iter().enumerate() {
                let guards = self.guards(&state, *gpio)?;
                let mut next = state.clone();
                for &r in &live {
                    let vs: Set<_> = self
                        .outcomes(r, &state, *gpio, &guards)?
                        .into_iter()
                        .collect();
                    if vs.len() > 1 {
                        return None;
                    }
                    if let Some(&v) = vs.first() {
                        next.insert(r.into(), v & masks[r]);
                    }
                }
                outputs[idx][((state[reg] >> bit) & 1) as usize].insert((next[reg] >> bit) & 1);
                checks += 1;
                if seen.insert(next.clone()) {
                    if seen.len() > 4096 {
                        return None;
                    }
                    queue.push_back(next);
                }
            }
        }
        let mut table = Vec::new();
        for ((_, levels), ys) in self.inputs.iter().zip(outputs) {
            let mut pair = [0, 1];
            for (n, vs) in pair.iter_mut().zip(ys) {
                if vs.len() > 1 {
                    return None;
                }
                if let Some(&v) = vs.first() {
                    *n = v;
                }
            }
            table.push(row(levels, pair)?);
        }
        let mut result = recurrence(
            table,
            reset[reg],
            bit,
            "EXACT_REACHABLE_EVENT_FREE_HIDDEN_STATE_QUOTIENT_SET_RESET_HOLD_NO_TOGGLE",
        )?;
        result["hidden_sources"] = json!(hidden);
        result["reachable_full_states"] = json!(seen.len());
        result["reachable_full_state_values"] = json!(seen);
        result["semantic_transition_checks"] = json!(checks);
        Some(result)
    }
}
fn row(levels: &Value, pair: [i64; 2]) -> Option<Value> {
    let op = match pair {
        [0, 1] => "HOLD",
        [1, 1] => "SET",
        [0, 0] => "RESET",
        _ => return None,
    };
    Some(json!({"inputs":levels,"action":op,"next_by_q":pair}))
}
fn recurrence(table: Vec<Value>, reset: i64, bit: i64, proof: &str) -> Option<Value> {
    table
        .iter()
        .any(|r| r["action"] != "HOLD")
        .then(|| json!({"truth_table":table,"reset_value":(reset>>bit)&1,"proof_model":proof}))
}
pub fn discover(
    phase: &Value,
    legal: &Value,
    reg: &str,
    bit: i64,
    arch: &Map<&str, &Value>,
    storage: &Map<&str, &Value>,
) -> Result<Option<Value>> {
    if legal["proof_model"] != "DETECTOR_FREE_INPUT_REACTIVE" {
        return Ok(None);
    }
    let bits = legal["topology"]
        .get("input_bits")
        .map(ints)
        .transpose()?
        .unwrap_or_default();
    if bits.len() > 8 {
        return Ok(None);
    }
    let m = Model::read(phase, &bits)?;
    let reset = arch
        .get(reg)
        .and_then(|a| a.get("reset"))
        .map_or(Some(0), |e| eval(e, &State::from([(reg.into(), 0)]), 0));
    let mut result = reset
        .and_then(|v| m.direct(reg, bit, v))
        .or_else(|| m.projected(reg, bit, arch, storage));
    if let Some(v) = &mut result {
        v["input_bits"] = json!(bits);
    }
    Ok(result)
}
