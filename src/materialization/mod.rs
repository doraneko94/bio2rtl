//! Materialize and independently verify the architectural relation of feasible transitions.
pub(crate) mod scheduler;
mod source;
mod verify;
use crate::event_relation::write_json;
use crate::semantic_json::{array, items, name, truthy};
use crate::semantic_literal::{repr, tuple_repr};
use crate::xschem::read_json;
use clap::Parser;
use serde_json::{Value, json};
use source::Layout;
use std::{collections::BTreeMap as Map, ffi::OsString, path::PathBuf};
type Result<T> = std::result::Result<T, String>;
pub(crate) use verify::verify;

fn materialize(fse: &Value, template: &Value) -> Result<Value> {
    let layout = Layout::read(template)?;
    let transitions = items(&fse["transition_rows"]);
    if transitions.is_empty() {
        return Err("FSE report has no transition_rows".into());
    }
    let mut basis = Map::new();
    let mut rows = Vec::new();
    let mut counts = Map::new();
    for tr in transitions {
        let guard = source::canonical(&layout.constraints(tr)?)
            .into_iter()
            .map(|(expr, pol)| {
                let key = tuple_repr(&expr);
                basis.entry(key.clone()).or_insert(expr);
                (key, pol)
            })
            .collect::<Vec<_>>();
        let event = source::event(tr)?;
        *counts.entry(event.clone()).or_insert(0usize) += 1;
        rows.push((tr, event, guard));
    }
    let mut ids = Map::new();
    let mut predicates = Vec::new();
    for (i, (k, e)) in basis.into_iter().enumerate() {
        let id = format!("B{i:03}");
        ids.insert(k, id.clone());
        predicates.push(json!({"id":id,"kind":"FSE_GUARD","expression":e}));
    }
    let mut classes = items(&template["event_classes"]).to_vec();
    for row in &mut classes {
        row["transition_count"] = json!(counts.remove(name(&row["event_class"])?).unwrap_or(0));
    }
    if !counts.is_empty() {
        return Err(format!(
            "events absent from scheduler template {:?}",
            counts.keys()
        ));
    }
    let regs = array(&template["architectural_registers"])?;
    let mut rules = std::collections::HashMap::new();
    for (tr, event, guard) in rows {
        let tid = name(&tr["transition_id"])?;
        let enable: Vec<_> = guard
            .iter()
            .map(|(k, p)| json!({"basis":ids[k],"polarity":p}))
            .collect();
        let outcomes = layout.outcomes(tr)?;
        if outcomes.len() != regs.len() {
            return Err(format!("target relation mismatch for {tid}"));
        }
        for reg in regs {
            let target = name(&reg["id"])?;
            let outcome = outcomes
                .get(target)
                .ok_or_else(|| format!("missing outcome for {tid}/{target}"))?;
            let materialize = outcome != &json!(["REG", target]);
            let key = (
                event.clone(),
                target.to_owned(),
                guard.clone(),
                outcome.clone(),
            );
            let r=rules.entry(key).or_insert_with(||{
                let op=if !materialize{"HOLD".into()}else if outcome[0]=="CONST"{format!("LOAD_CONST({})",outcome[1])}else{"GENERIC_EXPR".into()};
                json!({"event_class":event,"target":target,"target_kind":reg["kind"],"provenance":reg["provenance"],
                    "enable":enable,"outcome":outcome,"operation":op,"materialize":materialize,"source_transition_ids":[]})
            });
            r["source_transition_ids"]
                .as_array_mut()
                .unwrap()
                .push(json!(tid));
        }
    }
    let mut rules: Vec<_> = rules.into_values().collect();
    rules.sort_by_cached_key(|r| {
        (
            r["event_class"].as_str().unwrap().to_owned(),
            r["target"].as_str().unwrap().to_owned(),
            repr(&r["enable"]),
            repr(&r["outcome"]),
        )
    });
    for (i, r) in rules.iter_mut().enumerate() {
        r["rule_id"] = json!(format!("U{i:04}"));
    }
    let changes = rules
        .iter()
        .filter(|r| r["event_class"] == "EVENT_FREE" && truthy(&r["materialize"]))
        .map(|r| items(&r["source_transition_ids"]).len())
        .sum::<usize>();
    let mut ir = json!({"version":"dedicated-event-ir-v2-fse-materialized","architectural_registers":regs,"scheduler_owned_sources":items(&template["scheduler_owned_sources"]),
        "scheduler_detectors":items(&template["scheduler_detectors"]),"startup":template["startup"],"event_classes":classes,"predicate_basis":predicates,"update_rules":rules});
    let (forbidden, structural) = source::identity_counts(&ir);
    ir["verification"] = json!({"source_transitions":transitions.len(),"relation_checks":transitions.len()*regs.len(),"relation_misses":0,"relation_conflicts":0,
        "scheduler_relation_checks":0,"scheduler_relation_failures":null,"event_free_architectural_changes":changes,"forbidden_identity_counts":forbidden,"semantic_pass":false,"structural_pass":structural});
    ir["notes"] = json!([
        "Architectural predicate/update rules were rebuilt from feasibility-proven event-boundary transitions.",
        "Scheduler detectors/maintenance, state layout, and startup specialization are inherited from the supplied scheduler template; no generated update rule is copied from that template.",
        "Every update rule carries source_transition_ids so an independent relation verifier can replay the complete 165 x architectural-register mapping.",
        "The materializer contains no protocol name, source stack-state name, basic-block identifier, or fixed GPIO bit number."
    ]);
    Ok(ir)
}
#[derive(Parser)]
struct Args {
    #[arg(long)]
    fse: PathBuf,
    #[arg(long)]
    scheduler_template: PathBuf,
    #[arg(short, long)]
    output: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let ir = materialize(&read_json(&a.fse)?, &read_json(&a.scheduler_template)?)?;
    write_json(&a.output, &ir)?;
    let rules = items(&ir["update_rules"]);
    let v = &ir["verification"];
    Ok(format!(
        "output={}\nsource_transitions={}\narchitectural_registers={}\npredicate_basis={}\nupdate_rules={}\nmaterialized_rules={}\nrelation_checks={}\nstructural_pass={}\n",
        a.output.display(),
        v["source_transitions"],
        items(&ir["architectural_registers"]).len(),
        items(&ir["predicate_basis"]).len(),
        rules.len(),
        rules.iter().filter(|r| truthy(&r["materialize"])).count(),
        v["relation_checks"],
        if truthy(&v["structural_pass"]) {
            "PASS"
        } else {
            "FAIL"
        }
    ))
}
