//! Independently enumerate scheduler inputs compatible with each feasible transition.
use super::{Layout, Map, Result, Value, items, name, source, truthy};
use crate::event_expr::{Expression, Registers, product};
use crate::semantic_json::int;
use serde_json::json;
use std::collections::BTreeSet;
fn bit(v: &Value) -> Result<u32> {
    let i = u32::try_from(int(v)?).map_err(|_| "invalid GPIO bit")?;
    1u32.checked_shl(i)
        .ok_or_else(|| format!("GPIO bit {i} outside RV32 input"))
}
struct Detector<'a> {
    source: &'a str,
    input: u32,
    before: i64,
    after: i64,
    id: &'a str,
    phase: Option<&'a str>,
    qualifiers: Vec<(u32, i64)>,
}
pub(crate) struct Scheduler<'a> {
    rows: &'a [Value],
    detectors: Vec<Detector<'a>>,
    classes: Vec<(&'a str, Vec<(usize, bool)>)>,
    bits: u32,
}
impl<'a> Scheduler<'a> {
    pub fn read(ir: &'a Value) -> Result<Self> {
        let rows = items(&ir["scheduler_owned_sources"]);
        let mut detectors = Vec::new();
        let mut bits = 0;
        for d in items(&ir["scheduler_detectors"]) {
            let input = bit(&d["input_bit"])?;
            bits |= input;
            let (source, before, after, phase) = match name(&d["kind"])? {
                "QUALIFIED_INPUT_EDGE" => {
                    let mut histories = rows.iter().filter(|r| {
                        r["role"] == "EDGE_HISTORY_AUX" && r["input_bit"] == d["input_bit"]
                    });
                    let history = histories
                        .next()
                        .filter(|_| histories.next().is_none())
                        .ok_or("no unique edge history register")?;
                    let (before, after) = match name(&d["edge"])? {
                        "RISE" => (0, 1),
                        "FALL" => (1, 0),
                        e => return Err(format!("unsupported edge {e}")),
                    };
                    (name(&history["id"])?, before, after, None)
                }
                "POLLING_PHASE_COMPLETION" => {
                    let phase = name(&d["phase_state"])?;
                    (
                        phase,
                        int(&d["phase_before"])?,
                        int(&d["phase_after"])?,
                        Some(phase),
                    )
                }
                s => return Err(format!("unsupported scheduler detector kind {s}")),
            };
            let mut qualifiers = Vec::new();
            for q in items(&d["qualifiers"]) {
                if q["source"] != "GPIO_INPUT" {
                    return Err(format!("unsupported scheduler qualifier {q}"));
                }
                let b = bit(&q["bit"])?;
                bits |= b;
                qualifiers.push((b, int(&q["level"])?));
            }
            detectors.push(Detector {
                id: name(&d["event_id"])?,
                source,
                input,
                before,
                after,
                phase,
                qualifiers,
            });
        }
        let idx: Map<_, _> = detectors
            .iter()
            .enumerate()
            .map(|(i, d)| (d.id, i))
            .collect();
        let mut classes = Vec::new();
        for e in items(&ir["event_classes"]) {
            let mut requirements = Vec::new();
            for (k, p) in [("required_detectors", true), ("forbidden_detectors", false)] {
                for id in items(&e[k]) {
                    let i = *idx
                        .get(name(id)?)
                        .ok_or_else(|| format!("unknown event detector {id}"))?;
                    requirements.push((i, p));
                }
            }
            classes.push((name(&e["event_class"])?, requirements));
        }
        Ok(Self {
            rows,
            detectors,
            classes,
            bits,
        })
    }
    pub(crate) fn detector_names(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.detectors.iter().map(|d| d.id)
    }
    /// Port connections taken from the same detector definitions as the event simulator.
    pub(crate) fn circuit(&self) -> Value {
        let detect: Map<_,_> = self.detectors.iter().map(|d|(d.id,json!({
            "history":d.source,"before":d.before,"input_bit":d.input.trailing_zeros(),"after":d.after,
            "qualify":d.qualifiers.iter().map(|(mask,level)|[i64::from(mask.trailing_zeros()),*level]).collect::<Vec<_>>()
        }))).collect();
        let bank: Map<_,_> = self.rows.iter().map(|r|{
            let id = r["id"].as_str().expect("validated scheduler id");
            let update = if r["maintenance"]=="CAPTURE_GPIO_INPUT" {
                json!({"capture_bit":r["input_bit"]})
            } else {
                json!({"hold_unless":self.detectors.iter().filter(|d|d.phase==Some(id)).map(|d|(d.id,d.after)).collect::<Map<_,_>>()})
            };
            (id,json!({"reset":r["initial_value"],"update":update}))
        }).collect();
        json!({"detect":detect,"bank":bank})
    }

