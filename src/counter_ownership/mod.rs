//! Prove two source counters can share storage over the recovered framed event topology.
pub(crate) mod apply;
mod model;
pub(crate) mod sampled;
use crate::event_relation::{quoted_name, write_json, write_text};
use crate::semantic_frontend::hash;
use crate::xschem::read_json;
use clap::Parser;
use model::{Choice, Model, Pair};
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set, HashMap, VecDeque};
use std::ffi::OsString;
use std::fmt::Write;
use std::path::PathBuf;
type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
struct State(i64, i64, i64, bool, i64, i64, i64);
const OPS: [&str; 4] = ["seed", "dec", "inc", "clear"];
type Priority = [usize; 4];
type Choices = HashMap<(i64, i64, i64, i64, i64, String, i64, i64), Vec<Choice>>;

#[derive(Default)]
struct Reachable {
    states: Set<State>,
    edges: Set<(State, String, State)>,
    count: u64,
    read_values: [Set<i64>; 2],
    read_points: [Set<(i64, i64)>; 2],
    violation: Option<(String, State)>,
    queue_exhausted: bool,
    terminal: u64,
    seed_clear: u64,
}
impl Reachable {
    fn public(&self, p: &Pair) -> Value {
        let v: Vec<_> = self
            .violation
            .iter()
            .map(|(id, state)| json!(["READ_MISMATCH", id, state]))
            .collect();
        json!({"pass":self.violation.is_none(),"states":self.states.len(),"edges":self.count,"violations":v,
            "read_values":{&p.inc_register:&self.read_values[0],&p.dec_register:&self.read_values[1]},
            "read_points":{&p.inc_register:&self.read_points[0],&p.dec_register:&self.read_points[1]},
            "terminal_edge_occurrences":self.terminal,"seed_clear_edge_occurrences":self.seed_clear})
    }
}

#[derive(Default)]
struct Mutation {
    disable: Option<usize>,
    seed: Option<i64>,
}
fn explore(
    m: &Model,
    open: &str,
    priority: Priority,
    mutation: &Mutation,
    save: bool,
    cache: &mut Choices,
) -> Result<Reachable> {
    let mut result = Reachable::default();
    let mut q = VecDeque::from([m.reset]);
    result.states.insert(m.reset);
    let p = &m.pair;
    'search: while let Some(s) = q.pop_front() {
        for (i, (reg, v)) in [(&p.inc_register, s.4), (&p.dec_register, s.5)]
            .into_iter()
            .enumerate()
        {
            if m.reads(s.0, s.1, reg) {
                result.read_points[i].insert((s.0, s.1));
                result.read_values[i].insert(v);
                if v > p.max_value || s.6 != v {
                    result.violation = Some((reg.clone(), s));
                    break 'search;
                }
            }
        }
        for (event, np, nd) in m.framing.actions(s.1, s.2, s.3, open) {
            let key = (s.0, s.1, s.2, s.4, s.5, event.to_owned(), np, nd);
            let choices = match cache.entry(key) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(m.choices(s, event, np, nd)?)
                }
            };
            for c in choices.iter() {
                let count = match priority
                    .iter()
                    .copied()
                    .find(|&op| c.flags[op] && mutation.disable != Some(op))
                {
                    Some(0) => mutation.seed.unwrap_or(p.max_value),
                    Some(1) => (s.6 - 1).max(0),
                    Some(2) => (s.6 + 1).min(p.max_value),
                    Some(3) => 0,
                    _ => s.6,
                };
                let busy =
                    event == open || (!m.framing.data_events.iter().any(|e| e == event) && s.3);
                let next = State(c.code, np, nd, busy, c.inc, c.dec, count);
                result.count += 1;
                if save {
                    result.edges.insert((s, event.into(), next));
                }
                result.terminal += u64::from(c.terminal);
                result.seed_clear += u64::from(c.flags[0] && c.flags[3]);
                if result.states.insert(next) {
                    q.push_back(next);
                }
            }
        }
    }
    result.queue_exhausted = q.is_empty();
    Ok(result)
}

