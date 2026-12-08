//! Replay every source transition against the candidate architectural and scheduler update rules.
use super::scheduler::Scheduler;
use super::{Layout, Map, Result, Value, items, name, read_json, source, truthy, write_json};
use crate::event_relation::write_text;
use clap::Parser;
use serde_json::json;
use std::{ffi::OsString, fmt::Write, path::PathBuf};
fn replay(fse: &Value, ir: &Value) -> Result<Value> {
    let transitions = items(&fse["transition_rows"]);
    let regs = items(&ir["architectural_registers"]);
    let sched = items(&ir["scheduler_owned_sources"]);
    let layout = Layout::read(ir)?;
    let pred: Map<_, _> = items(&ir["predicate_basis"])
        .iter()
        .map(|p| Ok((name(&p["id"])?, &p["expression"])))
        .collect::<Result<_>>()?;
    let mut indexed = Map::<_, Vec<_>>::new();
    for rule in items(&ir["update_rules"]) {
        let target = name(&rule["target"])?;
        for tid in items(&rule["source_transition_ids"]) {
            indexed.entry((name(tid)?, target)).or_default().push(rule);
        }
    }
    let (mut miss, mut conflict) = (0, 0);
    let mut failures = Vec::new();
    let mut decoded = Vec::new();
    for tr in transitions {
        let tid = name(&tr["transition_id"])?;
        let event = source::event(tr)?;
        let outcomes = layout.outcomes(tr)?;
        let constraints = layout.constraints(tr)?;
        let expected_guard = source::canonical(&constraints);
        decoded.push((tr, constraints));
        for reg in regs {
            let id = name(&reg["id"])?;
            let choices = indexed.get(&(tid, id)).map_or(&[][..], Vec::as_slice);
            let reason = if let [r] = choices {
                let mut guard = Vec::new();
                for l in items(&r["enable"]) {
                    let key = name(&l["basis"])?;
                    guard.push((
                        (*pred
                            .get(key)
                            .ok_or_else(|| format!("unknown predicate {key}"))?)
                        .clone(),
                        truthy(&l["polarity"]),
                    ));
                }
                let outcome = outcomes
                    .get(id)
                    .ok_or_else(|| format!("missing expected outcome for {tid}/{id}"))?;
                if r["event_class"] == event && &r["outcome"] == outcome && guard == expected_guard
                {
                    continue;
                }
                miss += 1;
                "event/enable/outcome mismatch".into()
            } else {
                if choices.is_empty() {
                    miss += 1;
                } else {
                    conflict += 1;
                }
                format!("rule_count={}", choices.len())
            };
            if failures.len() < 20 {
                failures.push(json!({"transition_id":tid,"target":id,"reason":reason}));
            }
        }
    }
    let mut failed = 0;
    let mut unsat = 0;
    if !sched.is_empty() {
        let scheduler = Scheduler::read(ir)?;
        for (tr, constraints) in decoded {
            for row in sched {
                if let Some((ex, unreachable)) = scheduler.check(&layout, tr, row, &constraints)? {
                    failed += 1;
                    unsat += usize::from(unreachable);
                    if failures.len() < 20 {
                        failures.push(ex);
                    }
                }
            }
        }
    }
    let (forbidden, structural) = source::identity_counts(ir);
    Ok(
        json!({"source_transitions":transitions.len(),"architectural_registers":regs.len(),"architectural_relation_checks":transitions.len()*regs.len(),
        "architectural_relation_misses":miss,"architectural_relation_conflicts":conflict,"scheduler_states":sched.len(),"scheduler_relation_checks":transitions.len()*sched.len(),
        "scheduler_relation_failures":failed,"scheduler_unsatisfied_rows":unsat,"forbidden_identity_counts":forbidden,"semantic_pass":miss==0&&conflict==0&&failed==0,
        "structural_pass":structural,"failure_examples":failures}),
    )
}
fn spaced(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(spaced).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", json!(k), spaced(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => v.to_string(),
    }
}
#[derive(Parser)]
struct Args {
    #[arg(long)]
    fse: PathBuf,
    #[arg(long)]
    raw_ir: PathBuf,
    #[arg(long)]
    output_ir: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
pub(crate) fn verify(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let mut ir: Value = read_json(&a.raw_ir)?;
    let r = replay(&read_json(&a.fse)?, &ir)?;
    let mut report = format!(
        "CORRECTED DEDICATED EVENT RELATION VERIFICATION\n{}\n",
        "=".repeat(88)
    );
    for k in [
        "source_transitions",
        "architectural_registers",
        "architectural_relation_checks",
        "architectural_relation_misses",
        "architectural_relation_conflicts",
        "scheduler_states",
        "scheduler_relation_checks",
        "scheduler_relation_failures",
        "scheduler_unsatisfied_rows",
        "structural_pass",
        "semantic_pass",
    ] {
        let s = if let Some(b) = r[k].as_bool() {
            if b { "PASS".into() } else { "FAIL".into() }
        } else {
            r[k].to_string()
        };
        writeln!(report, "{:32}: {s}", k.replace('_', " ")).unwrap();
    }
    writeln!(report, "\nforbidden identity counts\n{}", "-".repeat(88)).unwrap();
    for (k, _) in source::FORBIDDEN {
        writeln!(report, "{k:28}: {}", r["forbidden_identity_counts"][k]).unwrap();
    }
    if !items(&r["failure_examples"]).is_empty() {
        writeln!(report, "\nfailure examples\n{}", "-".repeat(88)).unwrap();
        for ex in items(&r["failure_examples"]) {
            writeln!(report, "{}", crate::event_relation::ascii_json(spaced(ex))).unwrap();
        }
    }
    write_text(&a.report, &report)?;
    let mut companion = a.report.as_os_str().to_owned();
    companion.push(".json");
    write_json(&PathBuf::from(companion), &r)?;
    if r["structural_pass"] != true || r["semantic_pass"] != true {
        return Err(report);
    }
    for (to, from) in [
        ("relation_checks", "architectural_relation_checks"),
        ("relation_misses", "architectural_relation_misses"),
        ("relation_conflicts", "architectural_relation_conflicts"),
    ] {
        ir["verification"][to] = r[from].clone();
    }
    for k in [
        "source_transitions",
        "scheduler_relation_checks",
        "scheduler_relation_failures",
        "scheduler_unsatisfied_rows",
        "forbidden_identity_counts",
        "semantic_pass",
        "structural_pass",
    ] {
        ir["verification"][k] = r[k].clone();
    }
    write_json(&a.output_ir, &ir)?;
    writeln!(report, "promoted_ir={}", a.output_ir.display()).unwrap();
    Ok(report)
}
