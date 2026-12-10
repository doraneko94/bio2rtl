//! Event detectors, start predicates, and scheduler storage.
use super::expr::{ONE, Renderer, ZERO, detector, event, id};
use super::{Result, Set, Value, int, items, name, truthy};
use std::fmt::Write;
fn detection(d: &Value, sched: &[Value]) -> Result<String> {
    let bit = int(&d["input_bit"])?;
    let mut terms = vec![match name(&d["kind"])? {
        "QUALIFIED_INPUT_EDGE" => {
            let mut candidates = sched.iter().filter(|s| {
                s["role"] == "EDGE_HISTORY_AUX" && int(&s["input_bit"]).ok() == Some(bit)
            });
            let s = candidates
                .next()
                .filter(|_| candidates.next().is_none())
                .ok_or_else(|| format!("cannot resolve history scheduler for GPIO[{bit}]"))?;
            let hist = format!("sched_{}", id(name(&s["id"])?));
            match name(&d["edge"])? {
                "RISE" => format!("(~{hist} & gpio_in[{bit}])"),
                "FALL" => format!("({hist} & ~gpio_in[{bit}])"),
                e => return Err(format!("unsupported edge {e}")),
            }
        }
        "POLLING_PHASE_COMPLETION" => {
            let phase = id(name(&d["phase_state"])?);
            let p = if int(&d["phase_before"])? != 0 {
                ""
            } else {
                "~"
            };
            let g = if int(&d["phase_after"])? != 0 {
                ""
            } else {
                "~"
            };
            format!("({p}sched_{phase} & {g}gpio_in[{bit}])")
        }
        k => return Err(format!("unsupported detector kind {k}")),
    }];
    for q in items(&d["qualifiers"]) {
        if q["source"] != "GPIO_INPUT" {
            return Err(format!("unsupported qualifier {q}"));
        }
        let inv = if int(&q["level"])? != 0 { "" } else { "~" };
        terms.push(format!("{inv}gpio_in[{}]", int(&q["bit"])?));
    }
    let body = if terms.len() == 1 {
        terms.pop().unwrap()
    } else {
        format!("({})", terms.join(" & "))
    };
    Ok(format!("active_run & {body}"))
}
pub fn declarations(ir: &Value, cross_event: bool, sv: &mut String) -> Result<()> {
    let sched = items(&ir["scheduler_owned_sources"]);
    for s in sched {
        writeln!(sv, "logic [0:0] sched_{};", id(name(&s["id"])?)).unwrap();
    }
    sv.push('\n');
    for d in items(&ir["scheduler_detectors"]) {
        let n = detector(name(&d["event_id"])?);
        writeln!(sv, "logic {n};\nassign {n} = {};", detection(d, sched)?).unwrap();
    }
    sv.push('\n');
    if !cross_event {
        for e in items(&ir["event_classes"]) {
            let n = event(name(&e["event_class"])?);
            let mut terms = Vec::new();
            for (field, invert) in [("required_detectors", ""), ("forbidden_detectors", "~")] {
                for raw in items(&e[field]) {
                    terms.push(format!("{invert}{}", detector(name(raw)?)));
                }
            }
            let body = if terms.is_empty() {
                ONE.into()
            } else {
                terms.join(" & ")
            };
            writeln!(sv, "logic {n};\nassign {n} = active_run & ({body});").unwrap();
        }
        sv.push('\n');
    }
    Ok(())
}
pub fn maintenance(ir: &Value, render: &Renderer, sv: &mut String) -> Result<()> {
    for s in items(&ir["scheduler_owned_sources"]) {
        let n = format!("sched_{}", id(name(&s["id"])?));
        match name(&s["maintenance"])? {
            "CAPTURE_GPIO_INPUT" => {
                writeln!(sv, "        {n} <= gpio_in[{}];", int(&s["input_bit"])?).unwrap()
            }
            "EVENT_PHASE_AUTOMATON" => {
                for (i, d) in items(&ir["scheduler_detectors"])
                    .iter()
                    .filter(|d| d["phase_state"] == s["id"])
                    .enumerate()
                {
                    let kw = if i == 0 { "if" } else { "else if" };
                    writeln!(
                        sv,
                        "        {kw} ({}) {n} <= 1'b{};",
                        detector(name(&d["event_id"])?),
                        int(&d["phase_after"])?
                    )
                    .unwrap();
                }
            }
            k => return Err(format!("unsupported scheduler maintenance {k}")),
        }
    }
    let mut clauses = Vec::new();
    for g in items(&ir["startup"]["startup_run_predicates"]) {
        let mut terms = Vec::new();
        for p in items(g) {
            let e = render.render(&p["expression"])?;
            terms.push(if truthy(&p["polarity"]) {
                e
            } else {
                format!("~({e})")
            });
        }
        let body = if terms.is_empty() {
            ONE.into()
        } else {
            terms.join(" & ")
        };
        clauses.push(format!("({body})"));
    }
    let start = if clauses.is_empty() {
        ZERO.into()
    } else {
        clauses.join(" | ")
    };
    writeln!(sv,"        if (!active_run) begin\n            if ({start}) active_run <= 1'b1;\n        end else begin").unwrap();
    Ok(())
}

pub fn predicates(
    ir: &Value,
    rules: &[&Value],
    regs: &[super::storage::Register],
    render: &Renderer,
    sv: &mut String,
) -> Result<()> {
    use super::Map;
    let mut replace = Map::new();
    for r in regs.iter().filter(|r| r.elided()) {
        if let Some(replacements) = r.plan["phase_local_elision"].as_object() {
            for (k, v) in replacements {
                if replace.insert(k.as_str(), v).is_some_and(|old| old != v) {
                    return Err(format!(
                        "conflicting phase-local predicate replacement for {k}"
                    ));
                }
            }
        }
    }
    let predicates: Map<_, _> = items(&ir["predicate_basis"])
        .iter()
        .map(|p| Ok((name(&p["id"])?, p)))
        .collect::<Result<_>>()?;
    let mut used = Set::new();
    let mut pending = Vec::new();
    for r in rules {
        for x in items(&r["enable"]) {
            pending.push(name(&x["basis"])?);
        }
    }
    while let Some(b) = pending.pop() {
        if used.insert(b)
            && let Some(p) = replace.get(b)
            && p["kind"] == "PRED"
        {
            pending.push(name(&p["predicate"])?);
        }
    }
    for b in used {
        let p = predicates
            .get(b)
            .ok_or_else(|| format!("unknown predicate basis {b}"))?;
        let rhs = if let Some(r) = replace.get(b) {
            match name(&r["kind"])? {
                "CONST" => {
                    super::expr::boolean(r.get("constant").map(int).transpose()?.unwrap_or(0) != 0)
                        .into()
                }
                "PRED" => {
                    let raw = format!("pred_{}", name(&r["predicate"])?);
                    if truthy(&r["invert"]) {
                        format!("~({raw})")
                    } else {
                        raw
                    }
                }
                other => {
                    return Err(format!(
                        "unsupported phase-local predicate replacement {other}"
                    ));
                }
            }
        } else {
            render.render(&p["expression"])?
        };
        writeln!(sv, "logic pred_{b};\nassign pred_{b} = {rhs};").unwrap();
    }
    sv.push('\n');
    Ok(())
}
