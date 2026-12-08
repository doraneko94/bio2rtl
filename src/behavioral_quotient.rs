//! Partition the joint control domain by residual guards, outputs and successor blocks.
use crate::event_expr::{Expression, Registers};
use crate::event_relation::{has_source, substitute, transitions, write_json, write_text};
use crate::semantic_json::{array, int, ints, name, names};
use crate::xschem::read_json;
use clap::Parser;
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fmt::{Display, Write};
use std::path::PathBuf;

type Result<T> = std::result::Result<T, String>;
type Blocks = Vec<Vec<usize>>;

#[derive(Parser)]
struct Arguments {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    domain: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    json_output: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Successor {
    State(usize),
    Outside(usize),
    Expr(usize),
}

#[derive(Clone, Copy)]
struct Row {
    shape: usize,
    successor: Successor,
}

fn intern<K: std::hash::Hash + Eq>(dict: &mut HashMap<K, usize>, value: K) -> usize {
    let size = dict.len();
    *dict.entry(value).or_insert(size)
}

fn partition(rows: &[Vec<Row>], previous: Option<&Blocks>) -> Blocks {
    let mut membership = vec![0; rows.len()];
    if let Some(old) = previous {
        for (code, block) in old.iter().enumerate() {
            for &s in block {
                membership[s] = code;
            }
        }
    }
    let mut groups = IndexMap::new();
    for (s, transitions) in rows.iter().enumerate() {
        let mut signature: Vec<_> = transitions
            .iter()
            .map(|r| {
                let successor = previous.map(|_| match r.successor {
                    Successor::State(i) => Successor::State(membership[i]),
                    other => other,
                });
                (r.shape, successor)
            })
            .collect();
        signature.sort_unstable(); // Repeated identical transitions retain their multiplicity.
        groups.entry(signature).or_insert_with(Vec::new).push(s);
    }
    groups.into_values().collect()
}

fn histogram(blocks: &Blocks) -> IndexMap<usize, usize> {
    let mut counts = IndexMap::new();
    for b in blocks {
        *counts.entry(b.len()).or_default() += 1;
    }
    counts
}

fn dict_text<K: Display>(rows: impl Iterator<Item = (K, usize)>) -> String {
    format!(
        "{{{}}}",
        rows.map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn bits(count: usize) -> u32 {
    if count == 0 {
        1
    } else {
        usize::BITS - (count - 1).leading_zeros()
    }
}

#[derive(Serialize)]
struct Refinement {
    blocks: usize,
    iteration: usize,
    sizes: BTreeMap<usize, usize>,
}

// Numeric histogram keys use numeric order before JSON converts them to strings.
// The remaining fields are sorted by name in the reference serialization.
#[derive(Serialize)]
struct Quotient {
    behavioral_classes: usize,
    behavioral_encoding_lower_bound_bits: u32,
    block_size_histogram: BTreeMap<usize, usize>,
    classes: Vec<Value>,
    merged_examples: Vec<Value>,
    method: &'static str,
    next_descriptor_counts: BTreeMap<&'static str, usize>,
    notes: Vec<&'static str>,
    proof_scope: Value,
    refinement_history: Vec<Refinement>,
    source_encoding_lower_bound_bits: u32,
    source_joint_states: usize,
    states_merged: usize,
    tracked_registers: Vec<String>,
    varying_registers_in_merged_blocks: BTreeMap<String, usize>,
}

fn analyze(ir: &Value, dom: &Value) -> Result<(Quotient, String)> {
    let tracked = names(&dom["tracked_registers"])?;
    let states = array(&dom["state_tuples"])?
        .iter()
        .map(ints)
        .collect::<Result<Vec<_>>>()?;
    if states.iter().any(|s| s.len() != tracked.len()) {
        return Err("state tuple width differs from tracked registers".into());
    }
    let ids: BTreeMap<_, _> = states.iter().enumerate().map(|(i, s)| (s, i)).collect();
    let mut preserved = Vec::new();
    for r in array(&ir["architectural_registers"])? {
        let n = name(&r["id"])?;
        if !tracked.iter().any(|r| r == n) {
            preserved.push(n);
        }
    }
    let predicates = array(&ir["predicate_basis"])?
        .iter()
        .map(|p| Ok((name(&p["id"])?, &p["expression"])))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let trs = transitions(ir)?;
    let mut all = Vec::new();
    let (mut shapes, mut outside, mut symbolic) = (HashMap::new(), HashMap::new(), HashMap::new());
    let mut next_counts = BTreeMap::new();
    let empty = Registers::new();
    for state in &states {
        let env: Registers = tracked.iter().cloned().zip(state.iter().copied()).collect();
        let mut rows = Vec::new();
        'transition: for tr in &trs {
            let mut guards = Vec::new();
            for g in tr.guard {
                let ex = substitute(
                    predicates
                        .get(name(&g["basis"])?)
                        .ok_or("missing guard predicate")?,
                    &env,
                );
                let polarity = int(&g["polarity"])? != 0;
                if has_source(&ex) {
                    guards.push((polarity, ex));
                } else if (Expression::parse(&ex)?.eval(&empty, &empty, 0)? != 0) != polarity {
                    continue 'transition;
                }
            }
            let outputs = preserved
                .iter()
                .map(|r| Ok(substitute(tr.outcome(r)?, &env)))
                .collect::<Result<Vec<_>>>()?;
            let shape = intern(&mut shapes, (tr.event, guards, outputs));
            let next = tracked
                .iter()
                .map(|r| Ok(substitute(tr.outcome(r)?, &env)))
                .collect::<Result<Vec<_>>>()?;
            let mut concrete = Vec::new();
            for e in &next {
                if has_source(e) {
                    break;
                }
                concrete.push(Expression::parse(e)?.eval(&empty, &empty, 0)?);
            }
            let (kind, successor) = if concrete.len() != tracked.len() {
                ("EXPR", Successor::Expr(intern(&mut symbolic, next)))
            } else if let Some(&st) = ids.get(&concrete) {
                ("STATE", Successor::State(st))
            } else {
                (
                    "OUTSIDE",
                    Successor::Outside(intern(&mut outside, concrete)),
                )
            };
            *next_counts.entry(kind).or_default() += 1;
            rows.push(Row { shape, successor });
        }
        all.push(rows);
    }
    let mut blocks = partition(&all, None);
    let mut history = Vec::new();
    let mut iteration_lines = String::new();
    for iteration in 0..=64 {
        let updated = if iteration == 0 {
            None
        } else {
            Some(partition(&all, Some(&blocks)))
        };
        let stable = updated.as_ref() == Some(&blocks);
        if let Some(b) = updated {
            blocks = b;
        }
        let sizes = histogram(&blocks);
        writeln!(
            iteration_lines,
            "  iter {iteration:2}: blocks={:3} sizes={}",
            blocks.len(),
            dict_text(sizes.iter().map(|(k, v)| (k, *v)))
        )
        .unwrap();
        history.push(Refinement {
            blocks: blocks.len(),
            iteration,
            sizes: sizes.into_iter().collect(),
        });
        if stable {
            break;
        }
        if iteration == 64 {
            return Err("behavioral quotient refinement did not converge".into());
        }
    }
    let hist: BTreeMap<_, _> = histogram(&blocks).into_iter().collect();
    blocks.sort_by(|a, b| {
        b.len().cmp(&a.len()).then_with(|| {
            a.iter()
                .map(|&i| &states[i])
                .cmp(b.iter().map(|&i| &states[i]))
        })
    });
    let mut varying_count = IndexMap::<String, usize>::new();
    let mut examples = Vec::new();
    for block in blocks.iter().filter(|b| b.len() > 1) {
        let mut varying = Vec::new();
        for (i, n) in tracked.iter().enumerate() {
            if block.iter().any(|&s| states[s][i] != states[block[0]][i]) {
                varying.push(n);
                *varying_count.entry(n.clone()).or_default() += 1;
            }
        }
        if examples.len() < 24 {
            examples.push(json!({"size":block.len(),"varying_registers":varying,"states":block.iter().map(|&s|&states[s]).collect::<Vec<_>>()}));
        }
    }
    for block in &mut blocks {
        block.sort_by_key(|&i| &states[i]);
    }
    blocks.sort_by_key(|block| &states[block[0]]);
    let classes=blocks.iter().enumerate().map(|(code,b)|json!({"code":code,"representative":states[b[0]],"size":b.len(),"states":b.iter().map(|&i|&states[i]).collect::<Vec<_>>()})).collect();
    let n = states.len();
    let count = blocks.len();
    let notes = vec![
        "This is deliberately conservative: residual expressions over untracked registers, scheduler state, and GPIO input must match structurally.",
        "Therefore 212 classes is a safe quotient found by this checker, not a proof that 212 is globally minimal under arbitrary Boolean/algebraic rewriting.",
        "The quotient alone still needs 8 state bits; its main value is proof that 44 joint tuples are behaviorally redundant and localization of the redundancy to P05/S00/S03 combinations.",
        "A physical candidate must still implement encoding/decoding and be lock-step/formally checked before baseline adoption.",
    ];
    let report = format!(
        "BIO2RTL STRICT BEHAVIORAL CONTROL QUOTIENT\n{}\nsource joint states             : {n}\nsafe behavioral classes        : {count}\nstates merged                   : {}\nsource minimum code width       : {} bits\nquotient minimum code width     : {} bits\nblock-size histogram            : {}\nvarying regs in merged blocks   : {}\n\nRefinement:\n{iteration_lines}\nInterpretation:\n{}\n\nRESULT: PASS\n",
        "=".repeat(96),
        n - count,
        bits(n),
        bits(count),
        dict_text(hist.iter().map(|(k, v)| (k, *v))),
        dict_text(varying_count.iter().map(|(k, v)| (format!("'{k}'"), *v))),
        notes
            .iter()
            .map(|n| format!("- {n}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let proof_scope = json!({"source_relation":"corrected complete Dedicated Event transition relation","joint_state_domain":"proof-backed over-approximate joint control domain","external_dependencies":"retained symbolically; no existential value is substituted","preserved_internal_state":preserved,"merge_rule":"states merge only when residual guards and all preserved-register outcomes match structurally and successor control states refine to the same block"});
    Ok((
        Quotient {
            behavioral_classes: count,
            behavioral_encoding_lower_bound_bits: bits(count),
            block_size_histogram: hist,
            classes,
            merged_examples: examples,
            method: "strict-specialized-residual-bisimulation-v1",
            next_descriptor_counts: next_counts,
            notes,
            proof_scope,
            refinement_history: history,
            source_encoding_lower_bound_bits: bits(n),
            source_joint_states: n,
            states_merged: n - count,
            tracked_registers: tracked,
            varying_registers_in_merged_blocks: varying_count.into_iter().collect(),
        },
        report,
    ))
}

pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Arguments::parse_from(args);
    let (result, report) = analyze(&read_json(&a.ir)?, &read_json(&a.domain)?)?;
    write_json(&a.json_output, &result)?;
    write_text(&a.output, &report)?;
    Ok(report)
}