#[derive(Parser)]
pub(crate) struct Paths {
    #[arg(long)]
    pub direct_table: PathBuf,
    #[arg(long)]
    pub quotient: PathBuf,
    #[arg(long)]
    pub ir: PathBuf,
    #[arg(long)]
    pub legal_phase_product: PathBuf,
    #[arg(long)]
    pub output: PathBuf,
    #[arg(long)]
    pub report: PathBuf,
    #[arg(long)]
    pub edge_cache: Option<PathBuf>,
}
impl Paths {
    pub fn fingerprints(&self) -> Result<Value> {
        Ok(
            json!({"direct_table_sha256":hash(&self.direct_table)?,"quotient_sha256":hash(&self.quotient)?,
            "ir_sha256":hash(&self.ir)?,"legal_phase_product_sha256":hash(&self.legal_phase_product)?}),
        )
    }
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let paths = Paths::parse_from(args);
    prove(
        &paths,
        &read_json(&paths.legal_phase_product)?,
        paths.fingerprints()?,
    )
}

fn priorities() -> Vec<Priority> {
    fn permute(prefix: &mut Vec<usize>, out: &mut Vec<Priority>) {
        if prefix.len() == 4 {
            out.push(prefix.as_slice().try_into().unwrap());
            return;
        }
        for i in 0..4 {
            if !prefix.contains(&i) {
                prefix.push(i);
                permute(prefix, out);
                prefix.pop();
            }
        }
    }
    let mut out = Vec::new();
    permute(&mut Vec::new(), &mut out);
    out
}
struct Trial {
    states: usize,
    edges: u64,
    model: usize,
    open: String,
    priority: Priority,
}

