//! Minimize RV32 operations in the dedicated-event IR and independently verify changed expressions.
mod simplify;
mod verify;
use crate::event_relation::{write_json, write_text};
use crate::semantic_json::{items, truthy};
use crate::xschem::read_json;
use clap::Parser;
use serde_json::{Value, json};
use simplify::{Domains, nodes};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::ffi::OsString;
use std::path::PathBuf;
type Result<T> = std::result::Result<T, String>;
#[derive(Parser)]
struct Optimize {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
#[derive(Default)]
struct Stats {
    rows: usize,
    changed: usize,
    before: usize,
    after: usize,
}
impl Stats {
    fn rewrite(&mut self, expr: &mut Value, d: &Domains) -> Result<()> {
        let v = d.simplify(expr)?;
        self.rows += 1;
        self.changed += usize::from(v != *expr);
        self.before += nodes(expr);
        self.after += nodes(&v);
        *expr = v;
        Ok(())
    }
}
pub(crate) fn optimize(args: &[OsString]) -> Result<String> {
    let a = Optimize::parse_from(args);
    let mut ir: Value = read_json(&a.ir)?;
    let d = Domains::read(&ir, false)?;
    let mut pred = Stats::default();
    let mut rule = Stats::default();
    let mut startup = Stats::default();
    let mut distinct_before = Set::new();
    let mut distinct_after = Set::new();
    if let Some(rows) = ir.get_mut("predicate_basis").and_then(Value::as_array_mut) {
        for r in rows {
            pred.rewrite(&mut r["expression"], &d)?;
        }
    }
    if let Some(rows) = ir.get_mut("update_rules").and_then(Value::as_array_mut) {
        for r in rows.iter_mut().filter(|r| truthy(&r["materialize"])) {
            distinct_before.insert(r["outcome"].to_string());
            rule.rewrite(&mut r["outcome"], &d)?;
            distinct_after.insert(r["outcome"].to_string());
        }
    }
    if let Some(groups) = ir
        .get_mut("startup")
        .and_then(|v| v.get_mut("startup_run_predicates"))
        .and_then(Value::as_array_mut)
    {
        for g in groups {
            for row in g.as_array_mut().ok_or("expected startup predicate list")? {
                startup.rewrite(&mut row["expression"], &d)?;
            }
        }
    }
    ir["expression_minimization"] = json!({"version":1,"proof_model":"CARTESIAN_OVERAPPROX_EXHAUSTIVE_EQUIVALENCE_REQUIRED",
        "semantic_ir_parent":"DEDICATED_EVENT_GUARDMIN_STORAGE48","policy":[
            "remove CPU-width masks only when recovered register width makes them semantically idle",
            "recover GPIO bit extraction and bit-level comparisons from mask/shift idioms",
            "normalize exact modulo-2^32 arithmetic identities","use proof-backed value domains only for sign/range simplifications",
            "do not change event classes, guards, storage, scheduler, or transition coverage"],"stats":{
            "predicate_expressions":pred.rows,"predicates_changed":pred.changed,"predicate_nodes_before":pred.before,"predicate_nodes_after":pred.after,
            "materialized_rules":rule.rows,"outcome_expressions_changed":rule.changed,"distinct_outcomes_before":distinct_before.len(),"distinct_outcomes_after":distinct_after.len(),
            "outcome_nodes_before":rule.before,"outcome_nodes_after":rule.after,"startup_expressions_changed":startup.changed}});
    write_json(&a.output, &ir)?;
    let report = format!(
        "DEDICATED EVENT EXPRESSION MINIMIZATION\n{}\npredicate expressions       : {}\npredicates changed          : {}\npredicate AST nodes         : {} -> {}\nmaterialized update rules   : {}\noutcomes changed            : {}\ndistinct outcomes           : {} -> {}\noutcome AST nodes           : {} -> {}\nstartup expressions changed : {}\n",
        "=".repeat(88),
        pred.rows,
        pred.changed,
        pred.before,
        pred.after,
        rule.rows,
        rule.changed,
        distinct_before.len(),
        distinct_after.len(),
        rule.before,
        rule.after,
        startup.changed
    );
    write_text(&a.report, &report)?;
    Ok(report)
}
pub(crate) use verify::verify;
