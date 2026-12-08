//! Recover independent canonical, two-phase control and shift-register reductions.
mod control;
mod shift;

use super::{Result, write_report};
use crate::file_hash::sha256;
use crate::file_hash::{input_error, read_json_hashed};
use crate::semantic_json::{array, int, ints, items, name, names};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    path::{Path, PathBuf},
};

struct Context<'a> {
    phase: &'a Value,
    legal: &'a Value,
    tracked: Vec<String>,
    classes: Map<i64, Vec<i64>>,
    storage: Map<String, &'a Value>,
    registers: Map<String, &'a Value>,
    edge_columns: Map<String, usize>,
    inputs: Value,
}
impl Context<'_> {
    fn edge(&self, e: &Value, k: &str) -> Result<i64> {
        int(&e[*self
            .edge_columns
            .get(k)
            .ok_or_else(|| format!("missing edge field {k}"))?])
    }
    fn column(&self, r: &str) -> Result<usize> {
        self.tracked
            .iter()
            .position(|s| s == r)
            .ok_or_else(|| format!("untracked register {r}"))
    }
    fn class(&self, n: i64) -> Result<&[i64]> {
        self.classes
            .get(&n)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("unknown quotient class {n}"))
    }
}
fn index<'a>(rows: &'a Value, key: &str) -> Result<Map<String, &'a Value>> {
    array(rows)?
        .iter()
        .map(|r| Ok((name(&r[key])?.into(), r)))
        .collect()
}
fn write_certificate(path: &Path, report: &Value) -> Result<String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| input_error(parent, &e))?;
    }
    write_report(path, report)
}

fn reachable_classes(states: &[Value]) -> Result<Set<i64>> {
    states
        .iter()
        .map(|s| int(s.get(0).ok_or("index:list index out of range")?))
        .collect()
}

fn canonical(ctx: &Context, out: &Path) -> Result<Value> {
    let states = array(&ctx.legal["states"])?;
    let reachable = reachable_classes(states)?;
    let rows = reachable
        .iter()
        .map(|c| ctx.class(*c))
        .collect::<Result<Vec<_>>>()?;
    let mut count = 0;
    let mut candidate = None;
    for (target, r) in ctx.tracked.iter().enumerate() {
        if ctx.storage.get(r).and_then(|s| s["storage_bits"].as_i64()) != Some(1) {
            continue;
        }
        let mut atoms = Vec::new();
        for i in 0..ctx.tracked.len() {
            if i == target {
                continue;
            }
            let vs: Set<_> = rows.iter().map(|z| z[i]).collect();
            if vs.len() <= 4 {
                atoms.extend(vs.into_iter().map(|v| (i, v)));
            }
        }
        for (i, &(a, x)) in atoms.iter().enumerate() {
            for &(b, y) in &atoms[i + 1..] {
                if a != b
                    && rows
                        .iter()
                        .all(|z| (z[target] != 0) == (z[a] == x && z[b] == y))
                {
                    count += 1;
                    candidate = Some((target, a, x, b, y));
                }
            }
        }
    }
    if count != 1 {
        return Ok(
            json!({"status":"N_A","reason":"canonical elimination requires a unique proven candidate in this pass","candidate_count":count,"target":null}),
        );
    }
    let (t, a, x, b, y) = candidate.ok_or("missing canonical candidate")?;
    let target = &ctx.tracked[t];
    let edges = array(&ctx.legal["unique_edges"])?;
    for e in edges {
        for k in ["class", "next_class"] {
            let z = ctx.class(ctx.edge(e, k)?)?;
            if (z[t] != 0) != (z[a] == x && z[b] == y) {
                return Ok(
                    json!({"status":"N_A","reason":"candidate failed current/next legal-edge proof","candidate_count":1,"target":target}),
                );
            }
        }
    }
    let atom = |i: usize, v: i64| {
        let r = &ctx.tracked[i];
        json!({"kind":"EQ","register":r,"value":v,"text":format!("({r}=={v})")})
    };
    let left = atom(a, x);
    let right = atom(b, y);
    let formula = format!("({} AND {})", name(&left["text"])?, name(&right["text"])?);
    write_certificate(
        &out.join("canonical_elimination.json"),
        &json!({
        "version":"bio2rtl-stage6-canonical-elimination-v1","status":"PASS",
        "legal_product":{"states":states.len(),"stored_unique_edges":edges.len(),"reachable_classes":reachable.len(),"raw_edges":ctx.legal["raw_edge_count"]},
        "proof_model":"FRESH_CORRELATED_LEGAL_PRODUCT_CANONICAL_CLASS_CURRENT_AND_NEXT_SEARCHED_TWO_ATOM_CONJUNCTION",
        "result":{"classification":"PASS_CANONICAL_ELIMINATION","register":target,"source_storage_bits":1,"formula":{"kind":"AND","left":left,"right":right},"formula_text":formula,"formulas_checked":"EXHAUSTIVE_TWO_ATOM_CONJUNCTION_SEARCH","current_states_checked":states.len(),"edge_instances_checked":edges.len(),"current_mismatches":0,"next_mismatches":0,"reachable_classes":reachable.len()},
        "inputs":{"phase40_ir_sha256":ctx.inputs["phase40_ir_sha256"],"quotient_sha256":ctx.inputs["behavioral_quotient_sha256"],"legal_product_sha256":ctx.inputs["legal_product_sha256"]}}),
    )?;
    Ok(json!({"status":"APPLIED","target":target,"candidate_count":1}))
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Pass {
    #[default]
    All,
    Canonical,
    Control,
    Shift,
}

#[derive(Deserialize)]
pub(crate) struct Query {
    semantic_dir: PathBuf,
    out: PathBuf,
    #[serde(default)]
    pass: Pass,
    target: Option<String>,
    context: Option<Inputs>,
}

#[derive(Deserialize)]
struct Inputs {
    phase: Value,
    q: Value,
    lp: Value,
    phase_path: PathBuf,
    q_path: PathBuf,
    lp_path: PathBuf,
}

fn context<'a>(
    phase: &'a Value,
    q: &Value,
    legal: &'a Value,
    inputs: Value,
) -> Result<Context<'a>> {
    let tracked = names(&q["tracked_registers"])?;
    let mut classes = Map::new();
    for c in array(&q["classes"])? {
        let r = ints(&c["representative"])?;
        if r.len() != tracked.len() {
            return Err("quotient representative width does not match tracked registers".into());
        }
        classes.insert(int(&c["code"])?, r);
    }
    Ok(Context {
        phase,
        legal,
        tracked,
        classes,
        storage: index(
            &phase["storage_optimization"]["register_storage"],
            "register",
        )?,
        registers: index(&phase["architectural_registers"], "id")?,
        edge_columns: names(&legal["edge_tuple"])?
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, i))
            .collect(),
        inputs,
    })
}

