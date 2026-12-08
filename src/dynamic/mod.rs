//! Verify optional counter sharing, observation capture and output-enable refinements.
mod counter;
mod output_enable;
mod snapshot;

use crate::file_hash::sha256;
use crate::xschem::{read_json, write_file};
use serde_json::{Value, json};
use std::cell::OnceCell;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::path::Path;

type Check<T> = Result<T, String>;

use crate::semantic_json::{array, int, ints, items, name, names, refs};
fn exactly_one<T>(mut it: impl Iterator<Item = T>, what: &str) -> Check<T> {
    let first = it.next().ok_or_else(|| format!("missing {what}"))?;
    if it.next().is_some() {
        return Err(format!("ambiguous {what}"));
    }
    Ok(first)
}
fn py_list(it: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", it.into_iter().collect::<Vec<_>>().join(", "))
}
fn quoted(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    format!(
        "{q}{}{q}",
        s.replace('\\', "\\\\").replace(q, &format!("\\{q}"))
    )
}

struct Files<'a> {
    build: &'a Path,
    out: &'a Path,
    digests: &'a Map<&'static str, String>,
}
impl Files<'_> {
    fn digest(&self, n: &str) -> Check<&str> {
        self.digests
            .get(n)
            .map(String::as_str)
            .ok_or_else(|| format!("missing digest for {n}"))
    }
    fn save(&self, n: &str, v: &Value) -> Check<()> {
        write_file(
            &self.out.join(n),
            &(serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n"),
        )
    }
    fn report(&self, v: Value) -> Check<String> {
        let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
        write_file(
            &self
                .build
                .join("stage7_generic_dynamic_certificate_report.json"),
            &text,
        )?;
        Ok(text)
    }
    fn inapplicable(&self, stage: &str, why: &str, optional: bool) -> Check<String> {
        if !optional {
            return Err(why.into());
        }
        let files = [
            ("shared_counter", "shared_counter"),
            (
                "shared_counter_index_projection",
                "shared_counter_index_projection",
            ),
            ("shared_counter_sync_exit", "shared_counter_sync_exit"),
            (
                "shared_counter_terminal_hold",
                "shared_counter_terminal_hold",
            ),
            ("observation_snapshot", "observation_snapshot"),
            ("oe_recurrence", "open_drain_oe_recurrence"),
        ];
        let start = match stage {
            "shared" => 0,
            "snapshot" => 4,
            _ => 5,
        };
        for (file, kind) in &files[start..] {
            self.save(&format!("{file}.json"),&json!({"version":"bio2rtl-stage7-dynamic-na-v1","status":"N_A","kind":kind,"reason":why,"hardcoded_semantic_register_names":false,"proof_scope":"OPTIONAL DYNAMIC REFINEMENT NOT STRUCTURALLY APPLICABLE; CONSERVATIVE NATURAL ARCHITECTURE REQUIRED"}))?;
        }
        self.report(json!({"version":"bio2rtl-stage7-generic-dynamic-certificates-v1","status":"PASS","dynamic_status":"N_A","stopped_at":stage,"reason":why,"hardcoded_semantic_register_names":false}))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    class: i64,
    phase: char,
    data: i64,
    busy: bool,
    inc: i64,
    dec: i64,
}
impl State {
    fn point(self) -> (i64, char) {
        (self.class, self.phase)
    }
}
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
struct Edge {
    from: State,
    event: String,
    to: State,
}
type Representatives = Map<i64, Map<String, i64>>;
struct Graph {
    inc: String,
    dec: String,
    width: i64,
    max: i64,
    edges: Set<Edge>,
    adjacency: Map<State, Set<(String, State)>>,
    provenance: Map<State, Set<(String, State, Set<String>)>>,
    missing_transition_id: bool,
    reads: Map<String, Set<(i64, char)>>,
    representatives: Representatives,
    controls: Map<i64, usize>,
    reset: i64,
    falls: Set<(i64, String, i64)>,
}
enum Discovery {
    Applicable(Box<Graph>),
    Absent(String),
}

fn graph(
    phase: &Value,
    quotient: &Value,
    legal: &Value,
    table: &Value,
    control: &Value,
) -> Check<Discovery> {
    if legal["proof_result"] != "PASS" {
        return Err("legal product proof is not PASS".into());
    }
    let storage = array(&phase["storage_optimization"]["register_storage"])?;
    let mut counts = Vec::new();
    for r in storage {
        let bits = r.get("storage_bits").map(int).transpose()?.unwrap_or(0);
        if bits > 0
            && r["recurrence_classes"]
                .get("COUNT")
                .map(int)
                .transpose()?
                .unwrap_or(0)
                > 0
        {
            counts.push((name(&r["register"])?.to_owned(), bits));
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut reads: Map<_, Set<_>> = counts
        .iter()
        .map(|(r, _)| (r.clone(), Set::new()))
        .collect();
    let cols: Map<_, _> = names(&legal["edge_tuple"])?
        .into_iter()
        .enumerate()
        .map(|(i, n)| (n, i))
        .collect();
    let column = |n: &str| {
        cols.get(n)
            .copied()
            .ok_or_else(|| format!("legal product has no {n} field"))
    };
    let normalize = |v: &Value| -> Check<char> {
        match v.as_str() {
            Some("H") => return Ok('H'),
            Some("L") => return Ok('L'),
            _ => {}
        }
        let key = int(v)
            .map(|k| k.to_string())
            .or_else(|_| name(v).map(str::to_owned))?;
        match legal["topology"]["phase_events"][&key].as_str() {
            Some("PHEVT_RISE") => Ok('L'),
            Some("PHEVT_FALL") => Ok('H'),
            _ => Err(format!("unclassified legal-product phase {v}")),
        }
    };
    let mut matched = Vec::new();
    let mut missing_transition_id = false;
    for e in array(&legal["unique_edges"])? {
        let c = int(&e[column("class")?])?;
        let nc = int(&e[column("next_class")?])?;
        let event = name(&e[column("event")?])?;
        let mut tids = Set::new();
        let mut guard = Set::new();
        for row in items(&table["rows"][c.to_string()][event]) {
            if !items(&row["next_map"])
                .iter()
                .map(|n| int(&n["code"]))
                .collect::<Check<Vec<_>>>()?
                .contains(&nc)
            {
                continue;
            }
            if let Some(t) = row.get("transition_id") {
                tids.insert(
                    t.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| t.to_string()),
                );
            } else {
                missing_transition_id = true;
            }
            for g in items(&row["guard"]) {
                refs(&g["expression"], &mut guard);
            }
        }
        for r in guard {
            if let Some(s) = reads.get_mut(&r) {
                s.insert((c, normalize(&e[column("phase")?])?));
            }
        }
        matched.push((e, event, tids));
    }
    let mut pairs = Vec::new();
    for (i, iw) in &counts {
        for (d, dw) in &counts {
            if i != d && *iw == dw + 1 && !reads[i].is_empty() && !reads[d].is_empty() {
                pairs.push((i.clone(), d.clone(), *dw));
            }
        }
    }
    if pairs.is_empty() {
        return Ok(Discovery::Absent(format!(
            "no structurally coalescible COUNT pair among candidates {}",
            py_list(counts.iter().map(|(n, _)| quoted(n)))
        )));
    }
    if pairs.len() > 1 {
        return Err(format!(
            "ambiguous structurally coalescible COUNT pairs {pairs:?}"
        ));
    }
    let (inc, dec, width) = pairs.pop().expect("nonempty candidate list");
    let max = 1_i64
        .checked_shl(u32::try_from(width).map_err(|e| e.to_string())?)
        .filter(|x| *x > 0)
        .ok_or("invalid counter width")?
        - 1;
    let data = ["data", "sampled_data", "sda"]
        .into_iter()
        .find(|k| cols.contains_key(*k))
        .ok_or("no sampled data column")?;
    let fields = |next: bool| -> Check<[usize; 6]> {
        let prefix = if next { "next_" } else { "" };
        let col = |k: &str| column(&format!("{prefix}{k}"));
        Ok([
            col("class")?,
            col("phase")?,
            col(data).or_else(|_| col("sda"))?,
            col("busy")?,
            col(&inc).or_else(|err| if next { col("inc") } else { Err(err) })?,
            col(&dec).or_else(|err| if next { col("dec") } else { Err(err) })?,
        ])
    };
    let before = fields(false)?;
    let after = fields(true)?;
    let state = |e: &Value, f: [usize; 6]| -> Check<State> {
        Ok(State {
            class: int(&e[f[0]])?,
            phase: normalize(&e[f[1]])?,
            data: int(&e[f[2]])?,
            busy: int(&e[f[3]])? != 0,
            inc: int(&e[f[4]])?,
            dec: int(&e[f[5]])?,
        })
    };
    let mut edges = Set::new();
    let mut adjacency: Map<_, Set<_>> = Map::new();
    let mut provenance: Map<_, Set<_>> = Map::new();
    let mut raw = Vec::new();
    for (row, evt, tids) in matched {
        let a = state(row, before)?;
        let b = state(row, after)?;
        edges.insert(Edge {
            from: a,
            event: evt.into(),
            to: b,
        });
        adjacency.entry(a).or_default().insert((evt.into(), b));
        provenance
            .entry(a)
            .or_default()
            .insert((evt.into(), b, tids));
        raw.push((
            evt,
            a.class,
            row[before[1]]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| row[before[1]].to_string()),
            a.dec,
        ));
    }
    let fall = exactly_one(
        edges
            .iter()
            .filter(|e| e.from.phase == 'H' && e.to.phase == 'L')
            .map(|e| &e.event)
            .collect::<Set<_>>()
            .into_iter(),
        "fall event",
    )?;
    let falls = raw
        .into_iter()
        .filter(|(ev, ..)| ev == fall)
        .map(|(_, c, p, d)| (c, p, d))
        .collect();
    let tracked = names(&quotient["tracked_registers"])?;
    let cregs = names(&control["control_registers"])?;
    let patterns: Map<_, _> = array(&control["patterns"])?
        .iter()
        .enumerate()
        .map(|(i, p)| Ok((ints(p)?, i)))
        .collect::<Check<_>>()?;
    let mut representatives = Map::new();
    let mut controls = Map::new();
    for row in array(&quotient["classes"])? {
        let c = int(&row["code"])?;
        let rep: Map<_, _> = tracked
            .iter()
            .cloned()
            .zip(ints(&row["representative"])?)
            .collect();
        let pat: Vec<_> = cregs
            .iter()
            .map(|r| {
                rep.get(r)
                    .copied()
                    .ok_or_else(|| format!("missing {r} in class {c}"))
            })
            .collect::<Check<_>>()?;
        controls.insert(
            c,
            *patterns
                .get(&pat)
                .ok_or("no recovered control encoding for representative")?,
        );
        representatives.insert(c, rep);
    }
    Ok(Discovery::Applicable(Box::new(Graph {
        inc,
        dec,
        width,
        max,
        edges,
        adjacency,
        provenance,
        missing_transition_id,
        reads,
        representatives,
        controls,
        reset: int(&table["reset_code"])?,
        falls,
    })))
}

pub fn output_dir(build: &Path, override_dir: Option<std::path::PathBuf>) -> std::path::PathBuf {
    override_dir
        .or_else(|| std::env::var_os("BIO2RTL_CERT_OUT").map(Into::into))
        .unwrap_or_else(|| build.join("generated_certificates"))
}

struct Inputs {
    phase: Value,
    quotient: Value,
    legal: Value,
    table: Value,
    digests: Map<&'static str, String>,
}
impl Inputs {
    fn read(build: &Path) -> Check<Self> {
        let mut digests = Map::new();
        let mut load = |name| {
            let (data, digest) =
                crate::file_hash::read_json_hashed(&build.join("semantic").join(name))?;
            digests.insert(name, digest);
            Ok::<Value, String>(data)
        };
        Ok(Self {
            phase: load("phase40.ir.json")?,
            quotient: load("behavioral_quotient.json")?,
            legal: load("legal_product.json")?,
            table: load("directfsm_table.json")?,
            digests,
        })
    }
}

/// One ordered sequence of transactions over the same published semantics and prerequisites.
/// The architecture driver copies each successful transaction into the next one.
pub(crate) struct ProofSequence<'a> {
    build: &'a Path,
    inputs: OnceCell<Check<Inputs>>,
    discovery: OnceCell<Check<Discovery>>,
    shared: Option<Value>,
    snapshot: Option<Value>,
    report: Option<String>,
}
impl<'a> ProofSequence<'a> {
    pub(crate) fn new(build: &'a Path) -> Self {
        Self {
            build,
            inputs: OnceCell::new(),
            discovery: OnceCell::new(),
            shared: None,
            snapshot: None,
            report: None,
        }
    }

