//! Build the reachable product of recovered event detectors and control classes.
mod detector_free;
mod scheduler;
mod schema;
use crate::event_relation::{write_json, write_text};
use crate::file_hash::sha256;
use crate::semantic_json::{array, int, items, name};
use crate::xschem::read_json;
use clap::Parser;
pub(crate) use schema::{EdgeSchema, Query, inspect};
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set, VecDeque};
use std::{ffi::OsString, path::PathBuf};

type Result<T> = std::result::Result<T, String>;
type State = Vec<i64>;
type Edge = (Vec<i64>, String, State);

#[derive(Default)]
struct Graph {
    states: Set<State>,
    pending: VecDeque<State>,
    edges: Set<Edge>,
    counts: Map<String, usize>,
}

impl Graph {
    fn walk(start: State, mut step: impl FnMut(&State, &mut Graph) -> Result<()>) -> Result<Self> {
        let mut graph = Self::default();
        graph.states.insert(start.clone());
        graph.pending.push_back(start);
        while let Some(state) = graph.pending.pop_front() {
            step(&state, &mut graph)?;
        }
        Ok(graph)
    }

    fn edge(&mut self, inputs: &[i64], event: &str, next: State) {
        *self.counts.entry(event.into()).or_default() += 1;
        if self.states.insert(next.clone()) {
            self.pending.push_back(next.clone());
        }
        self.edges.insert((inputs.to_vec(), event.to_owned(), next));
    }

    fn classes(&self) -> usize {
        self.states.iter().map(|s| s[0]).collect::<Set<_>>().len()
    }

    fn raw(&self) -> usize {
        self.counts.values().sum()
    }

    fn counts_text(&self) -> String {
        let terms: Vec<_> = self
            .counts
            .iter()
            .map(|(name, n)| format!("{}: {n}", crate::event_relation::quoted_name(name)))
            .collect();
        format!("{{{}}}", terms.join(", "))
    }
}

struct Product {
    graph: Graph,
    version: &'static str,
    model: &'static str,
    topology: Value,
    assumptions: &'static [&'static str],
    state_tuple: Vec<String>,
    edge_tuple: Vec<String>,
    unique_event_counts: bool,
    report: String,
}

impl Product {
    fn json(&self, inputs: Value) -> Value {
        let graph = &self.graph;
        let edges: Vec<Vec<Value>> = graph
            .edges
            .iter()
            .map(|(pre, event, post)| {
                pre.iter()
                    .map(|v| json!(v))
                    .chain(std::iter::once(json!(event)))
                    .chain(post.iter().map(|v| json!(v)))
                    .collect()
            })
            .collect();
        let counts = if self.unique_event_counts {
            json!({"EVENT_FREE":edges.len()})
        } else {
            json!(graph.counts)
        };
        json!({"version":self.version,"proof_model":self.model,"inputs":inputs,"topology":self.topology,
               "assumptions":self.assumptions,"state_tuple":self.state_tuple,"edge_tuple":self.edge_tuple,
               "states":graph.states,"edges":edges,"raw_edge_count":graph.raw(),"unique_edge_count":edges.len(),
               "by_event":counts,"reachable_classes":graph.classes(),"proof_result":"PASS"})
    }
}

fn event_columns(names: &[String]) -> Vec<String> {
    names
        .iter()
        .cloned()
        .chain(std::iter::once("event".into()))
        .chain(names.iter().map(|s| format!("next_{s}")))
        .collect()
}

struct Table<'a> {
    reset: i64,
    rows: Map<i64, &'a Value>,
}
impl<'a> Table<'a> {
    fn read(tab: &'a Value, detector_free: bool) -> Result<Self> {
        let reset = if detector_free && tab.get("reset_code").is_none() {
            0
        } else {
            int(&tab["reset_code"])?
        };
        let mut rows = Map::new();
        match tab.get("rows") {
            Some(v) => {
                for (k, v) in v.as_object().ok_or("expected class rows")? {
                    rows.insert(k.parse().map_err(|_| format!("invalid class code {k}"))?, v);
                }
            }
            None if detector_free => {}
            None => return Err("missing class rows".into()),
        }
        Ok(Self { reset, rows })
    }
    fn event(&self, code: i64, event: &str) -> Option<&Value> {
        self.rows.get(&code)?.get(event)
    }
    fn successors(&self, code: i64, event: &str) -> Result<Set<i64>> {
        let mut out = Set::new();
        for row in self.event(code, event).map(items).unwrap_or(&[]) {
            for choice in items(&row["next_map"]) {
                out.insert(int(&choice["code"])?);
            }
        }
        if out.is_empty() {
            out.insert(code);
        }
        Ok(out)
    }
}

#[derive(Parser)]
struct Arguments {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    direct_table: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Arguments::parse_from(args);
    let ir: Value = read_json(&a.ir)?;
    let direct: Value = read_json(&a.direct_table)?;
    let sources = items(&ir["scheduler_owned_sources"]);
    let detectors = items(&ir["scheduler_detectors"]);
    let phases: Vec<_> = sources
        .iter()
        .filter(|s| s["maintenance"] == "EVENT_PHASE_AUTOMATON")
        .collect();
    let history: Vec<_> = sources
        .iter()
        .filter(|s| s["maintenance"] == "CAPTURE_GPIO_INPUT")
        .collect();
    let free = phases.is_empty() && history.is_empty() && detectors.is_empty();
    let table = Table::read(&direct, free)?;
    let product = if free {
        detector_free::build(&table)?
    } else if phases.is_empty() && !history.is_empty() {
        scheduler::history(history, detectors, &table)?
    } else if let ([phase], [data]) = (phases.as_slice(), history.as_slice()) {
        scheduler::qualified(phase, data, detectors, &table)?
    } else {
        return Err(format!(
            "UNSUPPORTED detector topology: phase_sources={} history_sources={}",
            phases.len(),
            history.len()
        ));
    };
    let digest = |p: &PathBuf| sha256(p).map_err(|e| format!("{}: {e}", p.display()));
    write_json(
        &a.output,
        &product.json(
            json!({"ir_sha256":digest(&a.ir)?,"direct_table_sha256":digest(&a.direct_table)?}),
        ),
    )?;
    write_text(&a.report, &product.report)?;
    Ok(product.report)
}
