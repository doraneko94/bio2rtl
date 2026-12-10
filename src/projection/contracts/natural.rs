//! Lower state updated by a single scheduler event over the retained bits and guard cube.
use super::*;
use crate::semantic_json::ints;
use num_bigint::BigInt;
use num_traits::{One, ToPrimitive, Zero};

fn outcome(e: &Value, reg: &str, cur: &BigInt, mask: &BigInt) -> Result<BigInt> {
    let n = match e.get(0).and_then(Value::as_str) {
        Some("CONST") => e[1]
            .as_str()
            .map_or_else(|| e[1].to_string(), str::to_owned)
            .parse::<BigInt>()
            .map_err(|e| e.to_string())?,
        Some("REG") => {
            if e[1] != reg {
                return Err("cross-register outcome".into());
            }
            cur.clone()
        }
        Some("OP") => {
            let mut vs = items(&e[2])
                .iter()
                .map(|x| outcome(x, reg, cur, mask))
                .collect::<Result<Vec<_>>>()?
                .into_iter();
            match name(&e[1])? {
                "ADD" => vs.sum(),
                "SUB" => {
                    let first = vs.next().ok_or("SUB arity")?;
                    vs.fold(first, |a, b| a - b)
                }
                "AND" => vs.fold(mask.clone(), |a, b| a & b),
                "OR" => vs.fold(BigInt::zero(), |a, b| a | b),
                "XOR" => vs.fold(BigInt::zero(), |a, b| a ^ b),
                op @ ("SHR" | "SHL") => {
                    if vs.len() != 2 {
                        return Err(format!("{op} arity"));
                    }
                    let a = vs.next().unwrap();
                    let sh = vs.next().unwrap().to_usize();
                    if let Some(i) = sh.filter(|&v| (v as u64) < mask.bits()) {
                        if op == "SHR" { a >> i } else { a << i }
                    } else {
                        BigInt::zero()
                    }
                }
                _ => return Err(format!("unsupported outcome {}", repr(e))),
            }
        }
        _ => return Err(format!("unsupported outcome {}", repr(e))),
    };
    Ok(n & mask)
}
fn sname(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
fn idx(n: i64) -> Result<usize> {
    n.try_into()
        .map_err(|_| "negative semantic width or bit position".into())
}
struct Cube {
    bits: Vec<usize>,
    width: usize,
    ones: BigInt,
    unknown: BigInt,
}
impl Cube {
    fn new(bits: Vec<usize>, st: &Value) -> Result<Self> {
        let width = st
            .get("semantic_width")
            .filter(|v| truthy(v))
            .map(int)
            .transpose()?
            .map(idx)
            .transpose()?
            .unwrap_or_else(|| bits.iter().max().map_or(0, |v| v + 1));
        let bound = |key: &str| -> Result<Set<usize>> {
            items(&st[key]).iter().map(|v| idx(int(v)?)).collect()
        };
        let mut zero = bound("constant_zero_bits")?;
        let one = bound("constant_one_bits")?;
        if st["storage_kind"] == "NARROW_ZERO_EXTEND" {
            let kept = st
                .get("storage_bits")
                .map(int)
                .transpose()?
                .map(idx)
                .transpose()?
                .unwrap_or(bits.len());
            zero.extend(kept..width);
        }
        let known = bits.iter().copied().collect::<Set<_>>();
        let unknown = (0..width)
            .filter(|b| !known.contains(b) && !zero.contains(b) && !one.contains(b))
            .fold(BigInt::zero(), |v, b| v | (BigInt::one() << b));
        Ok(Self {
            bits,
            width,
            unknown,
            ones: one
                .iter()
                .fold(BigInt::zero(), |v, b| v | (BigInt::one() << b)),
        })
    }
    fn columns(
        &self,
        register: &str,
        rules: &[&Value],
        ids: &[String],
    ) -> Result<(Vec<Vec<Vec<u8>>>, usize)> {
        let mask = (BigInt::one() << self.width) - 1u8;
        let mut columns = vec![Vec::new(); self.bits.len()];
        let mut count = 0;
        for q in predicates::states(self.bits.len())? {
            let base = self
                .bits
                .iter()
                .zip(&q)
                .fold(self.ones.clone(), |v, (&b, x)| v | (BigInt::from(*x) << b));
            let mut variants = vec![base.clone()];
            if !self.unknown.is_zero() {
                variants.push(base | &self.unknown);
            }
            for b in predicates::states(ids.len())? {
                let env = ids
                    .iter()
                    .zip(&b)
                    .map(|(n, v)| (n.as_str(), *v))
                    .collect::<Map<_, _>>();
                let active: Vec<_> = rules
                    .iter()
                    .filter(|r| {
                        items(&r["enable"]).iter().all(|e| {
                            e["basis"].as_str().and_then(|id| env.get(id))
                                == Some(&u8::from(truthy(&e["polarity"])))
                        })
                    })
                    .collect();
                let mut next = Set::new();
                for cur in &variants {
                    let keep = |n: &BigInt| {
                        self.bits
                            .iter()
                            .map(|&i| u8::from(n.bit(i as u64)))
                            .collect::<Vec<_>>()
                    };
                    if active.is_empty() {
                        next.insert(keep(cur));
                    } else {
                        for r in &active {
                            next.insert(keep(&outcome(&r["outcome"], register, cur, &mask)?));
                        }
                    }
                }
                if next.len() != 1 {
                    return Err(format!(
                        "natural EVENT_ONLY recurrence conflict {register}: state={}, basis={}, rules={}, projected={}",
                        repr(&json!(q)),
                        repr(&json!(env)),
                        repr(&json!(
                            active.iter().map(|r| &r["rule_id"]).collect::<Vec<_>>()
                        )),
                        repr(&json!(next))
                    ));
                }
                let key = q.iter().chain(&b).copied().collect::<Vec<_>>();
                for (i, v) in next.pop_first().unwrap().into_iter().enumerate() {
                    if v == 1 {
                        columns[i].push(key.clone());
                    }
                }
                count += 1;
            }
        }
        Ok((columns, count))
    }
}
impl Context<'_> {
    pub(super) fn event_storage(&self, python_types: bool) -> Result<Value> {
        let phase = self.phase()?;
        let arch = self.read("architecture_ir_v16_stage3_seedless.json")?;
        let states = items(&arch["physical_state"])
            .iter()
            .filter(|r| {
                r["proof"] == "phase_ir_natural_storage" && r["clock_domain"] == "EVENT_ONLY"
            })
            .collect::<Vec<_>>();
        if states.is_empty() {
            return Err("no natural EVENT_ONLY state is applicable".into());
        }
        let iface = self.interface_binding(Binding::Event, true)?;
        if !truthy(&iface) {
            return Err("no scheduler event interface for natural EVENT_ONLY state".into());
        }
        let mut ins = Set::from(["reset".to_owned()]);
        let mut outs = Vec::new();
        let mut comb = Map::new();
        let mut dffs = Vec::new();
        let mut proofs = Vec::new();
        let mut aliases = Map::new();
        let mut bank_plan = None;
        for entry in states {
            let reg = name(&entry["semantic_source"])?;
            let mut bits = entry
                .get("semantic_bits")
                .map(ints)
                .transpose()?
                .unwrap_or_default();
            if bits.is_empty() {
                bits.extend(0..entry.get("bits").map_or(Ok(0), int)?);
            }
            let mut active = strings(&entry["natural_update_domain"]["active_event_classes"])?;
            active.sort();
            let [ev] = active.as_slice() else {
                return Err(format!(
                    "natural EVENT_ONLY state {reg} requires exactly one canonical active event, got {}",
                    repr(&json!(active))
                ));
            };
            let clock = iface["event_nets"][ev]
                .as_str()
                .ok_or_else(|| format!("event {ev} has no neutral event net"))?;
            ins.insert(clock.into());
            let st = items(&phase["storage_optimization"]["register_storage"])
                .iter()
                .rev()
                .find(|r| r["register"] == reg)
                .ok_or_else(|| format!("missing storage row for {reg}"))?;
            let cube = Cube::new(bits.iter().map(|&b| idx(b)).collect::<Result<_>>()?, st)?;
            let rules = items(&phase["update_rules"])
                .iter()
                .filter(|r| {
                    r["target"] == reg
                        && r["event_class"]
                            .as_str()
                            .unwrap_or("")
                            .split('+')
                            .any(|x| x == ev)
                })
                .collect::<Vec<_>>();
            let ids = rules
                .iter()
                .flat_map(|r| items(&r["enable"]))
                .map(|e| name(&e["basis"]).map(str::to_owned))
                .collect::<Result<Set<_>>>()?
                .into_iter()
                .collect::<Vec<_>>();
            let q = bits
                .iter()
                .map(|b| format!("nat_{}_b{b}", sname(reg)))
                .collect::<Vec<_>>();
            let mut vars = q.clone();
            for id in &ids {
                let e = items(&phase["predicate_basis"])
                    .iter()
                    .rev()
                    .find(|r| r["id"] == *id)
                    .ok_or_else(|| format!("unknown predicate basis {id}"))?;
                if bank_plan.is_none() {
                    bank_plan = Some(self.load_hold()?);
                }
                let ex = self
                    .project_expression(
                        &e["expression"],
                        Some(id),
                        &bank_plan.as_ref().unwrap()["banks"],
                        python_types,
                    )?
                    .ok_or_else(|| {
                        format!("cannot physically project guarded event predicate {id} for {reg}")
                    })?;
                let n = format!("basis_{}", sname(id));
                vars.push(n.clone());
                if python_types {
                    expression_inputs(&ex, &mut ins);
                } else {
                    input_names(&ex, &mut ins);
                }
                if ex.get(0).is_some_and(|op| op == "VAR") && items(&ex).len() == 2 {
                    aliases.insert(n, ex);
                } else {
                    comb.insert(n, ex);
                }
            }
            let (columns, count) = cube.columns(reg, &rules, &ids)?;
            let reset = items(&phase["architectural_registers"])
                .iter()
                .rev()
                .find(|r| r["id"] == reg)
                .and_then(|r| r.get("reset"))
                .cloned()
                .unwrap_or_else(|| json!(["CONST", 0]));
            if items(&reset).len() != 2 || reset[0] != "CONST" {
                return Err(format!(
                    "non-constant architectural reset unsupported for natural event state {reg}: {}",
                    repr(&reset)
                ));
            }
            let rv = int(&reset[1])?;
            for ((&bit, q), column) in bits.iter().zip(q).zip(columns) {
                let qb = format!("{q}_n");
                let expr = predicates::minimize(vars.clone(), column, Vec::new())?;
                let expr = substitute(&expr, &aliases, &mut Set::new(), python_types)?;
                let level = rv
                    .checked_shr(bit as u32)
                    .unwrap_or(if rv < 0 { -1 } else { 0 })
                    & 1;
                dffs.push(json!({"q":if level!=0{&qb}else{&q},"qb":if level!=0{&q}else{&qb},"d_expr":if level!=0{json!(["NOT",expr])}else{expr},
                    "clock":clock,"reset":"reset","cell":"DFFR","semantic_source":reg,"semantic_bit":bit,"logical_state_net":q,"reset_logical_level":level}));
                outs.extend([q, qb]);
            }
            proofs.push(json!({"semantic_source":reg,"semantic_bits":bits,"event":ev,"clock_net":clock,"basis":ids,"abstract_truth_rows":count,"reset_value":rv}));
        }
        for n in &outs {
            ins.remove(n);
        }
        Ok(
            json!({"version":"bio2rtl-neutral-natural-event-state-v1","component_class":"natural_event_state","selector_sha256":self.key("natural_event_state")?,
            "neutral_interface_binding":{"event_nets":iface["event_nets"],"reset":"reset"},"interface_inputs":ins,"interface_outputs":unique(outs),"combinational_outputs":comb,
            "dffs":dffs,"latches":[],"primitives":[],"derivation":{"kind":"phase40-natural-event-recurrence","states":proofs,
            "no_free_running_clock":true,"no_synthetic_polling_phase":true,"phase40_sha256":self.hash_file("semantic/phase40.ir.json")?}}),
        )
    }
}
pub(super) fn substituted(
    e: &Value,
    aliases: &Map<String, Value>,
    seen: &mut Set<String>,
) -> Result<Value> {
    substitute(e, aliases, seen, false)
}

// A synthesized tuple can contain an inlined variable read from a JSON list.
fn substitute(
    e: &Value,
    aliases: &Map<String, Value>,
    seen: &mut Set<String>,
    python_types: bool,
) -> Result<Value> {
    if let Some(id) = e.get(1).and_then(Value::as_str)
        && e.get(0) == Some(&Value::from("VAR"))
        && let Some(next) = aliases.get(id)
    {
        if !seen.insert(id.into()) {
            return Err(format!("cyclic physical predicate alias {id}"));
        }
        let v = substitute(next, aliases, seen, false)?;
        seen.remove(id);
        return Ok(if python_types { json!({"$list": v}) } else { v });
    }
    if let Some(a) = e.as_array() {
        return a
            .iter()
            .map(|x| substitute(x, aliases, seen, python_types))
            .collect::<Result<Vec<_>>>()
            .map(Value::Array);
    }
    Ok(e.clone())
}

fn expression_inputs(e: &Value, inputs: &mut Set<String>) {
    if let Some(term) = e.get("$tuple") {
        input_names(term, inputs);
    } else if e.get(0).is_some_and(|v| v == "VAR") {
        input_names(e, inputs);
    } else {
        for term in items(e) {
            expression_inputs(term, inputs);
        }
    }
}
