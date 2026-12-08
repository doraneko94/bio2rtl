//! Replace a tracked one-bit register only if a formula agrees at every current and next class.
pub(crate) mod apply;
pub(crate) mod projection;
pub(crate) mod recurrence;
use crate::{
    event_relation::{write_json, write_text},
    semantic_frontend::hash,
    semantic_json::{array, int, ints, items, name, names, refs},
    semantic_literal::repr,
    xschem::read_json,
};
use clap::Parser;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    fmt::Write,
    path::PathBuf,
};
type Result<T> = std::result::Result<T, String>;
const MODEL: &str = "SCHEMA_DRIVEN_LEGAL_PRODUCT_CANONICAL_CLASS_CURRENT_AND_NEXT";
#[derive(Parser)]
struct Analyze {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    quotient: PathBuf,
    #[arg(long)]
    legal_product: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
struct Atom<'a> {
    reg: &'a str,
    value: i64,
    column: Vec<bool>,
}
impl Atom<'_> {
    fn label(&self) -> String {
        format!("({}=={})", self.reg, self.value)
    }
    fn json(&self) -> Value {
        json!({"kind":"EQ","register":self.reg,"value":self.value,"text":self.label()})
    }
}
#[derive(PartialOrd, Ord, PartialEq, Eq, Copy, Clone)]
enum Op {
    Atom,
    And,
    Or,
}
struct Match {
    rank: (Op, usize, String),
    form: Value,
}
fn fit(atoms: &[Atom], required: &[bool]) -> Option<Match> {
    let mut best = None::<Match>;
    let mut consider = |op: Op, a: &Atom, b: &Atom| {
        let regs = 1 + usize::from(a.reg != b.reg);
        if best
            .as_ref()
            .is_some_and(|m| (m.rank.0, m.rank.1) < (op, regs))
        {
            return;
        }
        let valid = a
            .column
            .iter()
            .zip(&b.column)
            .zip(required)
            .all(|((&x, &y), &z)| match op {
                Op::Atom => x == z,
                Op::And => (x && y) == z,
                Op::Or => (x || y) == z,
            });
        if !valid {
            return;
        }
        let (label, form) = if op == Op::Atom {
            (a.label(), json!({"kind":"ATOM","atom":a.json()}))
        } else {
            let k = if op == Op::And { "AND" } else { "OR" };
            (
                format!("({} {k} {})", a.label(), b.label()),
                json!({"kind":k,"left":a.json(),"right":b.json()}),
            )
        };
        let rank = (op, regs, label);
        if best.as_ref().is_none_or(|m| rank < m.rank) {
            best = Some(Match { rank, form });
        }
    };
    for a in atoms {
        consider(Op::Atom, a, a);
    }
    for (i, a) in atoms.iter().enumerate() {
        for b in &atoms[i + 1..] {
            consider(Op::And, a, b);
            consider(Op::Or, a, b);
        }
    }
    best
}
fn classes(rows: &[Value], index: usize) -> Result<Set<i64>> {
    rows.iter().map(|r| int(&r[index])).collect()
}
fn position(schema: &Value, n: &str) -> Result<usize> {
    items(schema)
        .iter()
        .position(|v| v == n)
        .ok_or_else(|| "FAIL legal product tuple schema missing class/next_class".into())
}
fn references(e: &Value) -> Set<String> {
    let mut rs = Set::new();
    refs(e, &mut rs);
    rs
}
fn analyze(ir: &Value, q: &Value, lp: &Value) -> Result<(Vec<Value>, Value)> {
    let states = items(&lp["states"]);
    let edges = items(&lp["unique_edges"]);
    if lp["proof_result"] != "PASS" || states.is_empty() {
        return Err("FAIL legal product is not a nonempty PASS artifact".into());
    }
    let state_index = position(&lp["state_tuple"], "class")?;
    let edge_from = position(&lp["edge_tuple"], "class")?;
    let edge_to = position(&lp["edge_tuple"], "next_class")?;
    let reachable = classes(states, state_index)?;
    // The formula depends only on its class representative. Include both endpoints of every
    // stored edge, even when a next class is absent from the supplied list of current states.
    let mut checked = reachable.clone();
    checked.extend(classes(edges, edge_from)?);
    checked.extend(classes(edges, edge_to)?);
    let tracked = names(&q["tracked_registers"])?;
    let mut reps = Map::new();
    for c in array(&q["classes"])? {
        let vals = ints(&c["representative"])?;
        if vals.len() != tracked.len() {
            return Err("invalid representative width".into());
        }
        reps.insert(int(&c["code"])?, vals);
    }
    let reps_for = |codes: &Set<i64>| {
        codes
            .iter()
            .map(|c| {
                reps.get(c)
                    .ok_or_else(|| format!("missing representative for class {c}"))
            })
            .collect::<Result<Vec<_>>>()
    };
    let current = reps_for(&reachable)?;
    let all = reps_for(&checked)?;
    let plans = array(&ir["storage_optimization"]["register_storage"])?
        .iter()
        .map(|r| Ok((name(&r["register"])?, r)))
        .collect::<Result<Map<_, _>>>()?;
    let mut physical = Vec::new();
    for (i, r) in tracked.iter().enumerate() {
        let Some(plan) = plans.get(r.as_str()) else {
            continue;
        };
        let width = int(&plan["storage_bits"])?;
        if width > 0
            && !matches!(
                plan["storage_kind"].as_str(),
                Some("CONST" | "DERIVED_EXPR" | "PHASE_LOCAL_ELIDED")
            )
        {
            physical.push((i, r, width));
        }
    }
    let mut predicates = Map::new();
    for p in array(&ir["predicate_basis"])? {
        predicates.insert(name(&p["id"])?, references(&p["expression"]));
    }
    let rules = array(&ir["update_rules"])?
        .iter()
        .map(|r| (r, references(&r["outcome"])))
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    for &(idx, target, _) in physical.iter().filter(|(_, _, w)| *w == 1) {
        let mut guard_users = Vec::new();
        let mut outcome_users = Vec::new();
        for (r, reads) in &rules {
            let mut used = Vec::new();
            for g in items(&r["enable"]) {
                let id = name(&g["basis"])?;
                if predicates.get(id).is_some_and(|regs| regs.contains(target)) {
                    used.push(id);
                }
            }
            if !used.is_empty() {
                guard_users.push(json!({"rule_id":r["rule_id"],"event_class":r["event_class"],"predicates":used,"target":r["target"]}));
            }
            if r["target"] != target.as_str() && reads.contains(target) {
                outcome_users.push(&r["rule_id"]);
            }
        }
        let mut atoms = Vec::new();
        for &(ri, reg, _) in &physical {
            if ri == idx {
                continue;
            }
            let values: Set<_> = current.iter().map(|s| s[ri]).collect();
            for value in values {
                atoms.push(Atom {
                    reg,
                    value,
                    column: all.iter().map(|s| s[ri] == value).collect(),
                });
            }
        }
        let mut row = json!({"register":target,"source_storage_bits":1,"consumer_discovery":{"predicate_rules":guard_users,"outcome_rules":outcome_users},"formulas_checked":atoms.len()*atoms.len()});
        if let Some(m) = fit(&atoms, &all.iter().map(|s| s[idx] != 0).collect::<Vec<_>>()) {
            row["classification"] = "PASS_CANONICAL_ELIMINATION".into();
            row["formula"] = m.form;
            row["formula_text"] = m.rank.2.into();
            row["current_states_checked"] = states.len().into();
            row["current_mismatches"] = 0.into();
            row["edge_instances_checked"] = edges.len().into();
            row["source_mismatches"] = 0.into();
            row["next_mismatches"] = 0.into();
            row["reachable_classes"] = reachable.len().into();
        } else {
            row["classification"] = "NO_BOUNDED_FORMULA".into();
        }
        rows.push(row);
    }
    Ok((
        rows,
        json!({"states":states.len(),"raw_edges":lp["raw_edge_count"],"stored_unique_edges":edges.len(),"reachable_classes":reachable.len()}),
    ))
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Analyze::parse_from(argv);
    let (rows, summary) = analyze(
        &read_json(&a.ir)?,
        &read_json(&a.quotient)?,
        &read_json(&a.legal_product)?,
    )?;
    write_json(
        &a.output,
        &json!({"version":"observation-local-state-specialization-v1-bounded-generic","inputs":{"ir_sha256":hash(&a.ir)?,"quotient_sha256":hash(&a.quotient)?,"legal_product_sha256":hash(&a.legal_product)?},"proof_model":MODEL,"legal_product":summary,"search_space":"other physical tracked register == reachable constant; one atom or two-atom AND/OR","results":rows}),
    )?;
    let mut text = format!(
        "BIO2RTL GENERIC OBSERVATION-LOCAL STATE SPECIALIZATION\n{}\nlegal product: {} states / {} raw edges / {} stored unique edges\n",
        "=".repeat(96),
        summary["states"],
        repr(&summary["raw_edges"]),
        summary["stored_unique_edges"]
    );
    for r in &rows {
        write!(
            text,
            "{}: {}",
            name(&r["register"])?,
            name(&r["classification"])?
        )
        .unwrap();
        if let Some(f) = r["formula_text"].as_str() {
            write!(text, " -> {f}").unwrap()
        }
        text.push('\n');
    }
    text.push_str(if rows.iter().any(|r| r["formula"].is_object()) {
        "RESULT: PASS\n"
    } else {
        "RESULT: NO CANDIDATE\n"
    });
    write_text(&a.report, &text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_formula_that_matches_current_classes_but_not_an_edge_destination() {
        let ir = json!({"storage_optimization":{"register_storage":[
        {"register":"target","storage_kind":"DIRECT","storage_bits":1},{"register":"peer","storage_kind":"DIRECT","storage_bits":2}]},"predicate_basis":[],"update_rules":[]});
        let q = json!({"tracked_registers":["target","peer"],"classes":[{"code":0,"representative":[0,0]},{"code":1,"representative":[1,1]},{"code":2,"representative":[0,1]}]});
        let mut lp = json!({"proof_result":"PASS","states":[[0],[1]],"unique_edges":[[0,1]],"state_tuple":["class"],"edge_tuple":["class","next_class"]});
        assert_eq!(
            analyze(&ir, &q, &lp).unwrap().0[0]["formula_text"],
            "(peer==1)"
        );
        lp["unique_edges"] = json!([[0, 1], [1, 2]]);
        assert_eq!(
            analyze(&ir, &q, &lp).unwrap().0[0]["classification"],
            "NO_BOUNDED_FORMULA"
        );
    }
}
