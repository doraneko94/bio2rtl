//! Recover a conservative joint control-state domain from a complete event relation.
pub(crate) mod closure;
use crate::event_expr::{Expression, Registers};
use crate::event_relation::{Transition, transitions, write_json, write_text};
use crate::semantic_json::{array, int, ints, name};
use crate::xschem::read_json;
use clap::Parser;
use num_bigint::BigUint;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set, HashSet};
use std::{ffi::OsString, path::PathBuf};

type Result<T> = std::result::Result<T, String>;
type Domains = Map<String, Vec<i64>>;
const STATE_LIMIT: usize = 32768;
const ENUMERATION_LIMIT: usize = 4096;
const CONTEXT_LIMIT: usize = 3;

#[derive(Default)]
struct Sources {
    registers: Set<String>,
    external: bool,
}
impl Sources {
    fn read(expr: &Value) -> Result<Self> {
        let mut sources = Self::default();
        sources.collect(expr, false)?;
        Ok(sources)
    }
    fn collect(&mut self, expr: &Value, predicate_support: bool) -> Result<()> {
        match expr {
            Value::Array(items) => match items.first().and_then(Value::as_str) {
                Some("REG") => {
                    self.registers.insert(name(&expr[1])?.to_owned());
                }
                Some("GPIO_INPUT" | "SCHED_REG") => self.external = true,
                Some("OP") if predicate_support && expr[1] == "AND" => {
                    let args = array(&expr[2])?;
                    // The guard minimizer treats a constant zero GPIO mask as
                    // independent of GPIO when choosing truth-table variables.
                    if let [a, b] = args
                        && ((a[0] == "GPIO_INPUT" && b[0] == "CONST" && int(&b[1])? as u32 == 0)
                            || (b[0] == "GPIO_INPUT" && a[0] == "CONST" && int(&a[1])? as u32 == 0))
                    {
                        return Ok(());
                    }
                    for arg in args {
                        self.collect(arg, predicate_support)?;
                    }
                }
                _ => {
                    for item in items {
                        self.collect(item, predicate_support)?;
                    }
                }
            },
            Value::Object(fields) if !predicate_support => {
                for value in fields.values() {
                    self.collect(value, false)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

pub(crate) fn storage_rows(ir: &Value) -> Result<Map<&str, &Value>> {
    array(&ir["storage_optimization"]["register_storage"])?
        .iter()
        .map(|s| Ok((name(&s["register"])?, s)))
        .collect()
}

pub(crate) fn domains(ir: &Value, rows: &Map<&str, &Value>) -> Result<Domains> {
    let mut result = Domains::new();
    for r in array(&ir["architectural_registers"])? {
        let reg = name(&r["id"])?;
        let values = rows.get(reg).and_then(|s| {
            s.get("reachable_values_upper_bound")
                .or_else(|| s.get("reachable_values"))
        });
        let values = if let Some(v) = values.filter(|v| !v.is_null()) {
            let mut values = ints(v)?;
            values.sort_unstable();
            values.dedup();
            values
        } else {
            let width = int(&r["width"])?;
            if width > 10 {
                continue;
            }
            let width = u32::try_from(width).map_err(|_| "negative register width")?;
            (0..1i64 << width).collect()
        };
        result.insert(reg.to_owned(), values);
    }
    Ok(result)
}

fn core_registers(ir: &Value, domains: &Domains, rows: &Map<&str, &Value>) -> Result<Set<String>> {
    let mut tested = Set::new();
    let mut read_by_others = Set::new();
    for p in array(&ir["predicate_basis"])? {
        tested.extend(Sources::read(&p["expression"])?.registers);
    }
    for rule in array(&ir["update_rules"])? {
        let target = name(&rule["target"])?;
        read_by_others.extend(
            Sources::read(&rule["outcome"])?
                .registers
                .into_iter()
                .filter(|r| r != target),
        );
    }
    let mut core = Set::new();
    for r in array(&ir["architectural_registers"])? {
        let id = name(&r["id"])?;
        let (Some(row), Some(values)) = (rows.get(id), domains.get(id)) else {
            continue;
        };
        let bits = int(row.get("storage_bits").unwrap_or(&r["width"]))?;
        let classes = &row["recurrence_classes"];
        if r["kind"] != "GPIO"
            && (1..=2).contains(&bits)
            && values.len() <= 4
            && classes.get("COUNT").is_none()
            && classes.get("SHIFT").is_none()
            && tested.contains(id)
            && !read_by_others.contains(id)
        {
            core.insert(id.to_owned());
        }
    }
    Ok(core)
}

fn context_registers(
    transitions: &[Transition],
    core: &Set<String>,
    domains: &Domains,
    rows: &Map<&str, &Value>,
) -> Result<Set<String>> {
    let mut frequency = Map::<String, usize>::new();
    for tr in transitions {
        for reg in core {
            for input in Sources::read(tr.outcome(reg)?)?.registers.difference(core) {
                *frequency.entry(input.clone()).or_default() += 1;
            }
        }
    }
    let mut candidates: Vec<_> = frequency.into_iter().collect();
    candidates.sort_by(|(a, na), (b, nb)| nb.cmp(na).then(a.cmp(b)));
    let mut size: BigUint = core
        .iter()
        .map(|r| BigUint::from(domains[r].len()))
        .product();
    let mut context = Set::new();
    for (r, _) in candidates {
        let (Some(row), Some(values)) = (rows.get(r.as_str()), domains.get(&r)) else {
            continue;
        };
        let Some(bits) = row.get("storage_bits") else {
            continue;
        };
        if !(1..=2).contains(&int(bits)?) || values.len() > 4 {
            continue;
        }
        let next = &size * values.len();
        if next <= BigUint::from(STATE_LIMIT) {
            context.insert(r);
            size = next;
            if context.len() == CONTEXT_LIMIT {
                break;
            }
        }
    }
    Ok(context)
}

#[derive(Serialize)]
struct Analysis {
    source_transitions: usize,
    core_registers: Set<String>,
    context_registers: Set<String>,
    tracked_registers: Vec<String>,
    raw_domain_product: usize,
    reachable_states: usize,
    iterations: usize,
    transition_checks: usize,
    predicate_ids: Vec<String>,
    truth_patterns: Set<Vec<(String, bool)>>,
    state_tuples: Set<Vec<i64>>,
    fallback_external_updates: usize,
    notes: &'static [&'static str],
}

const NO_CLUSTER: &[&str] = &[
    "No small control-state cluster was discovered; this optional pass is N/A and uses the singleton identity domain.",
    "No state, event, GPIO bit, basic block, or protocol-specific special case was invented.",
];
const PROOF_NOTES: &[&str] = &[
    "Core registers are selected structurally from small proof-backed domains, non-counter/non-shift recurrence, predicate use, and absence of architectural datapath readers.",
    "Small registers directly read by core updates are admitted only as proof context under a bounded raw-domain product.",
    "The closure starts from reset and applies every corrected feasibility-proven transition whose tracked-register guard is satisfiable.",
    "Unknown third-state, scheduler, and GPIO guard constraints are ignored, and unknown update dependencies are existentially enumerated or widened.",
    "Therefore the joint tuple set over-approximates concrete reachable control state; impossible tuples may remain but concrete tuples cannot be excluded.",
    "No protocol name, basic-block identity, transition-ID special case, source stack name, or fixed GPIO bit number participates in clustering.",
];

fn analyze(complete: &Value, baseline: &Value) -> Result<Analysis> {
    let trs = transitions(complete)?;
    let rows = storage_rows(baseline)?;
    let domains = domains(baseline, &rows)?;
    let core = core_registers(baseline, &domains, &rows)?;
    let context = context_registers(&trs, &core, &domains, &rows)?;
    let tracked: Vec<_> = core.union(&context).cloned().collect();
    let size: BigUint = tracked
        .iter()
        .map(|r| BigUint::from(domains[r].len()))
        .product();
    if size > BigUint::from(STATE_LIMIT) {
        return Err(format!("control-state raw product {size} exceeds cap"));
    }
    let mut analysis = Analysis {
        source_transitions: trs.len(),
        core_registers: core,
        context_registers: context,
        tracked_registers: tracked,
        raw_domain_product: usize::try_from(size).map_err(|e| e.to_string())?,
        reachable_states: 1,
        iterations: 0,
        transition_checks: 0,
        predicate_ids: vec![],
        truth_patterns: Set::from([vec![]]),
        state_tuples: Set::from([vec![]]),
        fallback_external_updates: 0,
        notes: NO_CLUSTER,
    };
    if analysis.tracked_registers.is_empty() {
        return Ok(analysis);
    }
    let tracked = &analysis.tracked_registers;
    let result = closure::explore(complete, &trs, tracked, &domains)?;
    let mut seen = HashSet::new();
    let mut predicates = Map::new();
    for p in array(&complete["predicate_basis"])? {
        let expr = &p["expression"];
        if !seen.insert(expr) {
            continue;
        }
        let mut support = Sources::default();
        support.collect(expr, true)?;
        if !support.external
            && !support.registers.is_empty()
            && support
                .registers
                .iter()
                .all(|r| tracked.binary_search(r).is_ok())
        {
            predicates.insert(name(&p["id"])?.to_owned(), Expression::parse(expr)?);
        }
    }
    let mut patterns = Set::new();
    let empty = Registers::new();
    for state in &result.states {
        let regs = tracked.iter().cloned().zip(state.iter().copied()).collect();
        patterns.insert(
            predicates
                .iter()
                .map(|(id, expr)| Ok((id.clone(), expr.eval(&regs, &empty, 0)? != 0)))
                .collect::<Result<Vec<_>>>()?,
        );
    }
    analysis.predicate_ids = predicates.into_keys().collect();
    analysis.truth_patterns = patterns;
    analysis.reachable_states = result.states.len();
    analysis.state_tuples = result.states;
    analysis.iterations = result.iterations;
    analysis.transition_checks = result.checks;
    analysis.fallback_external_updates = result.external_updates;
    analysis.notes = PROOF_NOTES;
    Ok(analysis)
}

#[derive(Parser)]
struct Arguments {
    #[arg(long)]
    complete_ir: PathBuf,
    #[arg(long)]
    baseline_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    json_output: Option<PathBuf>,
}

fn register_list<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let fields: Vec<_> = names
        .map(|n| crate::event_relation::quoted_name(n))
        .collect();
    format!("[{}]", fields.join(", "))
}

pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Arguments::parse_from(args);
    let result = analyze(&read_json(&a.complete_ir)?, &read_json(&a.baseline_ir)?)?;
    let report = format!(
        concat!(
            "DEDICATED EVENT JOINT CONTROL DOMAIN ANALYSIS\n{}\n",
            "source transitions          : {}\ncore registers             : {}\ncontext registers          : {}\ntracked registers          : {}\n",
            "raw domain product         : {}\nreachable joint tuples     : {}\nfixed-point iterations     : {}\ntransition checks          : {}\n",
            "external-update fallbacks  : {}\njoint predicate ids        : {}\njoint truth patterns       : {}\n\nNotes:\n{}\n"
        ),
        "=".repeat(92),
        result.source_transitions,
        register_list(result.core_registers.iter()),
        register_list(result.context_registers.iter()),
        register_list(result.tracked_registers.iter()),
        result.raw_domain_product,
        result.reachable_states,
        result.iterations,
        result.transition_checks,
        result.fallback_external_updates,
        result.predicate_ids.len(),
        result.truth_patterns.len(),
        result
            .notes
            .iter()
            .map(|n| format!("- {n}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    write_text(&a.output, &report)?;
    if let Some(path) = a.json_output {
        write_json(&path, &json!(result))?;
    }
    Ok(report)
}
