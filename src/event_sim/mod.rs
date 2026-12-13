//! Cycle model for the Dedicated Event IR, including the stored-register representation.
pub(crate) mod i2c;
pub(crate) mod random;
pub(crate) mod scenarios;
use crate::{
    event_expr::{Expression, Registers},
    materialization::scheduler::Scheduler,
    semantic_json::{array, int, items, name, truthy},
};
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
type Result<T> = std::result::Result<T, String>;

fn mask(width: i64) -> Result<i64> {
    if width < 0 {
        return Err("negative register width".into());
    }
    Ok(if width >= 64 {
        -1
    } else {
        ((1u64 << width) - 1) as i64
    })
}
struct Register<'a> {
    name: &'a str,
    keep: i64,
    ones: i64,
    initial: i64,
}
impl Register<'_> {
    fn canonical(&self, n: i64) -> i64 {
        (n & self.keep) | self.ones
    }
}
struct Rule<'a> {
    id: &'a str,
    guard: Vec<(usize, bool)>,
    outcome: Expression,
}
pub(crate) struct Program<'a> {
    regs: Vec<Register<'a>>,
    derived: Vec<(usize, Expression, i64)>,
    sched: Scheduler<'a>,
    rows: &'a [Value],
    initial_sched: Registers,
    predicates: Vec<Expression>,
    startup: Vec<Vec<(Expression, bool)>>,
    rules: Map<&'a str, Map<usize, Vec<Rule<'a>>>>,
}
impl<'a> Program<'a> {
    pub(crate) fn read(ir: &'a Value, apply_storage: bool) -> Result<Self> {
        let start = &ir["startup"];
        let gpio_mask = int(&start["gpio_mask_constant"])?;
        let initial = items(&start["register_values"])
            .iter()
            .map(|r| Ok((name(&r["register"])?, int(&r["value"][1])?)))
            .collect::<Result<Map<_, _>>>()?;
        let plans = items(&ir["storage_optimization"]["register_storage"])
            .iter()
            .filter(|_| apply_storage)
            .map(|r| Ok((name(&r["register"])?, r)))
            .collect::<Result<Map<_, _>>>()?;
        let mut regs = Vec::new();
        let mut pending = Map::new();
        let mut by_name = Map::new();
        for a in array(&ir["architectural_registers"])? {
            let n = name(&a["id"])?;
            let semantic = mask(int(&a["width"])?)?;
            let mut keep = if a["kind"] == "GPIO" {
                gpio_mask
            } else {
                semantic
            };
            let mut ones = 0;
            if let Some(row) = plans.get(n) {
                match name(&row["storage_kind"])? {
                    "DIRECT" => (),
                    "DERIVED_EXPR" => {
                        pending.insert(
                            n,
                            (
                                regs.len(),
                                Expression::parse(&row["derived_expression"])?,
                                semantic,
                                items(&row["derived_from"])
                                    .iter()
                                    .map(name)
                                    .collect::<Result<Set<_>>>()?,
                            ),
                        );
                    }
                    "CONST" => {
                        keep = 0;
                        ones = int(&row["constant_value"])? & semantic
                    }
                    "NARROW_ZERO_EXTEND" => keep &= mask(int(&row["storage_bits"])?)?,
                    "PACKED_MASK_BITS" => {
                        let bits = |row: &Value| -> Result<i64> {
                            let mut m = 0;
                            for v in items(row) {
                                let bit = int(v)?;
                                if bit < 0 {
                                    return Err("negative packed bit".into());
                                }
                                if bit < 64 {
                                    m |= 1 << bit
                                }
                            }
                            Ok(m)
                        };
                        keep &= bits(&row["stored_bits"])? & semantic;
                        ones = bits(&row["constant_one_bits"])? & semantic;
                    }
                    k => return Err(format!("unsupported storage kind {k} for {n}")),
                }
            }
            let raw = *initial
                .get(n)
                .ok_or_else(|| format!("missing initial value of {n}"))?;
            by_name.insert(n, regs.len());
            regs.push(Register {
                name: n,
                keep,
                ones,
                initial: (raw & keep) | ones,
            });
        }
        let mut derived = Vec::new();
        while !pending.is_empty() {
            let next = pending
                .iter()
                .find(|(_, (_, _, _, deps))| deps.iter().all(|n| !pending.contains_key(n)))
                .map(|(&n, _)| n)
                .ok_or("cyclic derived storage dependency")?;
            let (idx, expr, mask, _) = pending.remove(next).unwrap();
            derived.push((idx, expr, mask));
        }
        let rows = items(&ir["scheduler_owned_sources"]);
        let initial_sched = rows
            .iter()
            .map(|r| {
                let raw = items(&r["initial_value"]);
                if raw.len() != 2 || raw[0] != "CONST" {
                    return Err("non-constant scheduler reset".into());
                }
                Ok((name(&r["id"])?.into(), int(&raw[1])?))
            })
            .collect::<Result<_>>()?;
        let mut pred_ids = Map::new();
        let mut predicates = Vec::new();
        for p in array(&ir["predicate_basis"])? {
            pred_ids.insert(name(&p["id"])?, predicates.len());
            predicates.push(Expression::parse(&p["expression"])?);
        }
        let mut rules: Map<_, Map<_, Vec<_>>> = Map::new();
        for r in array(&ir["update_rules"])?
            .iter()
            .filter(|r| truthy(&r["materialize"]))
        {
            let n = name(&r["target"])?;
            let idx = *by_name
                .get(n)
                .ok_or_else(|| format!("unknown rule target {n}"))?;
            if derived.iter().any(|(i, _, _)| *i == idx) {
                continue;
            }
            let guard = items(&r["enable"])
                .iter()
                .map(|g| {
                    Ok((
                        *pred_ids
                            .get(name(&g["basis"])?)
                            .ok_or("unknown predicate")?,
                        truthy(&g["polarity"]),
                    ))
                })
                .collect::<Result<_>>()?;
            rules
                .entry(name(&r["event_class"])?)
                .or_default()
                .entry(idx)
                .or_default()
                .push(Rule {
                    id: name(&r["rule_id"])?,
                    guard,
                    outcome: Expression::parse(&r["outcome"])?,
                });
        }
        let startup = items(&start["startup_run_predicates"])
            .iter()
            .map(|group| {
                array(group)?
                    .iter()
                    .map(|p| Ok((Expression::parse(&p["expression"])?, truthy(&p["polarity"]))))
                    .collect()
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            regs,
            derived,
            sched: Scheduler::read(ir)?,
            rows,
            initial_sched,
            predicates,
            rules,
            startup,
        })
    }
}
#[derive(Clone)]
pub(crate) struct Simulator<'a> {
    program: &'a Program<'a>,
    pub regs: Registers,
    pub sched: Registers,
    pub active: bool,
    ticks: usize,
    pair: Option<[&'a str; 2]>,
}
pub(crate) struct Cycle<'a> {
    ticks: usize,
    reset: bool,
    before: bool,
    after: bool,
    external: u32,
    input: u32,
    old_output: u32,
    old_oe: u32,
    output: u32,
    oe: u32,
    event: Option<&'a str>,
    detectors: IndexMap<&'a str, bool>,
    changed: IndexMap<&'a str, (i64, i64)>,
    scheduler: IndexMap<&'a str, (i64, i64)>,
    fired: IndexMap<&'a str, Vec<&'a str>>,
}
impl<'a> Simulator<'a> {
    pub(crate) fn new(program: &'a Program<'a>, pair: Option<[&'a str; 2]>) -> Result<Self> {
        let mut s = Self {
            program,
            regs: Registers::new(),
            sched: Registers::new(),
            active: false,
            ticks: 0,
            pair,
        };
        s.reset()?;
        if let Some([a, b]) = pair
            && (!s.regs.contains_key(a) || s.regs.get(a) != s.regs.get(b))
        {
            return Err("history reset values differ".into());
        }
        Ok(s)
    }
    pub(crate) fn output(&self) -> u32 {
        self.regs.get("G_DATA").copied().unwrap_or(0) as u32
    }
    pub(crate) fn oe(&self) -> u32 {
        self.regs.get("G_DIR").copied().unwrap_or(0) as u32
    }
    pub(crate) fn resolve(&self, ext: u32) -> u32 {
        (self.output() & self.oe()) | (ext & !self.oe())
    }
    fn refresh(&mut self, input: u32) -> Result<()> {
        for (i, e, mask) in &self.program.derived {
            let v = e.eval(&self.regs, &self.sched, i64::from(input))? & mask;
            self.regs.insert(self.program.regs[*i].name.into(), v);
        }
        Ok(())
    }
    fn reset(&mut self) -> Result<()> {
        self.regs = self
            .program
            .regs
            .iter()
            .map(|r| (r.name.into(), r.initial))
            .collect();
        self.sched.clone_from(&self.program.initial_sched);
        self.active = false;
        self.refresh(0)
    }
    pub(crate) fn step(&mut self, external: u32, reset: bool, trace: bool) -> Result<Cycle<'a>> {
        self.ticks += 1;
        let old_oe = self.oe();
        let old_output = self.output();
        let input = self.resolve(external);
        let before = self.active;
        let old = trace.then(|| (self.regs.clone(), self.sched.clone()));
        let mut record = Cycle {
            ticks: self.ticks,
            reset,
            before,
            after: false,
            external,
            input,
            old_output,
            old_oe,
            output: 0,
            oe: 0,
            event: None,
            detectors: IndexMap::new(),
            changed: IndexMap::new(),
            scheduler: IndexMap::new(),
            fired: IndexMap::new(),
        };
        if reset {
            self.reset()?
        } else {
            let program = self.program;
            let values = program.sched.values(&self.sched, input)?;
            let event = program
                .sched
                .event(&values)
                .ok_or("event partition is not one-hot")?;
            record.event = Some(event);
            if trace {
                record
                    .detectors
                    .extend(program.sched.detector_names().zip(values.iter().copied()))
            }
            let mut updates = Vec::new();
            if self.active
                && let Some(groups) = program.rules.get(event)
            {
                let mut tested = vec![None; program.predicates.len()];
                for (&index, rules) in groups {
                    let reg = &program.regs[index];
                    let mut incoming = None;
                    'rule: for r in rules {
                        for &(idx, pol) in &r.guard {
                            let v = match tested[idx] {
                                Some(v) => v,
                                None => {
                                    let v = program.predicates[idx].eval(
                                        &self.regs,
                                        &self.sched,
                                        i64::from(input),
                                    )? != 0;
                                    tested[idx] = Some(v);
                                    v
                                }
                            };
                            if v != pol {
                                continue 'rule;
                            }
                        }
                        let v = reg.canonical(r.outcome.eval(
                            &self.regs,
                            &self.sched,
                            i64::from(input),
                        )?);
                        if incoming.is_some_and(|old| old != v) {
                            return Err(format!(
                                "conflicting Dedicated Event updates at cycle {} for {}",
                                self.ticks, reg.name
                            ));
                        }
                        incoming = Some(v);
                        if trace || self.pair.is_some_and(|p| p.contains(&reg.name)) {
                            record.fired.entry(reg.name).or_default().push(r.id)
                        }
                    }
                    if let Some(v) = incoming {
                        updates.push((reg.name, v));
                    }
                }
            }
            for row in program.rows {
                let n = name(&row["id"])?;
                let next = program.sched.next(row, self.sched[n], input, &values)?;
                self.sched.insert(n.into(), next);
            }
            if self.active {
                for (n, v) in updates {
                    self.regs.insert(n.into(), v);
                }
                self.refresh(input)?;
            } else {
                self.active = program.startup.is_empty();
                'group: for group in &program.startup {
                    for (e, pol) in group {
                        if (e.eval(&self.regs, &self.sched, i64::from(input))? != 0) != *pol {
                            continue 'group;
                        }
                    }
                    self.active = true;
                    break;
                }
            }
        }
        record.oe = self.oe();
        record.output = self.output();
        record.after = self.active;
        if let Some((regs, sched)) = old {
            for r in &self.program.regs {
                let change = (regs[r.name], self.regs[r.name]);
                if change.0 != change.1 {
                    record.changed.insert(r.name, change);
                }
            }
            for r in self.program.rows {
                let n = name(&r["id"])?;
                let change = (sched[n], self.sched[n]);
                if change.0 != change.1 {
                    record.scheduler.insert(n, change);
                }
            }
        }
        if let Some([a, b]) = self.pair {
            let fa = record.fired.contains_key(a);
            let fb = record.fired.contains_key(b);
            if fa && fb && self.regs[a] != self.regs[b] {
                return Err(format!("coalesced write conflict {a}, {b}"));
            }
            let value = if fb && !fa {
                self.regs[b]
            } else {
                self.regs[a]
            };
            self.regs.insert(a.into(), value);
            self.regs.insert(b.into(), value);
        }
        Ok(record)
    }
}
