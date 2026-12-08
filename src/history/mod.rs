//! Find equal-width history registers updated on disjoint reachable control states.
pub(crate) mod apply;
pub(crate) mod model;
pub(crate) mod structure;
use crate::{
    event_expr::{Expression, Registers},
    event_relation::{has_source, substitute, write_json, write_text},
    semantic_json::{array, int, ints, items, name, names, refs, truthy},
    semantic_literal::repr,
    xschem::read_json,
};
use clap::Parser;
use serde_json::{Value, json};
use std::{
    cell::OnceCell,
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    fmt::Write,
    path::PathBuf,
};
type Result<T> = std::result::Result<T, String>;
type Guard<'a> = Set<(&'a str, bool)>;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    domain: PathBuf,
    #[arg(long)]
    output_json: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

struct Predicate<'a> {
    value: &'a Value,
    reads: Set<String>,
    tracked: bool,
    column: OnceCell<Result<Vec<bool>>>,
}
impl Predicate<'_> {
    fn values(&self, states: &[Registers]) -> Result<&[bool]> {
        self.column
            .get_or_init(|| {
                let expr = Expression::parse(self.value)?;
                let empty = Registers::new();
                states
                    .iter()
                    .map(|s| Ok(expr.eval(s, &empty, 0)? != 0))
                    .collect()
            })
            .as_ref()
            .map(Vec::as_slice)
            .map_err(Clone::clone)
    }
}
struct Rule<'a> {
    raw: &'a Value,
    reads: Set<String>,
    guard: Guard<'a>,
}
fn guard_json(g: &Guard<'_>) -> Vec<Value> {
    g.iter()
        .map(|(b, p)| json!({"basis":b,"polarity":p}))
        .collect()
}
struct Domain<'a> {
    predicates: Map<&'a str, Predicate<'a>>,
    states: Vec<Registers>,
}
impl Domain<'_> {
    fn predicate(&self, b: &str) -> Result<&Predicate<'_>> {
        self.predicates
            .get(b)
            .ok_or_else(|| format!("missing predicate {b}"))
    }
    fn selected(&self, guard: &Guard<'_>) -> Result<Set<usize>> {
        let mut selected: Set<_> = (0..self.states.len()).collect();
        for &(b, pol) in guard {
            let values = self.predicate(b)?.values(&self.states)?;
            selected.retain(|&i| values[i] == pol);
        }
        Ok(selected)
    }
}

