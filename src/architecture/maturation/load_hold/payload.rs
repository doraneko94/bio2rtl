//! Replay each payload capture over all admissible history, shift, and sampled GPIO values.
use super::{Domain, Map, Mirror, Result, Set, Value, int, ints, items, name, names};
use crate::architecture::storage::{Guard, Rule, enabled, extract, insert, next_value, position};
use crate::event_expr::{Derived, Expression, Registers, product};
use serde_json::json;
#[derive(Default)]
struct Count {
    hold: usize,
    capture: usize,
    other: usize,
}
struct CaptureModel<'a> {
    reset: Registers,
    derived: Derived,
    rules: Map<(String, String), Vec<Rule>>,
    rows: Map<i64, Vec<(&'a str, Vec<Guard>)>>,
    bits: Vec<u32>,
    shift: &'a str,
    width: u32,
    term: &'a str,
    terminal: i64,
    environments: [(i64, Registers); 2],
}
impl<'a> CaptureModel<'a> {
    fn read(
        phase: &'a Value,
        table: &'a Value,
        info: &'a Value,
        mirrors: &[Mirror],
    ) -> Result<Self> {
        let event = name(&info["commit_event"])?;
        let shift = name(&info["shift_source"])?;
        let mut reset = Registers::new();
        let mut width = None;
        for a in items(&phase["architectural_registers"]) {
            let r = name(&a["id"])?;
            if a["reset"][0] != "CONST" {
                return Err(format!("nonconstant reset {r}"));
            }
            reset.insert(r.into(), int(&a["reset"][1])?);
            if r == shift {
                width = Some(u32::try_from(int(&a["width"])?).map_err(|_| "invalid shift width")?);
            }
        }
        let width = width.ok_or("missing shift register width")?;
        let bits = ints(&info["payload_bits"])?
            .into_iter()
            .map(position)
            .collect::<Result<_>>()?;
        let payloads = mirrors.iter().map(|m| m.source).collect::<Set<_>>();
        let basis = items(&phase["predicate_basis"])
            .iter()
            .map(|b| Ok((name(&b["id"])?, &b["expression"])))
            .collect::<Result<Map<_, _>>>()?;
        let mut rules = Map::<_, Vec<_>>::new();
        let mut tids = Set::new();
        for r in items(&phase["update_rules"]) {
            let target = name(&r["target"])?;
            if !payloads.contains(target) {
                continue;
            }
            for tid in names(&r["source_transition_ids"])? {
                tids.insert(tid.clone());
                if r["event_class"] != event {
                    continue;
                }
                let mut guards = Vec::new();
                for l in items(&r["enable"]) {
                    let expr = basis
                        .get(name(&l["basis"])?)
                        .ok_or("unknown predicate basis")?;
                    guards.push(Guard::new(expr, &l["polarity"])?);
                }
                rules.entry((tid, target.into())).or_default().push(Rule {
                    guards,
                    expr: Expression::parse(&r["outcome"]),
                });
            }
        }
        let mut rows = Map::new();
        for class in ints(&info["commit_classes"])? {
            let mut direct = Vec::new();
            for e in items(&table["rows"][class.to_string()][event]) {
                let tid = name(&e["transition_id"])?;
                if !tids.contains(tid) {
                    continue;
                }
                let gs = items(&e["guard"])
                    .iter()
                    .map(|g| Guard::new(&g["expression"], &g["polarity"]))
                    .collect::<Result<_>>()?;
                direct.push((tid, gs));
            }
            rows.insert(class, direct);
        }
        let det = items(&phase["scheduler_detectors"])
            .iter()
            .find(|d| d["event_id"] == event)
            .ok_or("missing commit event detector")?;
        if det["kind"] != "POLLING_PHASE_COMPLETION" {
            return Err(format!(
                "commit event must be phase completion, got {}",
                crate::semantic_literal::repr(det)
            ));
        }
        let phase_bit = position(int(&det["input_bit"])?)?;
        let before = int(&det["phase_before"])?;
        let after = int(&det["phase_after"])?;
        let sampled_bit = position(int(&info["sampled_input_bit"])?)?;
        let env = |sampled: i64| -> Result<_> {
            let mut gpio = (after & 1) << phase_bit;
            let mut sched = Registers::from([(name(&det["phase_state"])?.into(), before)]);
            for s in items(&phase["scheduler_owned_sources"]) {
                let id = name(&s["id"])?;
                let init = || s.get("initial_value").map_or(Ok(0), |e| int(&e[1]));
                match s["maintenance"].as_str() {
                    Some("CAPTURE_GPIO_INPUT") => {
                        let b = position(int(&s["input_bit"])?)?;
                        let value = if b == sampled_bit { sampled } else { init()? };
                        sched.insert(id.into(), value);
                        gpio |= value << b;
                    }
                    Some("EVENT_PHASE_AUTOMATON") => {
                        sched.entry(id.into()).or_insert(
                            if s["input_bit"].as_u64() == Some(phase_bit.into()) {
                                before
                            } else {
                                init()?
                            },
                        );
                    }
                    _ => (),
                }
            }
            Ok((gpio, sched))
        };
        Ok(Self {
            reset,
            derived: Derived::read(phase)?,
            rules,
            rows,
            bits,
            shift,
            width,
            term: name(&info["terminal_count_source"])?,
            terminal: int(&info["terminal_value"])?,
            environments: [env(0)?, env(1)?],
        })
    }
    fn class(&self, c: i64, rep: &Registers, selector: &str, mirrors: &[Mirror]) -> Result<Value> {
        let mask = 1i64
            .checked_shl(self.bits.len() as u32)
            .ok_or("invalid payload width")?
            - 1;
        let histories = (0..=mask).collect::<Vec<_>>();
        let dims = vec![histories.as_slice(); mirrors.len()];
        let mut counts: Map<_, Count> = mirrors
            .iter()
            .map(|m| (m.source, Count::default()))
            .collect();
        let mut hitcount = 0usize;
        for shift in 0..1i64.checked_shl(self.width).ok_or("invalid shift width")? {
            product(&dims, |hv| {
                let mut base = self.reset.clone();
                base.extend(rep.clone());
                base.insert(self.term.into(), self.terminal);
                base.insert(self.shift.into(), shift);
                for (m, &v) in mirrors.iter().zip(hv) {
                    base.insert(m.history.into(), v);
                }
                for (m, &v) in mirrors.iter().zip(hv) {
                    let old = *self.reset.get(m.source).ok_or("missing payload reset")?;
                    base.insert(
                        m.source.into(),
                        insert(old, &self.bits, v ^ if m.invert { mask } else { 0 }),
                    );
                }
                for (sd, (gpio, sched)) in self.environments.iter().enumerate() {
                    let mut regs = base.clone();
                    self.derived.augment(&mut regs, sched, *gpio)?;
                    let mut hits = Vec::new();
                    for (tid, guards) in &self.rows[&c] {
                        if enabled(guards, &regs, sched, *gpio, true)? {
                            hits.push(*tid);
                        }
                    }
                    let [tid] = hits.as_slice() else {
                        return Err(format!(
                            "payload commit row cardinality class={c} hits={}",
                            crate::semantic_literal::repr(&json!(hits))
                        ));
                    };
                    hitcount += 1;
                    let capture = sd as i64 | ((shift & 1) << 1);
                    for m in mirrors {
                        let old = extract(regs[m.source], &self.bits);
                        let actual = extract(
                            next_value(&self.rules, tid, m.source, &regs, sched, *gpio)?,
                            &self.bits,
                        );
                        let count = counts.get_mut(m.source).unwrap();
                        if actual == old {
                            count.hold += 1;
                        } else if actual == capture ^ (if m.invert { mask } else { 0 }) {
                            count.capture += 1;
                        } else {
                            count.other += 1;
                        }
                    }
                }
                Ok(())
            })?;
        }
        let active = counts
            .iter()
            .filter(|(_, x)| x.capture > 0 && x.other == 0)
            .map(|(k, _)| *k)
            .collect::<Vec<_>>();
        let inactive = counts
            .values()
            .filter(|x| x.capture == 0 && x.other == 0)
            .count();
        if active.len() != 1 || inactive + 1 != mirrors.len() {
            let mut entries = Vec::new();
            let mut seen = Set::new();
            for m in mirrors {
                if seen.insert(m.source) {
                    let count = &counts[m.source];
                    entries.push(format!(
                        "{}: {{'hold': {}, 'capture': {}, 'other': {}}}",
                        crate::semantic_literal::repr(&json!(m.source)),
                        count.hold,
                        count.capture,
                        count.other
                    ));
                }
            }
            let sel = rep
                .get(selector)
                .ok_or("missing selector in representative")?;
            return Err(format!(
                "payload selector action ambiguous selector={sel} counts={{{}}}",
                entries.join(", ")
            ));
        }
        let counts: Map<_, _> = counts
            .into_iter()
            .map(|(k, c)| {
                (
                    k,
                    json!({"hold":c.hold,"capture":c.capture,"other":c.other}),
                )
            })
            .collect();
        Ok(
            json!({"class":c,"selector_value":rep.get(selector).ok_or("missing selector in representative")?,"active_payload":active[0],"context_checks":hitcount,"counts":counts}),
        )
    }
}
pub(super) fn actions(
    phase: &Value,
    table: &Value,
    info: &Value,
    domain: &Domain,
    mirrors: &[Mirror],
) -> Result<Vec<Value>> {
    let model = CaptureModel::read(phase, table, info, mirrors)?;
    let mut rows = Vec::new();
    for c in ints(&info["commit_classes"])? {
        let Some([rep]) = domain.members.get(&c).map(Vec::as_slice) else {
            return Err(format!("commit class {c} must be singleton"));
        };
        rows.push(model.class(c, rep, name(&info["selector_context_candidate"])?, mirrors)?);
    }
    rows.sort_by_key(|r| r["selector_value"].as_i64());
    Ok(rows)
}
