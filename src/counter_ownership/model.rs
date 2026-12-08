//! Recover the candidate register pairs and evaluate direct-table edges at their read points.
use super::*;
use crate::event_expr::{Derived, Expression, Registers};
use crate::framed_events::{FramedEvents, level};
use crate::semantic_json::{constant, int, items, name, names, refs, truthy};

#[derive(Clone, serde::Serialize)]
pub(super) struct Pair {
    pub inc_register: String,
    pub dec_register: String,
    pub inc_width: i64,
    pub counter_width: i64,
    pub max_value: i64,
    pub terminal_value: i64,
}
pub(super) fn delta(v: &Value, op: &str, reg: &str) -> bool {
    if v[0] != "OP" || v[1] != op {
        return false;
    }
    let [a, b] = items(&v[2]) else { return false };
    let target = |expr: &Value| expr[0] == "REG" && expr[1] == reg && items(expr).len() == 2;
    target(a) && constant(b) == Some(1) || op == "ADD" && target(b) && constant(a) == Some(1)
}
pub(super) fn pairs(ir: &Value) -> Result<Vec<Pair>> {
    let mut startup = Map::new();
    for r in items(&ir["startup"]["register_values"]) {
        if let Some(v) = constant(&r["value"]) {
            startup.insert(name(&r["register"])?, v);
        }
    }
    let mut updates: Map<&str, Vec<&Value>> = Map::new();
    for r in items(&ir["update_rules"]) {
        if truthy(&r["materialize"]) {
            updates
                .entry(name(&r["target"])?)
                .or_default()
                .push(&r["outcome"]);
        }
    }
    let mut inc = Vec::new();
    let mut dec = Vec::new();
    for r in items(&ir["architectural_registers"])
        .iter()
        .filter(|r| r["kind"] == "PHYSICAL")
    {
        let id = name(&r["id"])?;
        let w = int(&r["width"])?;
        let Some(outputs) = updates.get(id) else {
            continue;
        };
        if startup.get(id) != Some(&0) || !outputs.iter().any(|v| constant(v) == Some(0)) {
            continue;
        }
        for (op, list) in [("ADD", &mut inc), ("SUB", &mut dec)] {
            if outputs.iter().any(|v| delta(v, op, id)) {
                list.push((id, w, outputs));
            }
        }
    }
    let mut result = Vec::new();
    for (id, wi, oi) in inc {
        for &(other, wd, od) in &dec {
            if wi != wd + 1 {
                continue;
            }
            let terminal = 1_i64
                .checked_shl(u32::try_from(wd).map_err(|e| e.to_string())?)
                .filter(|v| *v > 0)
                .ok_or("invalid counter width")?;
            if oi.iter().any(|x| constant(x) == Some(terminal))
                && od.iter().any(|x| constant(x) == Some(terminal - 1))
            {
                result.push(Pair {
                    inc_register: id.into(),
                    dec_register: other.into(),
                    inc_width: wi,
                    counter_width: wd,
                    max_value: terminal - 1,
                    terminal_value: terminal,
                });
            }
        }
    }
    Ok(result)
}