pub(crate) fn prove(a: &Paths, phase: &Value, inputs: Value) -> Result<String> {
    let tab: Value = read_json(&a.direct_table)?;
    let quo: Value = read_json(&a.quotient)?;
    let ir: Value = read_json(&a.ir)?;
    if phase["proof_result"] != "PASS" {
        return Err("FAIL legal phase product".into());
    }
    let pairs = model::pairs(&ir)?;
    let mut text = format!(
        "BIO2RTL GENERIC PROTOCOL-COUNTER OWNERSHIP PROOF\n{}\ncandidate pairs          : {}\n",
        "=".repeat(96),
        pairs.len()
    );
    if pairs.is_empty() {
        write_json(
            &a.output,
            &json!({"version":"protocol-counter-ownership-generic-v1","inputs":inputs,"discovered_pair":null,"base":null,"negative_selftests":{},"result":"PASS","n_a":true,
            "n_a_reason":"no structural counter pair candidate","proof_statement":"Optional counter sharing is N/A; the proof-backed legal event product is preserved unchanged."}),
        )?;
        if let Some(cache) = &a.edge_cache {
            let mut identity = phase.clone();
            identity["version"] = json!("legal-event-product-counter-identity-v1");
            identity["n_a"] = json!(true);
            if identity.get("unique_edges").is_none() {
                identity["unique_edges"] = identity.get("edges").cloned().unwrap_or(json!([]));
            }
            write_json(cache, &identity)?;
        }
        text.push_str(
            "OPTIONAL RESULT           : N/A\nidentity legal product    : PASS\nRESULT: PASS\n",
        );
        write_text(&a.report, &text)?;
        return Ok(text);
    }
    let models = pairs
        .into_iter()
        .map(|p| Model::read(p, &tab, &quo, &ir, &phase["topology"]))
        .collect::<Result<Vec<_>>>()?;
    let mut trials = Vec::new();
    let priorities = priorities();
    for (index, m) in models.iter().enumerate() {
        let mut cache = HashMap::new();
        let mut events = m.framing.data_events.clone();
        events.sort();
        for open in events {
            for &priority in &priorities {
                let r = explore(m, &open, priority, &Mutation::default(), false, &mut cache)?;
                if r.violation.is_none()
                    && r.read_values
                        .iter()
                        .all(|vs| vs.iter().copied().eq(0..=m.pair.max_value))
                {
                    trials.push(Trial {
                        states: r.states.len(),
                        edges: r.count,
                        model: index,
                        open: open.clone(),
                        priority,
                    });
                }
            }
        }
    }
    let key = |t: &Trial| {
        let p = &models[t.model].pair;
        (
            t.states,
            t.edges,
            p.inc_register.clone(),
            p.dec_register.clone(),
            t.open.clone(),
            t.priority.map(|op| OPS[op]),
        )
    };
    trials.sort_by_cached_key(key);
    let best = trials
        .first()
        .ok_or("FAIL no counter ownership policy passes non-vacuous read-domain proof")?;
    let m = &models[best.model];
    let p = &m.pair;
    let mut choices = HashMap::new();
    let base = explore(
        m,
        &best.open,
        best.priority,
        &Mutation::default(),
        true,
        &mut choices,
    )?;
    let close = m
        .framing
        .data_events
        .iter()
        .find(|e| **e != best.open)
        .ok_or("expected distinct data events")?;
    let passing:Vec<_>=trials.iter().map(|t|{
        let p=&models[t.model].pair;
        json!({"inc_register":p.inc_register,"dec_register":p.dec_register,"frame_open_event":t.open,"priority":t.priority.map(|i|OPS[i]),"states":t.states,"edges":t.edges})
    }).collect();
    let priority = best.priority.map(|i| OPS[i]);
    let repr = priority.map(quoted_name).join(", ");
    writeln!(text,"passing policies         : {}\ndiscovered pair          : {}({}) + {}({})\nframe open / close       : {} / {close}\npriority                 : [{repr}]\nbase states/edges        : {}/{}",
        trials.len(),p.inc_register,p.inc_width,p.dec_register,p.counter_width,best.open,base.states.len(),base.count).unwrap();
    for (i, id) in [&p.inc_register, &p.dec_register].into_iter().enumerate() {
        writeln!(
            text,
            "read values {id:>8} : {:?}",
            base.read_values[i].iter().collect::<Vec<_>>()
        )
        .unwrap();
    }
    let mut mutations = Map::new();
    let mut swapped = best.priority;
    swapped.swap(0, 3);
    let mut rejected = true;
    for (label, priority, disable, seed) in [
        ("disable_inc", best.priority, Some(2), None),
        ("disable_dec", best.priority, Some(1), None),
        (
            "wrong_seed",
            best.priority,
            None,
            Some((p.max_value - 1).max(0)),
        ),
        ("priority_mutation", swapped, None, None),
    ] {
        let r = explore(
            m,
            &best.open,
            priority,
            &Mutation { disable, seed },
            false,
            &mut choices,
        )?;
        let negative = if let Some((rid, State(c, ph, d, b, i, v, n))) = &r.violation {
            format!(
                "True violation=[('READ_MISMATCH', {}, ({c}, {ph}, {d}, {}, {i}, {v}, {n}))]",
                quoted_name(rid),
                if *b { "True" } else { "False" }
            )
        } else {
            rejected = false;
            "False violation=[]".to_owned()
        };
        writeln!(text, "negative {label:18}: rejected={negative}").unwrap();
        mutations.insert(label, r.public(p));
    }
    let result = if rejected { "PASS" } else { "FAIL" };
    write_json(
        &a.output,
        &json!({"version":"protocol-counter-ownership-generic-v1","inputs":inputs,"discovered_pair":p,
        "frame_open_event":best.open,"frame_close_event":close,"priority":priority,"passing_policy_count":trials.len(),"passing_policies":passing,
        "base":base.public(p),"negative_selftests":mutations,"result":result,
        "proof_statement":"Register identities, framing event role, and shared-counter priority are discovered from current semantic IR plus the recovered qualified-edge legal product; equality is required only at phase-completion guard read points derived from legal-product topology, with full 0..max read-domain coverage."}),
    )?;
    if let Some(path) = &a.edge_cache {
        let tuple = [
            "class",
            "phase",
            "data",
            "busy",
            &p.inc_register,
            &p.dec_register,
            "shared_counter",
        ];
        let columns: Vec<_> = tuple
            .iter()
            .map(|s| s.to_string())
            .chain(std::iter::once("event".into()))
            .chain(tuple.iter().map(|s| format!("next_{s}")))
            .collect();
        let edges: Vec<_> = base
            .edges
            .iter()
            .map(|(a, e, b)| {
                json!([
                    a.0, a.1, a.2, a.3, a.4, a.5, a.6, e, b.0, b.1, b.2, b.3, b.4, b.5, b.6
                ])
            })
            .collect();
        write_json(
            path,
            &json!({"version":"legal-qualified-edge-counter-product-v2","proof_result":result,
            "proof_model":"GENERIC_STRUCTURAL_COUNTER_OWNERSHIP_OVER_RECOVERED_PHASE_TOPOLOGY","topology":phase["topology"],
            "state_tuple":tuple,"states":base.states,"edge_tuple":columns,"unique_edges":edges,"raw_edge_count":base.count}),
        )?;
    }
    writeln!(text, "RESULT: {result}").unwrap();
    write_text(&a.report, &text)?;
    if !rejected {
        return Err(text);
    }
    Ok(text)
}
