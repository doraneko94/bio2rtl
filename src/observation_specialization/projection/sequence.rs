//! Prove that every full-word comparison follows a complete sequence of sampled shifts.
use super::*;
use crate::{
    event_expr::{Expression, Registers},
    framed_events::FramedEvents,
    semantic_json::{refs, truthy},
};
use candidate::{Candidate, Update, masked_equality};
use std::collections::VecDeque;

struct Entry<'a> {
    id: &'a Value,
    guards: Vec<(Result<Expression>, bool)>,
    constants: Set<i64>,
    update: Update,
    progress: Option<Result<Expression>>,
    next: Vec<i64>,
}

fn external(expr: &Value) -> bool {
    if let Some(s) = expr.as_str() {
        return s.contains("GPIO_INPUT") || s.contains("SCHED_REG");
    }
    match expr {
        Value::Array(a) => a.iter().any(external),
        Value::Object(d) => d
            .iter()
            .any(|(k, v)| k.contains("GPIO_INPUT") || k.contains("SCHED_REG") || external(v)),
        _ => false,
    }
}
fn local(expr: &Value, progress: &str) -> bool {
    let mut read = Set::new();
    refs(expr, &mut read);
    read.iter().all(|r| r == progress)
}
type Entries<'a> = Map<(i64, &'a str), Vec<Entry<'a>>>;
fn entries<'a>(table: &'a Value, c: &Candidate, p: &str) -> Result<Entries<'a>> {
    let mut out = Map::new();
    let mask = ((1u64 << c.width) - 1) as i64;
    for (code, events) in table["rows"].as_object().ok_or("missing direct rows")? {
        let code = code.parse::<i64>().map_err(|e| e.to_string())?;
        for (event, rows) in events.as_object().ok_or("invalid direct events")? {
            let mut es = Vec::new();
            for e in array(rows)? {
                let mut constants = Set::new();
                let mut guards = Vec::new();
                for gd in items(&e["guard"]) {
                    let expr = &gd["expression"];
                    if let Some((m, k)) = masked_equality(expr, &c.register)
                        && m == mask
                    {
                        constants.insert(k & mask);
                    }
                    if local(expr, p) && !external(expr) {
                        guards.push((Expression::parse(expr), truthy(&gd["polarity"])));
                    }
                }
                let progress = e["preserved_outcomes"].get(p).map(|expr| {
                    if local(expr, p) {
                        Expression::parse(expr)
                    } else {
                        Err("nonlocal progress".into())
                    }
                });
                let mut next: Vec<_> = items(&e["next_map"])
                    .iter()
                    .map(|n| int(&n["code"]))
                    .collect::<Result<_>>()?;
                if next.is_empty() {
                    next.push(code);
                }
                es.push(Entry {
                    id: &e["transition_id"],
                    guards,
                    constants,
                    update: Update::read(&e["preserved_outcomes"][&c.register], &c.register),
                    progress,
                    next,
                });
            }
            out.insert((code, event.as_str()), es);
        }
    }
    Ok(out)
}
pub(super) type State = (i64, i64, i64, bool, i64, i64);
pub(super) fn prove(
    table: &Value,
    c: &Candidate,
    p: &str,
    framing: &FramedEvents,
    open: &str,
    close: &str,
    start: State,
) -> Result<Value> {
    let rows = entries(table, c, p)?;
    let width = i64::from(c.width);
    let mut seen = Set::from([start]);
    let mut queue = VecDeque::from([start]);
    let mut edges = 0u64;
    let mut violations = Vec::new();
    let mut live = Map::<_, usize>::new();
    let mut shifts = Map::<_, usize>::new();
    let mut kinds = Map::<_, usize>::new();
    let sched = Registers::new();
    'states: while let Some(st @ (code, ph, data, busy, progress, stage)) = queue.pop_front() {
        let regs = Registers::from([(p.to_owned(), progress)]);
        for (event, np, nd) in framing.actions(ph, data, busy, open) {
            let nb = event == open || event != close && busy;
            let mut push = |ns| {
                edges += 1;
                if seen.insert(ns) {
                    queue.push_back(ns);
                }
            };
            let Some(group) = rows.get(&(code, event)).filter(|g| !g.is_empty()) else {
                push((code, np, nd, nb, progress, stage));
                continue;
            };
            let mut viable = Vec::new();
            let mut constants = Set::new();
            'rows: for e in group {
                for (expr, polarity) in &e.guards {
                    if (expr
                        .as_ref()
                        .map_err(Clone::clone)?
                        .eval(&regs, &sched, 0)?
                        != 0)
                        != *polarity
                    {
                        continue 'rows;
                    }
                }
                constants.extend(e.constants.iter().copied());
                viable.push(e);
            }
            for k in constants {
                *live.entry((progress, stage, k)).or_default() += 1;
                if progress != width || stage != width {
                    violations.push(json!({"kind":"OBSERVATION_BEFORE_FULL_SEQUENCE","state":st,"event":event,"constant":k}));
                    break 'states;
                }
            }
            for e in viable {
                *kinds.entry(e.update.label()).or_default() += 1;
                let ns = match e.update {
                    Update::Hold => stage,
                    Update::Clear => 0,
                    Update::Shift(_) => {
                        *shifts.entry(progress).or_default() += 1;
                        if progress == 0 {
                            1
                        } else if (1..width).contains(&progress) && stage == progress {
                            progress + 1
                        } else {
                            width + 1
                        }
                    }
                    Update::Other => {
                        violations.push(json!({"kind":"UNSUPPORTED_UPDATE","transition":e.id}));
                        break 'states;
                    }
                };
                let Some(expr) = &e.progress else {
                    violations.push(json!({"kind":"MISSING_PROGRESS_OUTCOME","transition":e.id}));
                    break 'states;
                };
                let Ok(next_p) = expr
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|x| x.eval(&regs, &sched, 0))
                else {
                    violations.push(json!({"kind":"NONLOCAL_PROGRESS_OUTCOME","transition":e.id}));
                    break 'states;
                };
                for next in &e.next {
                    push((*next, np, nd, nb, next_p, ns));
                }
            }
        }
    }
    let signature: Vec<_> = live
        .iter()
        .map(|((p, st, k), n)| json!({"progress":p,"stage":st,"constant":k,"count":n}))
        .collect();
    Ok(
        json!({"states":seen.len(),"edges":edges,"live_observations":live.values().sum::<usize>(),"live_signature":signature,"shift_progress_counts":shifts,"update_kinds":kinds,"violations":violations}),
    )
}
