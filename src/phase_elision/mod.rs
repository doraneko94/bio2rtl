//! Prove and apply replacement predicates in legal phase-local consumer contexts.
pub(crate) mod apply;
pub(crate) mod decode;
pub(crate) mod domain;
use crate::event_expr::{Expression, Registers};
use crate::event_relation::{quoted_name, write_json};
use crate::semantic_json::{array, int, ints, items, name, names, refs, truthy};
use crate::xschem::read_json;
use clap::Parser;
use domain::Domain;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::fmt::Write;
use std::{ffi::OsString, path::PathBuf};

type Result<T> = std::result::Result<T, String>;

struct Predicate<'a> {
    id: &'a str,
    regs: Set<String>,
    local: bool,
    expr: Result<Expression>,
}

impl Predicate<'_> {
    fn test(&self, state: &Registers) -> Result<bool> {
        Ok(self
            .expr
            .as_ref()
            .map_err(Clone::clone)?
            .eval(state, &Registers::new(), 0)?
            != 0)
    }
}

fn has_input(v: &Value) -> bool {
    match v {
        Value::Array(xs) => {
            matches!(
                xs.first().and_then(Value::as_str),
                Some("GPIO_INPUT" | "SCHED_REG")
            ) || xs.iter().any(has_input)
        }
        Value::Object(d) => d.values().any(has_input),
        _ => false,
    }
}