#[derive(Clone, Copy)]
pub(super) struct Choice {
    pub code: i64,
    pub inc: i64,
    pub dec: i64,
    pub flags: [bool; 4],
    pub terminal: bool,
}
struct Term {
    expr: Result<Expression>,
    regs: Set<String>,
}
impl Term {
    fn read(expr: &Value) -> Self {
        let mut regs = Set::new();
        refs(expr, &mut regs);
        Self {
            expr: Expression::parse(expr),
            regs,
        }
    }
    fn eval(&self, regs: &Registers, sched: &Registers, gpio: i64) -> Result<i64> {
        self.expr
            .as_ref()
            .map_err(Clone::clone)?
            .eval(regs, sched, gpio)
    }
}
struct Entry {
    guard: Vec<(Term, bool)>,
    inc: Term,
    dec: Term,
    next: Vec<i64>,
    flags: [bool; 4],
    terminal: bool,
}
pub(super) struct Model {
    pub pair: Pair,
    pub reset: State,
    pub framing: FramedEvents,
    phase_source: String,
    data_source: String,
    phase_bit: u32,
    data_bit: u32,
    rows: Map<(i64, String), Vec<Entry>>,
    members: Map<i64, Vec<Registers>>,
    derived: Derived,
    derived_names: Set<String>,
    sampled_bus: bool,
    inc_mask: i64,
}
impl Model {
    pub fn read(pair: Pair, tab: &Value, quo: &Value, ir: &Value, top: &Value) -> Result<Self> {
        Self::from_inputs(pair, tab, quo, ir, top, false)
    }
    pub(super) fn from_inputs(
        pair: Pair,
        tab: &Value,
        quo: &Value,
        ir: &Value,
        top: &Value,
        sampled_bus: bool,
    ) -> Result<Self> {
        let phase_source = name(&top["phase_source"])?;
        let data_source = name(&top["data_history_source"])?;
        let init = |source: &str| {
            let s = items(&ir["scheduler_owned_sources"])
                .iter()
                .find(|s| s["id"] == source)
                .ok_or_else(|| format!("unknown scheduler source {source}"))?;
            int(&s["initial_value"][1])
        };
        let bit = |v: &Value| {
            u32::try_from(int(v)?)
                .ok()
                .filter(|n| *n < 32)
                .ok_or_else(|| "invalid GPIO bit".to_string())
        };
        let tracked = names(&quo["tracked_registers"])?;
        let mut members = Map::new();
        for c in items(&quo["classes"]) {
            let mut group = Vec::new();
            for s in items(&c["states"]) {
                group.push(
                    tracked
                        .iter()
                        .cloned()
                        .zip(crate::semantic_json::ints(s)?)
                        .collect(),
                );
            }
            members.insert(int(&c["code"])?, group);
        }
        let derived = Derived::read(ir)?;
        let mut rows = Map::new();
        for (code, events) in tab["rows"].as_object().ok_or("missing direct rows")? {
            let code = code.parse::<i64>().map_err(|e| e.to_string())?;
            for (event, entries) in events.as_object().ok_or("missing direct event")? {
                let mut result = Vec::new();
                for e in items(entries) {
                    let mut guard = Vec::new();
                    for g in items(&e["guard"]) {
                        guard.push((Term::read(&g["expression"]), truthy(&g["polarity"])));
                    }
                    let outcomes = &e["preserved_outcomes"];
                    let inc = outcomes
                        .get(&pair.inc_register)
                        .ok_or("missing increment register outcome")?;
                    let dec = outcomes
                        .get(&pair.dec_register)
                        .ok_or("missing decrement register outcome")?;
                    let terminal = constant(inc) == Some(pair.terminal_value);
                    let flags = [
                        constant(dec) == Some(pair.max_value),
                        delta(dec, "SUB", &pair.dec_register),
                        delta(inc, "ADD", &pair.inc_register) || (!sampled_bus && terminal),
                        constant(inc) == Some(0) || constant(dec) == Some(0),
                    ];
                    let next = items(&e["next_map"])
                        .iter()
                        .map(|n| int(&n["code"]))
                        .collect::<Result<_>>()?;
                    result.push(Entry {
                        guard,
                        inc: Term::read(inc),
                        dec: Term::read(dec),
                        flags,
                        terminal,
                        next,
                    });
                }
                rows.insert((code, event.clone()), result);
            }
        }
        let inc_mask = 1_u64
            .checked_shl(
                u32::try_from(pair.inc_width).map_err(|_| "invalid increment counter width")?,
            )
            .and_then(|limit| i64::try_from(limit - 1).ok())
            .ok_or("invalid increment counter width")?;
        Ok(Self {
            sampled_bus,
            inc_mask,
            pair,
            reset: State(
                int(&tab["reset_code"])?,
                if sampled_bus {
                    1
                } else {
                    level(init(phase_source)?)?
                },
                if sampled_bus {
                    1
                } else {
                    level(init(data_source)?)?
                },
                false,
                0,
                0,
                0,
            ),
            framing: FramedEvents::read(top)?,
            phase_source: phase_source.into(),
            data_source: data_source.into(),
            phase_bit: bit(&top["phase_input_bit"])?,
            data_bit: bit(&top["data_input_bit"])?,
            rows,
            members,
            derived_names: derived.targets().map(str::to_owned).collect(),
            derived,
        })
    }
    pub fn reads(&self, code: i64, phase: i64, reg: &str) -> bool {
        if self.sampled_bus && phase != i64::from(reg == self.pair.dec_register) {
            return false;
        }
        self.rows
            .get(&(code, self.framing.phase_events[phase as usize].clone()))
            .is_some_and(|es| {
                es.iter()
                    .any(|e| e.guard.iter().any(|(g, _)| g.regs.contains(reg)))
            })
    }
    fn environment(&self, s: State, np: i64, nd: i64) -> (Registers, i64) {
        let sched = Registers::from([
            (self.phase_source.clone(), s.1),
            (
                self.data_source.clone(),
                if s.1 != self.framing.active && np == self.framing.active {
                    nd
                } else {
                    s.2
                },
            ),
        ]);
        let gpio = (np << self.phase_bit) | (nd << self.data_bit);
        (sched, gpio)
    }
    pub fn choices(&self, s: State, event: &str, np: i64, nd: i64) -> Result<Vec<Choice>> {
        let pair = &self.pair;
        let (sched, gpio) = self.environment(s, np, nd);
        let base = Registers::from([
            (pair.inc_register.clone(), s.4),
            (pair.dec_register.clone(), s.5),
        ]);
        let known = |term: &Term| term.regs.iter().all(|r| base.contains_key(r));
        let mut out = Vec::new();
        let Some(entries) = self.rows.get(&(s.0, event.to_owned())) else {
            return Ok(out);
        };
        'entries: for e in entries {
            let mut later = Vec::new();
            for (g, pol) in &e.guard {
                if g.regs.is_empty() {
                    continue;
                }
                if known(g) {
                    if (g.eval(&base, &sched, gpio)? != 0) != *pol {
                        continue 'entries;
                    }
                } else if g
                    .regs
                    .iter()
                    .all(|r| base.contains_key(r) || self.derived_names.contains(r))
                {
                    later.push((g, *pol));
                }
            }
            if !later.is_empty() {
                let mut feasible = false;
                for member in self.members.get(&s.0).into_iter().flatten() {
                    let mut regs = member.clone();
                    regs.extend(base.clone());
                    self.derived.augment(&mut regs, &sched, gpio)?;
                    let mut matches = true;
                    for (g, pol) in &later {
                        if !g.regs.iter().all(|r| regs.contains_key(r))
                            || (g.eval(&regs, &sched, gpio)? != 0) != *pol
                        {
                            matches = false;
                            break;
                        }
                    }
                    if matches {
                        feasible = true;
                        break;
                    }
                }
                if !feasible {
                    continue;
                }
            }
            let range = |term: &Term, mask: i64| -> Result<std::ops::RangeInclusive<i64>> {
                if known(term) {
                    let value = term.eval(&base, &sched, gpio)? & mask;
                    Ok(value..=value)
                } else {
                    Ok(0..=mask)
                }
            };
            let ir = range(&e.inc, self.inc_mask)?;
            let dr = range(&e.dec, pair.max_value)?;
            for &code in &e.next {
                for inc in ir.clone() {
                    for dec in dr.clone() {
                        out.push(Choice {
                            code,
                            inc,
                            dec,
                            flags: e.flags,
                            terminal: e.terminal,
                        });
                    }
                }
            }
        }
        Ok(out)
    }
    pub fn derived_names(&self) -> &Set<String> {
        &self.derived_names
    }
    pub fn signatures(&self, states: &Set<State>, open: &str) -> Result<(usize, usize)> {
        let (mut terminals, mut transfers) = (0, 0);
        for &s in states {
            for (event, np, nd) in self.framing.actions(s.1, s.2, s.3, open) {
                let Some(entries) = self.rows.get(&(s.0, event.into())) else {
                    continue;
                };
                let (sched, gpio) = self.environment(s, np, nd);
                for member in self.members.get(&s.0).into_iter().flatten() {
                    let mut regs = member.clone();
                    regs.insert(self.pair.inc_register.clone(), s.4);
                    regs.insert(self.pair.dec_register.clone(), s.5);
                    self.derived.augment(&mut regs, &sched, gpio)?;
                    let (mut terminal, mut seed, mut clear) = (false, false, false);
                    'entry: for e in entries {
                        for (g, pol) in &e.guard {
                            if g.regs.iter().all(|r| regs.contains_key(r))
                                && (g.eval(&regs, &sched, gpio)? != 0) != *pol
                            {
                                continue 'entry;
                            }
                        }
                        terminal |= e.terminal;
                        seed |= e.flags[0];
                        clear |= e.flags[3];
                    }
                    terminals += usize::from(terminal);
                    transfers += usize::from(seed && clear);
                }
            }
        }
        Ok((terminals, transfers))
    }
}