    pub(crate) fn finish(mut self, committed: &Path) -> Check<String> {
        match self.report.take() {
            Some(text) => Ok(text),
            None => self.prove(committed, "oe", true),
        }
    }

    pub(crate) fn prove(&mut self, out: &Path, stop: &str, optional: bool) -> Check<String> {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
        let inputs = self
            .inputs
            .get_or_init(|| Inputs::read(self.build))
            .as_ref()
            .map_err(Clone::clone)?;
        let files = Files {
            build: self.build,
            out,
            digests: &inputs.digests,
        };
        let missing: Vec<_> = ["control_factorization.json", "storage_relations.json"]
            .into_iter()
            .filter(|n| !out.join(n).exists())
            .collect();
        if !missing.is_empty() {
            return files.inapplicable(
                "shared",
                &format!("optional prerequisite missing: {}", missing.join(",")),
                optional,
            );
        }
        let ctrl: Value = read_json(&out.join("control_factorization.json"))?;
        let relations: Value = read_json(&out.join("storage_relations.json"))?;
        if ctrl["status"] != "PASS" || relations["status"] != "PASS" {
            if !optional {
                return Err("optional prerequisite missing: prerequisite proof not PASS".into());
            }
            return files.inapplicable(
                "shared",
                "optional prerequisite proof is not PASS",
                optional,
            );
        }
        let local = out.join("observation_local_bit_elimination.json");
        if stop != "shared" && !local.exists() {
            return files.inapplicable(
                "snapshot",
                "optional prerequisite missing: observation_local_bit_elimination.json",
                optional,
            );
        }
        let obs = if local.exists() {
            read_json(&local)?
        } else {
            json!({"results":[]})
        };
        let discovery = self.discovery.get_or_init(|| {
            graph(
                &inputs.phase,
                &inputs.quotient,
                &inputs.legal,
                &inputs.table,
                &ctrl,
            )
        });
        let g = match discovery.as_ref().map_err(Clone::clone)? {
            Discovery::Absent(s) => return files.inapplicable("shared", s, optional),
            Discovery::Applicable(g) => g,
        };
        let computed_shared;
        let shared = match &self.shared {
            Some(summary) => summary,
            None => {
                computed_shared = counter::prove(g, &files)?;
                &computed_shared
            }
        };
        let partial = |completed: Vec<&str>| {
            format!(
                "{:#}\n",
                json!({"version":"bio2rtl-stage7-generic-dynamic-part-v1","status":"PASS","completed":completed,"stop_after":stop})
            )
        };
        if stop == "shared" {
            self.shared = Some(shared.clone());
            return Ok(partial(vec!["shared_counter"]));
        }
        let computed_snapshot;
        let snap = match &self.snapshot {
            Some(proof) => proof,
            None => {
                let proof = match snapshot::prove(g, &inputs.phase, &obs, &relations, &files)? {
                    Ok(v) => v,
                    Err(s) => return files.inapplicable("snapshot", &s, optional),
                };
                files.save("observation_snapshot.json", &proof)?;
                computed_snapshot = proof;
                &computed_snapshot
            }
        };
        if stop == "snapshot" {
            self.snapshot = Some(snap.clone());
            return Ok(partial(vec!["shared_counter", "observation_snapshot"]));
        }
        let oe = match output_enable::prove(g, &inputs.phase, snap, &files)? {
            Ok(v) => v,
            Err(s) => return files.inapplicable("oe", &s, optional),
        };
        files.save("oe_recurrence.json", &oe)?;
        let report = files.report(json!({"version":"bio2rtl-stage7-generic-dynamic-certificates-v1","status":"PASS","hardcoded_semantic_register_names":false,"shared_counter":shared,
        "snapshot":{"observation_register":snap["observation_register"],"selector_register":snap["selector_register"],"load_edges":snap["load_edges"],"path_edge_checks":snap["path_edge_checks"],"violations":array(&snap["violations"])?.len()},
        "oe":{"source":oe["oe_semantic_source"],"fall_source_points":oe["fall_source_points"],"checks":oe["checks"],"states":oe["natural_recurrence"]}}))?;
        self.report = Some(report.clone());
        Ok(report)
    }
}

pub fn run(build: &Path, out: &Path, stop: &str, optional: bool) -> Check<String> {
    ProofSequence::new(build).prove(out, stop, optional)
}