struct Context<'a> {
    predicates: IndexMap<&'a str, Predicate<'a>>,
    uses: Map<&'a str, Vec<&'a Value>>,
    classes: Map<i64, Vec<Registers>>,
    source: &'a Map<String, Map<i64, usize>>,
}
struct Use<'a> {
    rule: &'a Value,
    parent: Vec<(&'a str, bool)>,
    points: Vec<(&'a Registers, bool)>,
    checked: usize,
}
impl<'a> Context<'a> {
    fn consumer_points(&'a self, p: &Predicate) -> Result<Vec<Use<'a>>> {
        let mut uses = Vec::new();
        for rule in self.uses.get(p.id).into_iter().flatten() {
            let mut parent = Vec::new();
            for g in items(&rule["enable"]) {
                let bid = name(&g["basis"])?;
                if bid != p.id && self.predicates.get(bid).is_none_or(|q| q.local) {
                    parent.push((bid, truthy(&g["polarity"])));
                }
            }
            let mut points = Vec::new();
            let mut checked = 0;
            for (code, weight) in self
                .source
                .get(name(&rule["event_class"])?)
                .into_iter()
                .flatten()
            {
                'state: for state in self
                    .classes
                    .get(code)
                    .ok_or_else(|| format!("missing class {code}"))?
                {
                    for (bid, pol) in &parent {
                        if self
                            .predicates
                            .get(bid)
                            .ok_or_else(|| format!("missing predicate {bid}"))?
                            .test(state)?
                            != *pol
                        {
                            continue 'state;
                        }
                    }
                    points.push((state, p.test(state)?));
                    checked += weight;
                }
            }
            uses.push(Use {
                rule,
                parent,
                points,
                checked,
            });
        }
        Ok(uses)
    }

    fn replacement(&self, p: &Predicate, removed: &str) -> Result<Option<(Value, Value)>> {
        let uses = self.consumer_points(p)?;
        let count: usize = uses.iter().map(|u| u.checked).sum();
        if count == 0 {
            return Ok(None);
        }
        // Compare each alternative over exactly the union of the original per-use
        // contexts. A survivor matches every occurrence, including repeated uses.
        let mut alternatives = Vec::new();
        let candidates = std::iter::once(None).chain(
            self.predicates
                .values()
                .filter(|q| q.id != p.id && q.local && !q.regs.contains(removed))
                .map(Some),
        );
        for other in candidates {
            let (mut same, mut inverse) = (true, true);
            for (state, target) in uses.iter().flat_map(|u| &u.points) {
                let value = match other {
                    Some(q) => q.test(state)?,
                    None => false,
                };
                same &= value == *target;
                inverse &= value != *target;
            }
            for (matches, invert) in [(same, false), (inverse, true)] {
                if matches {
                    alternatives.push((
                        other.is_some(),
                        other.map_or(0, |q| q.regs.len()),
                        other.map(|q| q.id),
                        invert,
                    ));
                }
            }
        }
        let Some(&(_, _, other, invert)) = alternatives.iter().min() else {
            return Ok(None);
        };
        let repl = json!({"kind":if other.is_some(){"PRED"}else{"CONST"},"invert":invert,"predicate":other,
            "constant":other.is_none().then_some(i64::from(invert))});
        let by_use: Vec<_> = uses
            .iter()
            .map(|u| {
                json!({"rule_id":u.rule["rule_id"],"event_class":u.rule["event_class"],
            "checked":u.checked,"mismatch":0,"tracked_parent":u.parent})
            })
            .collect();
        let proof = json!({"predicate":p.id,"status":"PASS","replacement":repl,"checked":count,"uses":by_use,"alternatives":alternatives.len()});
        Ok(Some((repl, proof)))
    }
}

fn python_value(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => quoted_name(s),
        v => v.to_string(),
    }
}

fn analysis_replacement_text(r: &Value) -> String {
    let fields = ["kind", "invert", "predicate", "constant"]
        .map(|key| format!("{}: {}", quoted_name(key), python_value(&r[key])));
    format!("{{{}}}", fields.join(", "))
}

#[derive(Parser)]
struct AnalysisArgs {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    quotient: PathBuf,
    #[arg(long)]
    legal_product: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = AnalysisArgs::parse_from(args);
    let ir = read_json(&a.ir)?;
    let quotient = read_json(&a.quotient)?;
    let domain = Domain::external(&read_json(&a.legal_product)?)?;
    analyze(&ir, &quotient, &domain, &a.output)
}

#[derive(Parser)]
struct SampledArgs {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    quotient: PathBuf,
    #[arg(long)]
    direct_table: PathBuf,
    #[arg(long)]
    output: PathBuf,
}

pub(crate) fn sampled(args: &[OsString]) -> Result<String> {
    let a = SampledArgs::parse_from(args);
    let ir = read_json(&a.ir)?;
    let quotient: Value = read_json(&a.quotient)?;
    let table: Value = read_json(&a.direct_table)?;
    if int(&table["classes"])?
        != array(&quotient["classes"])?
            .iter()
            .map(|r| int(&r["code"]))
            .collect::<Result<Set<_>>>()?
            .len() as i64
    {
        return Err("direct table class count disagrees with quotient".into());
    }
    analyze(&ir, &quotient, &Domain::sampled(&table)?, &a.output)
}

fn analyze(
    ir: &Value,
    quotient: &Value,
    domain: &Domain,
    output: &std::path::Path,
) -> Result<String> {
    let tracked = names(&quotient["tracked_registers"])?;
    let mut context = Context {
        predicates: IndexMap::new(),
        uses: Map::new(),
        classes: Map::new(),
        source: &domain.sources,
    };
    for p in array(&ir["predicate_basis"])? {
        let id = name(&p["id"])?;
        let expr = &p["expression"];
        let mut regs = Set::new();
        refs(expr, &mut regs);
        let local = regs.iter().all(|r| tracked.contains(r)) && !has_input(expr);
        context.predicates.insert(
            id,
            Predicate {
                id,
                regs,
                local,
                expr: Expression::parse(expr),
            },
        );
    }
    for c in array(&quotient["classes"])? {
        let states = array(&c["states"])?
            .iter()
            .map(|s| {
                let values = ints(s)?;
                if values.len() < tracked.len() {
                    return Err("quotient state is narrower than tracked registers".into());
                }
                Ok(tracked.iter().cloned().zip(values).collect())
            })
            .collect::<Result<Vec<_>>>()?;
        context.classes.insert(int(&c["code"])?, states);
    }
    let mut read_by_others = Set::new();
    for rule in array(&ir["update_rules"])? {
        let mut reads = Set::new();
        refs(&rule["outcome"], &mut reads);
        read_by_others.extend(reads.into_iter().filter(|r| rule["target"] != *r));
        if truthy(&rule["materialize"]) {
            for g in items(&rule["enable"]) {
                context
                    .uses
                    .entry(name(&g["basis"])?)
                    .or_default()
                    .push(rule);
            }
        }
    }
    let arch = array(&ir["architectural_registers"])?
        .iter()
        .map(|r| Ok((name(&r["id"])?, r)))
        .collect::<Result<Map<_, _>>>()?;
    let mut candidates = Vec::new();
    let (label, version, notes) = if domain.version.is_some() {
        (
            "states",
            "phase-local-state-elision-v2-external-legal-product",
            [
                "Legal event contexts are consumed from a separately proofed product artifact; event names are not encoded by this analyzer.",
                "Non-tracked parent guards are dropped, conservatively widening proof context.",
            ],
        )
    } else {
        (
            "triples",
            "phase-local-state-elision-v1",
            [
                "Consumer-context proof uses legal sampled-I2C phase/SDA product over the freshly generated behavioral direct-FSM.",
                "Non-tracked parent guards are dropped, which broadens the proof context conservatively.",
            ],
        )
    };
    let mut report = format!(
        "legal {label} {} classes {} edges {}\n",
        domain.states, domain.classes, domain.edges
    );
    for reg in &tracked {
        if !arch
            .get(reg.as_str())
            .is_some_and(|r| int(&r["width"]) == Ok(1))
            || read_by_others.contains(reg)
        {
            continue;
        }
        let mut complete = true;
        let mut replacements = IndexMap::new();
        let mut proof = Vec::new();
        for p in context
            .predicates
            .values()
            .filter(|p| p.regs.contains(reg) && context.uses.contains_key(p.id))
        {
            let Some((repl, row)) = context.replacement(p, reg)? else {
                complete = false;
                continue;
            };
            replacements.insert(p.id, repl);
            proof.push(row);
        }
        if !complete || replacements.is_empty() {
            continue;
        }
        let repr = replacements
            .iter()
            .map(|(id, r)| format!("{}: {}", quoted_name(id), analysis_replacement_text(r)))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(report, "CANDIDATE {reg} {{{repr}}}").unwrap();
        for row in &proof {
            writeln!(
                report,
                "  {} PASS {}",
                name(&row["predicate"])?,
                row["checked"]
            )
            .unwrap();
        }
        candidates.push(json!({"register":reg,"predicate_replacements":replacements,"proof":proof,"outcome_readers":[]}));
    }
    write_json(
        output,
        &json!({"version":version,"legal_product":domain.summary(),"tracked_registers":tracked,"candidates":candidates,"notes":[notes[0],notes[1],
            "A candidate is emitted only when every materialized predicate consumer has a zero-mismatch replacement and the register has no non-self outcome readers."]}),
    )?;
    Ok(report)
}
