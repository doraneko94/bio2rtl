//! Prove that a narrow stored value is a function of another register.
mod lower;
use crate::event_relation::{Transition, quoted_name, transitions, write_json, write_text};
use crate::semantic_json::{array, int, items, name, refs};
use crate::xschem::read_json;
use clap::Parser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::ffi::OsString;
use std::fmt::Write;
use std::path::PathBuf;
type Result<T> = std::result::Result<T, String>;
type Uses = Map<String, Set<String>>;
const NOTES: [&str; 5] = [
    "Pair closures are conservative over-approximations of the corrected feasibility-proven source relation.",
    "Third-register, scheduler, and GPIO guard constraints are ignored rather than assumed.",
    "External outcome dependencies are enumerated from proof-backed domains or widened to the full target domain.",
    "Automatic candidates must have a recognized low-cost derivation and no architectural outcome readers.",
    "No protocol names, basic-block identity, transition ID special cases, or fixed GPIO bit numbers participate in discovery.",
];
#[derive(Serialize, Deserialize)]
struct Candidate {
    target: String,
    source: String,
    reachable_pairs: Set<(i64, i64)>,
    mapping: Vec<(i64, i64)>,
    expression: Value,
    expression_kind: String,
    removed_storage_bits: i64,
    source_width: i64,
    target_width: i64,
    transition_checks: usize,
    iterations: usize,
    #[serde(default)]
    outcome_readers: Vec<String>,
    #[serde(default)]
    predicate_users: Vec<String>,
    #[serde(default)]
    proof_context: Vec<String>,
}
#[derive(Serialize)]
struct Analysis {
    source_transitions: usize,
    pair_candidates_checked: usize,
    candidates: Vec<Candidate>,
    notes: [&'static str; 5],
}
fn encoding(source: &str, m: &Map<i64, i64>) -> Option<(&'static str, Value)> {
    if m.is_empty() {
        return None;
    }
    let r = json!(["REG", source]);
    if m.iter().all(|(x, y)| x == y) {
        return Some(("IDENTITY", r));
    }
    if m.values().any(|&y| y != 0 && y != 1) {
        return None;
    }
    let test = |op, v| json!([op, r, ["CONST", v]]);
    if m.iter().all(|(&x, &y)| y == i64::from(x != 0)) {
        return Some(("NONZERO", test("NE", 0)));
    }
    if m.iter().all(|(&x, &y)| y == i64::from(x == 0)) {
        return Some(("IS_ZERO", test("EQ", 0)));
    }
    for (v, k, op) in [(1, "EQ_CONST", "EQ"), (0, "NE_CONST", "NE")] {
        let mut matches = m.iter().filter(|(_, y)| **y == v);
        if let Some((&x, _)) = matches.next()
            && matches.next().is_none()
        {
            return Some((k, test(op, x)));
        }
    }
    let max = m.last_key_value().unwrap().0.unsigned_abs();
    for bit in 0..(u64::BITS - max.leading_zeros()).max(1) {
        let expr = json!(["BIT_VALUE", r, bit]);
        if m.iter().all(|(&x, &y)| y == (x >> bit) & 1) {
            return Some(("BIT_SELECT", expr));
        }
        if m.iter().all(|(&x, &y)| y == 1 - ((x >> bit) & 1)) {
            return Some(("NOT_BIT_SELECT", json!(["EQ", expr, ["CONST", 0]])));
        }
    }
    None
}
struct Context<'a> {
    ir: &'a Value,
    transitions: Vec<Transition<'a>>,
    domains: Map<String, Vec<i64>>,
    widths: Map<String, i64>,
    storage: Map<String, i64>,
    predicate_users: Uses,
    readers: Uses,
    dependencies: Uses,
    guards: Vec<Set<String>>,
}
impl Context<'_> {
    fn pair(&self, source: &str, target: &str) -> Result<Option<Candidate>> {
        let mut context = Set::new();
        for r in [source, target] {
            if let Some(deps) = self.dependencies.get(r) {
                context.extend(deps.iter().cloned());
            }
        }
        for g in &self.guards {
            if g.contains(target) || g.contains(source) {
                context.extend(g.iter().cloned());
            }
        }
        context.remove(source);
        context.remove(target);
        if context.len() > 2
            || context
                .iter()
                .any(|r| self.domains.get(r).is_none_or(|vs| vs.len() > 8))
        {
            return Ok(None);
        }
        let mut tracked: Vec<_> = context
            .iter()
            .cloned()
            .chain([source.to_owned(), target.to_owned()])
            .collect();
        tracked.sort();
        if tracked
            .iter()
            .map(|r| self.domains[r].len())
            .product::<usize>()
            > 4096
        {
            return Ok(None);
        }
        let closure = crate::joint_domain::closure::explore(
            self.ir,
            &self.transitions,
            &tracked,
            &self.domains,
        )?;
        if closure.states.len() > 4096 {
            return Ok(None);
        }
        let s = tracked.iter().position(|r| r == source).unwrap();
        let t = tracked.iter().position(|r| r == target).unwrap();
        let mut mapping = Map::new();
        for state in &closure.states {
            if mapping
                .insert(state[s], state[t])
                .is_some_and(|v| v != state[t])
            {
                return Ok(None);
            }
        }
        let Some((kind, expr)) = encoding(source, &mapping) else {
            return Ok(None);
        };
        let uses = |m: &Uses| m.get(target).into_iter().flatten().cloned().collect();
        Ok(Some(Candidate {
            source: source.into(),
            target: target.into(),
            source_width: self.widths[source],
            target_width: self.widths[target],
            removed_storage_bits: self.storage[target],
            reachable_pairs: mapping.iter().map(|(&x, &y)| (x, y)).collect(),
            mapping: mapping.into_iter().collect(),
            expression: expr,
            expression_kind: kind.into(),
            transition_checks: closure.checks,
            iterations: closure.iterations,
            proof_context: context.into_iter().collect(),
            outcome_readers: uses(&self.readers),
            predicate_users: uses(&self.predicate_users),
        }))
    }
}
fn analyze(complete: &Value, baseline: &Value, jobs: usize) -> Result<(Analysis, usize)> {
    let trs = transitions(complete)?;
    let plans = crate::joint_domain::storage_rows(baseline)?;
    let domains = crate::joint_domain::domains(baseline, &plans)?;
    let mut ctx = Context {
        ir: complete,
        transitions: trs,
        domains,
        widths: Map::new(),
        storage: Map::new(),
        predicate_users: Map::new(),
        readers: Map::new(),
        dependencies: Map::new(),
        guards: Vec::new(),
    };
    for p in array(&baseline["predicate_basis"])? {
        let mut sources = Set::new();
        refs(&p["expression"], &mut sources);
        for r in sources {
            ctx.predicate_users
                .entry(r)
                .or_default()
                .insert(name(&p["id"])?.into());
        }
    }
    for row in array(&baseline["update_rules"])? {
        let target = name(&row["target"])?;
        let mut sources = Set::new();
        refs(&row["outcome"], &mut sources);
        sources.remove(target);
        for r in sources {
            ctx.readers.entry(r).or_default().insert(target.into());
        }
    }
    for row in array(&complete["update_rules"])? {
        refs(
            &row["outcome"],
            ctx.dependencies
                .entry(name(&row["target"])?.into())
                .or_default(),
        );
    }
    let predicates: Map<_, _> = array(&complete["predicate_basis"])?
        .iter()
        .map(|p| Ok((name(&p["id"])?, &p["expression"])))
        .collect::<Result<_>>()?;
    let mut seen = Set::new();
    for tr in &ctx.transitions {
        for g in tr.guard {
            let id = name(&g["basis"])?;
            if seen.insert(id) {
                let mut s = Set::new();
                refs(
                    predicates
                        .get(id)
                        .ok_or_else(|| format!("missing predicate {id}"))?,
                    &mut s,
                );
                ctx.guards.push(s);
            }
        }
    }
    let mut eligible = Vec::new();
    for reg in array(&complete["architectural_registers"])? {
        let n = name(&reg["id"])?;
        let width = int(&reg["width"])?;
        let stored = plans
            .get(n)
            .and_then(|v| v.get("storage_bits"))
            .map(int)
            .transpose()?
            .unwrap_or(width);
        ctx.widths.insert(n.into(), width);
        ctx.storage.insert(n.into(), stored);
        if reg["kind"] != "GPIO" && stored > 0 && ctx.domains.get(n).is_some_and(|vs| vs.len() <= 8)
        {
            eligible.push(n);
        }
    }
    let mut pairs = Vec::new();
    for &s in &eligible {
        for &t in &eligible {
            if s != t && !ctx.readers.contains_key(t) && ctx.storage[t] <= 2 {
                pairs.push((s, t));
            }
        }
    }
    let workers = jobs.clamp(1, pairs.len().max(1));
    let gather = |worker: usize| -> Result<Vec<Candidate>> {
        let mut out = Vec::new();
        for &(s, t) in pairs.iter().skip(worker).step_by(workers) {
            if let Some(c) = ctx.pair(s, t)? {
                out.push(c);
            }
        }
        Ok(out)
    };
    let mut candidates = if workers == 1 {
        gather(0)?
    } else {
        std::thread::scope(|scope| -> Result<Vec<Candidate>> {
            let mut threads = Vec::new();
            let gather = &gather;
            for i in 0..workers {
                threads.push(scope.spawn(move || gather(i)));
            }
            let mut out = Vec::new();
            for thread in threads {
                out.extend(thread.join().map_err(|_| "derived-state worker failed")??);
            }
            Ok(out)
        })?
    };
    candidates.sort_by_key(|c| {
        (
            Reverse(c.removed_storage_bits),
            !matches!(c.expression_kind.as_str(), "IDENTITY" | "BIT_SELECT"),
            c.target.clone(),
            c.source.clone(),
        )
    });
    Ok((
        Analysis {
            source_transitions: ctx.transitions.len(),
            pair_candidates_checked: pairs.len(),
            candidates,
            notes: NOTES,
        },
        workers,
    ))
}
fn seq(parts: Vec<String>, tuple: bool) -> String {
    let suffix = if tuple && parts.len() == 1 { "," } else { "" };
    let content = parts.join(", ");
    if tuple {
        format!("({content}{suffix})")
    } else {
        format!("[{content}]")
    }
}
fn pairs_repr<'a>(pairs: impl Iterator<Item = &'a (i64, i64)>, tuple: bool) -> String {
    seq(pairs.map(|(a, b)| format!("({a}, {b})")).collect(), tuple)
}
fn names_repr(names: &[String], tuple: bool) -> String {
    seq(names.iter().map(|s| quoted_name(s)).collect(), tuple)
}
#[derive(Parser)]
struct Analyze {
    #[arg(long)]
    complete_ir: PathBuf,
    #[arg(long)]
    baseline_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    json_output: Option<PathBuf>,
    #[arg(long,default_value_t=std::thread::available_parallelism().map_or(1,|n|n.get().min(12)) as i64)]
    jobs: i64,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Analyze::parse_from(args);
    let (analysis, jobs) = analyze(
        &read_json(&a.complete_ir)?,
        &read_json(&a.baseline_ir)?,
        a.jobs.max(1) as usize,
    )?;
    let mut log = format!(
        "DEDICATED EVENT SIMPLE DERIVED-STATE ANALYSIS\n{}\nsource transitions          : {}\npair candidates checked     : {}\naccepted simple candidates  : {}\nparallel workers            : {jobs}\n",
        "=".repeat(88),
        analysis.source_transitions,
        analysis.pair_candidates_checked,
        analysis.candidates.len()
    );
    for (i, c) in analysis.candidates.iter().enumerate() {
        writeln!(log,"candidate[{i}] target/source : {} <- {}\ncandidate[{i}] expression    : {} {}\ncandidate[{i}] mapping       : {}\ncandidate[{i}] reachable pair: {}\ncandidate[{i}] proof context : {}\ncandidate[{i}] removed bits  : {}\ncandidate[{i}] predicate use : {}\ncandidate[{i}] outcome reader: {}",
            c.target,c.source,c.expression_kind,crate::semantic_literal::repr(&c.expression),pairs_repr(c.mapping.iter(),true),pairs_repr(c.reachable_pairs.iter(),true),
            names_repr(&c.proof_context,true),c.removed_storage_bits,names_repr(&c.predicate_users,true),names_repr(&c.outcome_readers,true)).unwrap();
    }
    log.push_str("\nNotes:\n");
    for n in NOTES {
        writeln!(log, "- {n}").unwrap();
    }
    write_text(&a.output, &log)?;
    if let Some(p) = a.json_output {
        write_json(&p, &json!(analysis))?;
    }
    Ok(log)
}
pub(crate) use lower::{apply, verify};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_a_function_of_a_counter_and_rejects_a_second_value_at_the_same_count() {
        let registers = json!([{"id":"count","kind":"PHYSICAL","width":2},{"id":"busy","kind":"SEMANTIC","width":1}]);
        let mut rules = Vec::new();
        for (i, target_value) in [0, 1, 1, 1].iter().enumerate() {
            for (target, value) in [("count", i as i64), ("busy", *target_value)] {
                rules.push(json!({"event_class":"edge","source_transition_ids":[format!("move{i}")],"target":target,"enable":[],"outcome":["CONST",value]}));
            }
        }
        let mut ir = json!({"architectural_registers":registers,"startup":{"register_values":[{"register":"count","value":["CONST",0]},{"register":"busy","value":["CONST",0]}]},
            "predicate_basis":[],"update_rules":rules,"storage_optimization":{"register_storage":[{"register":"count","storage_bits":2},{"register":"busy","storage_bits":1}]}});
        let one = analyze(&ir, &ir, 1).unwrap().0;
        let many = analyze(&ir, &ir, 8).unwrap().0;
        assert_eq!(json!(one), json!(many));
        assert_eq!(one.candidates.len(), 1);
        assert_eq!(
            one.candidates[0].expression,
            json!(["NE", ["REG", "count"], ["CONST", 0]])
        );
        for (target, value) in [("count", 0), ("busy", 1)] {
            ir["update_rules"].as_array_mut().unwrap().push(json!({"event_class":"other","source_transition_ids":["ambiguous"],"target":target,"outcome":["CONST",value],"enable":[]}));
        }
        assert!(analyze(&ir, &ir, 1).unwrap().0.candidates.is_empty());
    }
}