fn run(ctx: &Context, sem: &Path, out: &Path, pass: Pass, target: Option<&str>) -> Result<Value> {
    match pass {
        Pass::Canonical => return canonical(ctx, out),
        Pass::Control => return control::prove(ctx, target, out),
        Pass::Shift => return shift::prove(ctx, sem, out),
        Pass::All => (),
    }
    let canonical = canonical(ctx, out)?;
    let target = canonical["target"]
        .as_str()
        .filter(|_| canonical["status"] == "APPLIED");
    let control = control::prove(ctx, target, out)?;
    let shift = shift::prove(ctx, sem, out)?;
    let passes = [
        ("canonical_elimination", canonical),
        ("control_factorization", control),
        ("shift_quotient", shift),
    ];
    let generated: Vec<_> = passes
        .iter()
        .filter(|(_, d)| d["status"] == "APPLIED")
        .map(|(n, _)| n)
        .collect();
    Ok(
        json!({"status":"PASS","version":"bio2rtl-stage6-generic-independent-passes-v1","generated":generated,"passes":passes.iter().map(|(n,d)|(*n,d)).collect::<Map<_,_>>() }),
    )
}

fn generate(sem: &Path, out: &Path) -> Result<Value> {
    let (phase, p) = read_json_hashed(&sem.join("phase40.ir.json"))?;
    let (q, qhash) = read_json_hashed(&sem.join("behavioral_quotient.json"))?;
    let (legal, l) = read_json_hashed(&sem.join("legal_product.json"))?;
    let inputs =
        json!({"phase40_ir_sha256":p,"behavioral_quotient_sha256":qhash,"legal_product_sha256":l});
    run(
        &context(&phase, &q, &legal, inputs)?,
        sem,
        out,
        Pass::All,
        None,
    )
}

pub(crate) fn evaluate(query: Query) -> Result<Value> {
    let Some(data) = query.context else {
        return generate(&query.semantic_dir, &query.out);
    };
    let hash = |path: &Path| sha256(path).map_err(|e| input_error(path, &e));
    let inputs = json!({"phase40_ir_sha256":hash(&data.phase_path)?,"behavioral_quotient_sha256":hash(&data.q_path)?,"legal_product_sha256":hash(&data.lp_path)?});
    run(
        &context(&data.phase, &data.q, &data.lp, inputs)?,
        &query.semantic_dir,
        &query.out,
        query.pass,
        query.target.as_deref(),
    )
}

pub(crate) fn prove(build: &Path, out: &Path) -> Result<String> {
    let report = generate(&build.join("semantic"), out)?;
    write_report(&build.join("stage6_core_certificate_report.json"), &report)
}

fn context_indices(phase: &Value, quotient: &Value, legal: &Value) -> Result<Value> {
    fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value> {
        v.get(key).ok_or_else(|| format!("key:{key}"))
    }
    let indexed = |v: &Value| -> Result<Vec<_>> {
        Ok(array(v)?
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), i))
            .collect())
    };
    let tracked = indexed(field(quotient, "tracked_registers")?)?;
    let classes = array(field(quotient, "classes")?)?
        .iter()
        .map(|c| int(field(c, "code")?))
        .collect::<Result<Vec<_>>>()?;
    let reachable = reachable_classes(array(field(legal, "states")?)?)?;
    let storage = array(field(
        field(phase, "storage_optimization")?,
        "register_storage",
    )?)?
    .iter()
    .map(|s| field(s, "register"))
    .collect::<Result<Vec<_>>>()?;
    let edges = indexed(field(legal, "edge_tuple")?)?;
    Ok(
        json!({"tracked":tracked, "classes":classes, "reachable":reachable, "storage":storage, "edges":edges}),
    )
}

pub(crate) fn load_context(sem: &Path) -> Result<Value> {
    // Preserve the source documents' key order for callers that iterate over them.
    fn load(path: PathBuf) -> Result<(String, Value)> {
        let text = std::fs::read_to_string(&path).map_err(|e| input_error(&path, &e))?;
        let value =
            serde_json::from_str(&text).map_err(|_| format!("invalid json:{}", path.display()))?;
        Ok((text, value))
    }
    let (phase_text, phase) = load(sem.join("phase40.ir.json"))?;
    let (q_text, quotient) = load(sem.join("behavioral_quotient.json"))?;
    let (lp_text, legal) = load(sem.join("legal_product.json"))?;
    let indices = context_indices(&phase, &quotient, &legal)?;
    Ok(json!({"phase":phase_text, "q":q_text, "lp":lp_text, "indices":indices}))
}