struct Pair<'a> {
    names: [&'a str; 2],
    rules: [&'a Rule<'a>; 2],
    width: i64,
    reset: &'a Value,
}
impl Pair<'_> {
    fn hits(&self, reads: &Set<String>) -> Vec<&str> {
        self.names
            .iter()
            .copied()
            .filter(|n| reads.contains(*n))
            .collect()
    }
    fn analyze(
        &self,
        ir: &Value,
        rules: &[Rule<'_>],
        domain: &Domain<'_>,
    ) -> Result<Option<Value>> {
        let [a, b] = self.rules;
        if a.raw["event_class"] != b.raw["event_class"] || a.raw["outcome"] != b.raw["outcome"] {
            return Ok(None);
        }
        let common: Guard = a.guard.intersection(&b.guard).copied().collect();
        let diff = [&a.guard, &b.guard].map(|g| g.difference(&common).copied().collect::<Guard>());
        for g in &diff {
            for (basis, _) in g {
                if !domain.predicate(basis)?.tracked {
                    return Ok(None);
                }
            }
        }
        let enabled = [domain.selected(&diff[0])?, domain.selected(&diff[1])?];
        if enabled.iter().any(Set::is_empty) || !enabled[0].is_disjoint(&enabled[1]) {
            return Ok(None);
        }
        let mut pred_reads = Vec::new();
        let mut pred_bank = Map::new();
        for row in array(&ir["predicate_basis"])? {
            let n = name(&row["id"])?;
            let hits = self.hits(&domain.predicate(n)?.reads);
            if !hits.is_empty() {
                pred_reads.push(json!({"predicate":n,"reads":hits}));
            }
            if let [r] = hits.as_slice() {
                pred_bank.insert(n, *r);
            }
        }
        let mut outcome_reads = Vec::new();
        let mut live = [Set::new(), Set::new()];
        for rule in rules {
            let hits = self.hits(&rule.reads);
            if !hits.is_empty() {
                outcome_reads.push(json!({"rule_id":rule.raw["rule_id"],"target":rule.raw["target"],"event_class":rule.raw["event_class"],"reads":hits,"enable":items(&rule.raw["enable"])}));
            }
            if !truthy(&rule.raw["materialize"]) {
                continue;
            }
            let mut used: Set<_> = hits.into_iter().collect();
            used.extend(
                rule.guard
                    .iter()
                    .filter_map(|(b, _)| pred_bank.get(b).copied()),
            );
            if used.is_empty() {
                continue;
            }
            let mut relevant = Guard::new();
            for &(n, p) in &rule.guard {
                let pred = domain.predicate(n)?;
                if pred.tracked && self.hits(&pred.reads).is_empty() {
                    relevant.insert((n, p));
                }
            }
            let possible = domain.selected(&relevant)?;
            for (i, n) in self.names.iter().enumerate() {
                if used.contains(n) {
                    live[i].extend(&possible)
                }
            }
        }
        Ok(Some(
            json!({"registers":self.names,"width":self.width,"reset":self.reset,"event_class":a.raw["event_class"],"outcome":a.raw["outcome"],
            "rules":[a.raw["rule_id"],b.raw["rule_id"]],"write_enabled_states":[enabled[0].len(),enabled[1].len()],"write_overlap_states":0,
            "common_guard_literals":guard_json(&common),"differing_guard_literals":[guard_json(&diff[0]),guard_json(&diff[1])],
            "predicate_reads":pred_reads,"outcome_reads":outcome_reads,"read_live_states":[live[0].len(),live[1].len()],
            "read_live_overlap_states":live[0].intersection(&live[1]).count(),
            "read_live_within_write_selector":live[0].is_subset(&enabled[0]) && live[1].is_subset(&enabled[1]),"saved_bits":self.width}),
        ))
    }
}
fn analyze(ir: &Value, raw: &Value) -> Result<(Value, String)> {
    let tracked = names(&raw["tracked_registers"])?;
    let basis: Registers = tracked.iter().map(|s| (s.clone(), 0)).collect();
    let mut states = Vec::new();
    for r in array(&raw["state_tuples"])? {
        let nums = ints(r)?;
        if nums.len() != tracked.len() {
            return Err("wrong joint-control tuple width".into());
        }
        states.push(tracked.iter().cloned().zip(nums).collect());
    }
    let mut predicates = Map::new();
    for r in array(&ir["predicate_basis"])? {
        let value = &r["expression"];
        let mut reads = Set::new();
        refs(value, &mut reads);
        predicates.insert(
            name(&r["id"])?,
            Predicate {
                value,
                reads,
                tracked: !has_source(&substitute(value, &basis)),
                column: OnceCell::new(),
            },
        );
    }
    let domain = Domain { states, predicates };
    let mut rules = Vec::new();
    let mut writes: Map<_, Vec<usize>> = Map::new();
    for r in array(&ir["update_rules"])? {
        let mut reads = Set::new();
        refs(&r["outcome"], &mut reads);
        let guard = items(&r["enable"])
            .iter()
            .map(|g| Ok((name(&g["basis"])?, truthy(&g["polarity"]))))
            .collect::<Result<_>>()?;
        if truthy(&r["materialize"]) {
            writes
                .entry(name(&r["target"])?)
                .or_default()
                .push(rules.len());
        }
        rules.push(Rule {
            raw: r,
            reads,
            guard,
        });
    }
    let startup = array(&ir["startup"]["register_values"])?
        .iter()
        .map(|r| Ok((name(&r["register"])?, &r["value"])))
        .collect::<Result<Map<_, _>>>()?;
    let arch = array(&ir["architectural_registers"])?
        .iter()
        .filter(|r| r["kind"] == "PHYSICAL")
        .map(|r| Ok((name(&r["id"])?, int(&r["width"])?)))
        .collect::<Result<Map<_, _>>>()?;
    let ready: Vec<_> = arch
        .into_iter()
        .filter_map(|(n, w)| {
            let [idx] = writes.get(n)?.as_slice() else {
                return None;
            };
            Some((n, w, &rules[*idx], startup.get(n).copied()))
        })
        .collect();
    let mut candidates = Vec::new();
    for (i, &(a, w, ra, reset)) in ready.iter().enumerate() {
        for &(b, width, rb, start) in &ready[i + 1..] {
            if width != w || start != reset {
                continue;
            }
            let pair = Pair {
                names: [a, b],
                rules: [ra, rb],
                width: w,
                reset: reset.ok_or_else(|| format!("missing startup value for {a}"))?,
            };
            if let Some(candidate) = pair.analyze(ir, &rules, &domain)? {
                candidates.push(candidate);
            }
        }
    }
    candidates.sort_by_key(|c| {
        (
            std::cmp::Reverse(c["width"].as_i64()),
            items(&c["predicate_reads"]).len() + items(&c["outcome_reads"]).len(),
        )
    });
    let n = domain.states.len();
    let empty = candidates.is_empty();
    let result = json!({"version":"history-coalescing-analysis-v1","proof_model":raw.get("proof_model").cloned().unwrap_or_else(||"proof-backed joint-control domain".into()),
        "tracked_states":n,"recommended":candidates.first(),"n_a":empty,"n_a_reason":empty.then_some("no proof-backed history pair"),"candidates":candidates});
    let mut text = format!(
        "BIO2RTL HISTORY / PING-PONG STORAGE COALESCING ANALYSIS\n{}\nproof-backed joint states : {n}\ncandidates                 : {}\n",
        "=".repeat(104),
        candidates.len()
    );
    for (i, c) in candidates.iter().take(12).enumerate() {
        let r = names(&c["registers"])?;
        let w = int(&c["width"])?;
        writeln!(text,"\n[{i}] {} + {} : {} -> {w} bits\n    event/outcome         : {} / identical\n    write-enabled states  : {}\n    write-overlap states  : 0\n    predicate read sites  : {}\n    outcome read sites    : {}\n    read-live states      : {}\n    read-live overlap     : {}\n    live within selector  : {}",
            r[0],r[1],w*2,name(&c["event_class"])?,repr(&c["write_enabled_states"]),items(&c["predicate_reads"]).len(),items(&c["outcome_reads"]).len(),repr(&c["read_live_states"]),c["read_live_overlap_states"],repr(&c["read_live_within_write_selector"])).unwrap();
    }
    writeln!(
        text,
        "\n{}\nRESULT: PASS",
        if empty {
            "OPTIONAL RESULT: N/A"
        } else {
            "RESULT: CANDIDATE FOUND"
        }
    )
    .unwrap();
    Ok((result, text))
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let (v, s) = analyze(&read_json(&a.ir)?, &read_json(&a.domain)?)?;
    write_json(&a.output_json, &v)?;
    write_text(&a.report, &s)?;
    Ok(s)
}