    pub(crate) fn values(&self, sched: &Registers, gpio: u32) -> Result<Vec<bool>> {
        self.detectors
            .iter()
            .map(|d| {
                Ok(i64::from(gpio & d.input != 0) == d.after
                    && *sched.get(d.source).ok_or("unknown scheduler register")? == d.before
                    && d.qualifiers
                        .iter()
                        .all(|(mask, v)| i64::from(gpio & mask != 0) == *v))
            })
            .collect()
    }
    pub(crate) fn event(&self, values: &[bool]) -> Option<&'a str> {
        let mut matches = self
            .classes
            .iter()
            .filter(|(_, requirements)| requirements.iter().all(|(i, pol)| values[*i] == *pol));
        let (event, _) = matches.next()?;
        matches.next().is_none().then_some(*event)
    }
    pub(crate) fn next(
        &self,
        row: &Value,
        current: i64,
        gpio: u32,
        values: &[bool],
    ) -> Result<i64> {
        match name(&row["maintenance"])? {
            "CAPTURE_GPIO_INPUT" => Ok(i64::from(gpio & bit(&row["input_bit"])? != 0)),
            "EVENT_PHASE_AUTOMATON" => {
                let id = name(&row["id"])?;
                let mut fired = self
                    .detectors
                    .iter()
                    .zip(values)
                    .filter(|(d, f)| d.phase == Some(id) && **f);
                let value = fired.next().map_or(current, |(d, _)| d.after);
                if fired.next().is_some() {
                    return Err(format!("multiple phase transitions fired for {id}"));
                }
                Ok(value)
            }
            k => Err(format!("unsupported scheduler maintenance {k}")),
        }
    }
    pub(super) fn check(
        &self,
        layout: &Layout,
        tr: &Value,
        srow: &Value,
        constraints: &[(Value, bool)],
    ) -> Result<Option<(Value, bool)>> {
        if truthy(&tr["terminal_completion"]) {
            return Ok(None);
        }
        let event = source::event(tr)?;
        let id = name(&srow["id"])?;
        let raw = items(&tr["physical_outcome"])
            .iter()
            .chain(items(&tr["semantic_outcome"]))
            .find(|x| x["state"] == srow["source"])
            .ok_or("missing scheduler outcome")?;
        let src = layout.convert(&raw["expr"])?;
        let evaluator = Expression::parse(&src)?;
        let mut bits = self.bits | crate::event_dependencies::gpio(&src, u32::MAX)?;
        let mut guards = Vec::new();
        for (e, p) in constraints {
            let mut registers = BTreeSet::new();
            crate::semantic_json::refs(e, &mut registers);
            if registers.is_empty() {
                bits |= crate::event_dependencies::gpio(e, u32::MAX)?;
                guards.push((Expression::parse(e)?, *p));
            }
        }
        let indices: Vec<_> = (0..32).filter(|i| bits & (1 << i) != 0).collect();
        if indices.len() > 12 {
            return Err(format!(
                "scheduler verification GPIO dependency too large: {indices:?}"
            ));
        }
        let gpios: Vec<_> = (0usize..1 << indices.len())
            .map(|pattern| {
                indices
                    .iter()
                    .enumerate()
                    .fold(0u32, |v, (i, b)| v | (((pattern >> i) & 1) as u32) << b)
            })
            .collect();
        let ids = self
            .rows
            .iter()
            .map(|r| name(&r["id"]))
            .collect::<Result<Vec<_>>>()?;
        let one = srow
            .get("source_one_value")
            .map(int)
            .transpose()?
            .unwrap_or(1);
        let dims = vec![&[0, 1][..]; ids.len()];
        let empty = Registers::new();
        let mut matched = false;
        let mut counterexample = None;
        product(&dims, |tuple| {
            if counterexample.is_some() {
                return Ok(());
            }
            let sched = ids
                .iter()
                .zip(tuple)
                .map(|(k, v)| (k.to_string(), *v))
                .collect();
            for &gpio in &gpios {
                let values = self.values(&sched, gpio)?;
                if self.event(&values) != Some(event.as_str()) {
                    continue;
                }
                let mut accept = true;
                for (g, pol) in &guards {
                    if (g.eval(&empty, &sched, i64::from(gpio))? != 0) != *pol {
                        accept = false;
                        break;
                    }
                }
                if !accept {
                    continue;
                }
                matched = true;
                let raw = evaluator.eval(&empty, &sched, i64::from(gpio))?;
                let actual = if src[0] == "SCHED_REG" {
                    raw & 1
                } else {
                    i64::from(raw == one)
                };
                let expected = self.next(srow, sched[id], gpio, &values)? & 1;
                if actual != expected {
                    counterexample = Some(
                        json!({"transition_id":tr["transition_id"],"scheduler":id,"event":event,"sched":sched,"gpio":gpio,"source_outcome":src,"actual":actual,"expected":expected}),
                    );
                    break;
                }
            }
            Ok(())
        })?;
        if let Some(e) = counterexample {
            Ok(Some((e, false)))
        } else if matched {
            Ok(None)
        } else {
            Ok(Some((
                json!({"transition_id":tr["transition_id"],"scheduler":id,"event":event,"reason":"no hardware-only valuation satisfies event and scheduler/GPIO guards"}),
                true,
            )))
        }
    }
}
