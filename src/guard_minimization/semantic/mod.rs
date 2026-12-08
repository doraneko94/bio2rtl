//! Eliminate redundant update guards over the verified finite predicate domains.
mod domain;
use super::{Cube, GuardDomain, Map, Result, Set, cube, groups, minimized_rules};
use crate::event_relation::{write_json, write_text};
use crate::semantic_json::{array, int, items, name, truthy};
use crate::xschem::read_json;
use clap::Parser;
use domain::Domain;
use serde_json::{Value, json};
use std::{ffi::OsString, path::PathBuf};

fn attach(ir: &mut Value, an: &Value) -> Result<()> {
    let mut joint = json!({"version":1,"proof_model":"FSE_JOINT_CONTROL_OVERAPPROX_V1"});
    for k in [
        "source_transitions",
        "core_registers",
        "context_registers",
        "tracked_registers",
        "raw_domain_product",
        "reachable_states",
        "iterations",
        "transition_checks",
        "fallback_external_updates",
        "predicate_ids",
        "state_tuples",
        "notes",
    ] {
        joint[k] = an
            .get(k)
            .ok_or_else(|| format!("missing joint-domain field {k}"))?
            .clone();
    }
    let mut patterns = Vec::new();
    for sig in array(&an["truth_patterns"])? {
        let mut row = Vec::new();
        for lit in array(sig)? {
            let [p, pol] = array(lit)? else {
                return Err("invalid joint-domain literal".into());
            };
            row.push(json!({"basis":name(p)?,"polarity":truthy(pol)}));
        }
        patterns.push(row);
    }
    joint["truth_patterns"] = json!(patterns);
    ir["joint_control_domain"] = joint;
    Ok(())
}
#[derive(Parser)]
struct Minimize {
    #[arg(long)]
    expression_minimized_complete_ir: PathBuf,
    #[arg(long)]
    joint_domain: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
pub(crate) fn minimize(args: &[OsString]) -> Result<String> {
    let a = Minimize::parse_from(args);
    let mut ir: Value = read_json(&a.expression_minimized_complete_ir)?;
    let an: Value = read_json(&a.joint_domain)?;
    attach(&mut ir, &an)?;
    let domain = Domain::read(&ir)?;
    let src = array(&ir["update_rules"])?;
    if src.is_empty() {
        return Err("Dedicated Event IR has no update_rules".into());
    }
    let mut grouping = groups(src, false)?;
    let mut max_source = 0;
    for rows in grouping.values_mut() {
        for r in rows {
            r.guard = domain.canonical(&r.guard).ok_or_else(|| {
                format!(
                    "source rule has contradictory equivalent predicates: {}",
                    r.row["rule_id"]
                )
            })?;
            if truthy(&r.row["materialize"]) {
                max_source = max_source.max(r.guard.len());
            }
        }
    }
    let output = minimized_rules(&grouping, &domain, 'S')?;
    let used = output
        .iter()
        .flat_map(|r| items(&r["enable"]))
        .map(|g| name(&g["basis"]))
        .collect::<Result<Set<_>>>()?
        .len();
    let (unique, finite, fallback, max_assignments) = domain.statistics();
    let (source_total, source_nonhold, min_count) = (
        src.len(),
        src.iter().filter(|r| truthy(&r["materialize"])).count(),
        output.len(),
    );
    let min_lits: usize = output.iter().map(|r| items(&r["enable"]).len()).sum();
    let stats = json!({"source_rules":source_total,"source_materialized_rules":source_nonhold,
        "source_enable_literals":src.iter().filter(|r|truthy(&r["materialize"])).map(|r|items(&r["enable"]).len()).sum::<usize>(),
        "minimized_rules":min_count,"minimized_enable_literals":min_lits,"predicate_basis_total":items(&ir["predicate_basis"]).len(),
        "predicate_basis_exact_unique":unique,"predicate_basis_used":used,"finite_components":finite,"fallback_components":fallback,
        "max_component_assignments":max_assignments,"max_source_cube_literals":max_source,"max_minimized_cube_literals":output.iter().map(|r|items(&r["enable"]).len()).max().unwrap_or(0),
        "semantic_cross_outcome_overlaps":0});
    ir["version"] = json!(format!(
        "{}+semguard-v1",
        ir["version"].as_str().unwrap_or("dedicated-event-ir")
    ));
    ir["update_rules"] = json!(output);
    ir["semantic_guard_minimization"] = json!({"version":1,"proof_model":"PREDICATE_COMPONENT_FINITE_DOMAIN_CARTESIAN_OVERAPPROX",
        "complete_source_relation":true,"hold_rows_used_as_offset":true,"outside_source_relation":"DONT_CARE_ONLY_WITHIN_PROVEN_STATE_DOMAIN",
        "stats":stats,"components":domain.describe(),"joint_control_domain_used":true,"joint_control_domain_recomputed":false,"joint_control_domain_stage_separate":true,
        "notes":["Predicate relations are derived only from proof-backed per-register value domains and exact predicate expressions.",
        "Finite connected predicate components are exhaustively enumerated; large or unsupported components fall back to independent Boolean semantics.",
        "HOLD rows remain the OFF-set and are never emitted as update rules.",
        "A generalized guard is rejected if it has any feasible overlap with a different source outcome over the proof-backed Cartesian domain.",
        "No protocol name, GPIO number, source stack-state name, basic-block identity, or transition identity is used to decide a rewrite."]});
    ir.as_object_mut().unwrap().entry("notes").or_insert(json!([])).as_array_mut().ok_or("invalid IR notes")?.push(json!(
        "Dedicated update guards were re-minimized with exact finite-domain relationships among predicate-basis values; unsupported components conservatively remain Boolean-independent."));
    let joint = &ir["joint_control_domain"];
    let report = format!(
        "DEDICATED EVENT CACHED JOINT-CONTROL GUARD MINIMIZATION\n{}\njoint predicate ids          : {}\njoint tracked registers      : {}\njoint reachable tuples       : {}\ncomplete source rows         : {source_total}\ncomplete non-HOLD rows       : {source_nonhold}\nminimized rules              : {min_count}\nminimized guard literals     : {min_lits}\npredicate basis used         : {used}\ncross-outcome feasible overlap: 0\nRESULT                        : PASS\n",
        "=".repeat(96),
        array(&joint["predicate_ids"])?.len(),
        array(&joint["tracked_registers"])?.len(),
        int(&joint["reachable_states"])?
    );
    write_json(&a.output, &ir)?;
    write_text(&a.report, &report)?;
    Ok(report)
}
#[derive(Parser)]
struct Verify {
    #[arg(long)]
    expression_minimized_complete_ir: PathBuf,
    #[arg(long)]
    joint_domain: PathBuf,
    #[arg(long)]
    candidate_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
pub(crate) fn verify(args: &[OsString]) -> Result<String> {
    let a = Verify::parse_from(args);
    let mut ir: Value = read_json(&a.expression_minimized_complete_ir)?;
    let candidate: Value = read_json(&a.candidate_ir)?;
    let an: Value = read_json(&a.joint_domain)?;
    attach(&mut ir, &an)?;
    let domain = Domain::read(&ir)?;
    let joint = &ir["joint_control_domain"];
    let metadata = [
        "proof_model",
        "core_registers",
        "context_registers",
        "tracked_registers",
        "raw_domain_product",
        "reachable_states",
        "predicate_ids",
        "truth_patterns",
    ]
    .iter()
    .all(|k| joint[*k] == candidate["joint_control_domain"][*k]);
    let mut min_by_pair: Map<_, Vec<(Option<Cube>, &Value)>> = Map::new();
    let mut count = 0;
    for r in items(&candidate["update_rules"])
        .iter()
        .filter(|r| truthy(&r["materialize"]))
    {
        min_by_pair
            .entry((name(&r["event_class"])?, name(&r["target"])?))
            .or_default()
            .push((domain.canonical(&cube(r)?), &r["outcome"]));
        count += 1;
    }
    let (mut missing, mut wrong, mut hold, mut cross, mut nonhold) = (0, 0, 0, 0, 0);
    let src = items(&ir["update_rules"]);
    for r in src {
        let key = (name(&r["event_class"])?, name(&r["target"])?);
        let expected = &r["outcome"];
        let is_hold = expected == &json!(["REG", key.1]);
        nonhold += usize::from(!is_hold);
        // Equivalent predicate names can make a source row contradictory.
        let Some(sc) = canonical_source(r, &domain)? else {
            continue;
        };
        let choices = min_by_pair.get(&key).map_or(&[][..], Vec::as_slice);
        let mut covered = false;
        let mut any = false;
        let mut incorrect = false;
        for (guard, outcome) in choices {
            let Some(c) = guard else {
                continue;
            };
            if domain.overlaps(&sc, c) {
                any = true;
                incorrect |= *outcome != expected;
            }
            if *outcome == expected && domain.subsumes(c, &sc) {
                covered = true;
            }
        }
        wrong += usize::from(incorrect);
        hold += usize::from(is_hold && any);
        missing += usize::from(!is_hold && !covered);
    }
    for choices in min_by_pair.values() {
        for (i, (a, x)) in choices.iter().enumerate() {
            if let Some(a) = a {
                for (b, y) in &choices[i + 1..] {
                    if x != y && b.as_ref().is_some_and(|b| domain.overlaps(a, b)) {
                        cross += 1;
                    }
                }
            }
        }
    }
    let relation = missing + wrong + hold + cross == 0;
    let ok = relation && metadata;
    let verdict = |v| if v { "PASS" } else { "FAIL" };
    let errors = usize::from(!metadata) + usize::from(!relation);
    let mut report = format!(
        "CACHED JOINTCTRL SEMANTIC VERIFICATION\n{}\njoint predicates                      : {}\njoint reachable tuples                : {}\nchecked source rows                    : {}\nsource non-HOLD rows                  : {nonhold}\nminimized rules                       : {count}\nuncovered non-HOLD rows               : {missing}\ndifferent-outcome overlap rows        : {wrong}\nHOLD rows spuriously updated          : {hold}\nminimized cross-outcome overlap pairs : {cross}\nmetadata reproduction                 : {}\nerrors                                : {errors}\nRESULT: {}\n",
        "=".repeat(88),
        items(&an["predicate_ids"]).len(),
        int(&an["reachable_states"])?,
        src.len(),
        verdict(metadata),
        verdict(ok)
    );
    if !metadata {
        report.push_str(
            "ERROR: candidate joint-control metadata differs from frozen-domain artifact\n",
        );
    }
    if !relation {
        report.push_str("ERROR: semantic guard relation verification failed\n");
    }
    write_text(&a.output, &report)?;
    if ok { Ok(report) } else { Err(report) }
}
fn canonical_source(r: &Value, domain: &Domain) -> Result<Option<Cube>> {
    let mut row = Cube::new();
    for lit in items(&r["enable"]) {
        let k = domain.basis(name(&lit["basis"])?);
        let v = truthy(&lit["polarity"]);
        if row.insert(k.into(), v).is_some_and(|old| old != v) {
            return Ok(None);
        }
    }
    Ok(Some(row))
}
