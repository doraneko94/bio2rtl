//! Prove replacements for packed bits at the states where a guard actually reads them.
pub(crate) mod production;
use super::Result;
use crate::{
    event_expr::{Expression, Registers},
    file_hash::read_json_hashed,
    semantic_json::{array, int, ints, items, name, names, refs},
    xschem::{read_json, write_file},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set, VecDeque},
    path::{Path, PathBuf},
};

type ProductEnvironments = Map<Vec<i64>, Map<String, Vec<(Registers, i64)>>>;
type Edge = (i64, String, i64);
struct Reader {
    deps: Set<String>,
    expr: Result<Expression>,
    positive: bool,
}
struct Row {
    tid: String,
    guards: Vec<Reader>,
    next: Set<i64>,
}
struct Sources<'a> {
    phase: &'a Value,
    legal: &'a Value,
    storage: Map<String, &'a Value>,
    reps: Map<i64, Registers>,
    physical: Vec<String>,
    rows: Map<(i64, String), Vec<Row>>,
    edges: Set<Edge>,
    outgoing: Map<i64, Vec<(String, i64)>>,
    env: ProductEnvironments,
    state_keys: Vec<usize>,
    si: Map<String, usize>,
    bindings: Vec<(String, usize)>,
    instance_columns: Vec<usize>,
    startup: Option<Registers>,
    derived: crate::event_expr::Derived,
    reset: i64,
}
fn possible(e: &Value, bit: i64, storage: &Map<String, &Value>) -> Result<u8> {
    let flag = |x: i64| {
        1u8 << ((x
            .checked_shr(bit.try_into().unwrap_or(u32::MAX))
            .unwrap_or(if x < 0 { -1 } else { 0 })
            & 1) as u8)
    };
    match e[0].as_str() {
        Some("CONST") => Ok(flag(int(&e[1])?)),
        Some("REG") => {
            let r = storage.get(name(&e[1])?).copied().unwrap_or(&Value::Null);
            if let Some(vs) = r["reachable_values_upper_bound"].as_array() {
                return vs.iter().try_fold(0, |m, v| Ok(m | flag(int(v)?)));
            }
            Ok(if bit >= r["semantic_width"].as_i64().unwrap_or(32) {
                1
            } else {
                3
            })
        }
        Some("OP") if items(&e[2]).len() == 2 => {
            let a = &e[2][0];
            let b = &e[2][1];
            let op = e[1].as_str();
            if matches!(op, Some("SHL" | "SHR")) && b[0] == "CONST" {
                let n = int(&b[1])?;
                let source = if op == Some("SHL") {
                    bit.checked_sub(n)
                } else {
                    bit.checked_add(n)
                }
                .ok_or("invalid shift amount")?;
                return if source < 0 {
                    Ok(1)
                } else {
                    possible(a, source, storage)
                };
            }
            if matches!(op, Some("AND" | "OR" | "XOR")) {
                let a = possible(a, bit, storage)?;
                let b = possible(b, bit, storage)?;
                let mut out = 0;
                for x in 0..=1 {
                    for y in 0..=1 {
                        if a & (1 << x) != 0 && b & (1 << y) != 0 {
                            out |= 1
                                << match op {
                                    Some("AND") => x & y,
                                    Some("OR") => x | y,
                                    _ => x ^ y,
                                };
                        }
                    }
                }
                return Ok(out);
            }
            Ok(3)
        }
        _ => Ok(3),
    }
}
const NO_PRODUCT: &str =
    "not applicable: no structurally discovered framed polling observation product";
fn gpio_bit(bit: i64) -> Result<u32> {
    u32::try_from(bit)
        .ok()
        .filter(|b| *b < 32)
        .ok_or_else(|| "invalid GPIO bit".into())
}
enum Context<'a> {
    Architecture { pair: &'a Value },
    Production { topology: &'a Value },
}

impl<'a> Sources<'a> {
    fn new(
        phase: &'a Value,
        q: &Value,
        tab: &Value,
        legal: &'a Value,
        context: Context,
    ) -> Result<Self> {
        if legal["proof_result"] != "PASS" {
            return Err("FAIL fresh legal product is not PASS".into());
        }
        let columns = |v: &Value| -> Result<Map<String, usize>> {
            items(v)
                .iter()
                .enumerate()
                .map(|(i, n)| Ok((name(n)?.into(), i)))
                .collect()
        };
        let ei = columns(&legal["edge_tuple"])?;
        let si = columns(&legal["state_tuple"])?;
        let col = |k: &str| {
            ei.get(k)
                .copied()
                .ok_or_else(|| format!("missing edge column {k}"))
        };
        if ["class", "event", "next_class"]
            .iter()
            .any(|k| !ei.contains_key(*k))
        {
            return Err(
                "not applicable: legal product has no class/event/next_class edge schema".into(),
            );
        }
        let regrows = array(&phase["storage_optimization"]["register_storage"])?;
        let storage: Map<_, _> = regrows
            .iter()
            .map(|r| Ok((name(&r["register"])?.to_owned(), r)))
            .collect::<Result<_>>()?;
        let tracked = names(&q["tracked_registers"])?;
        let (topo, data, bindings, instance_columns, startup) = match context {
            Context::Architecture { pair } => {
                let alt = |ks: &[&str]| {
                    ks.iter()
                        .find(|k| si.contains_key(**k))
                        .map(|s| s.to_string())
                        .ok_or_else(|| NO_PRODUCT.to_owned())
                };
                let data = alt(&["data", "sda"])?;
                let shared = alt(&["shared_counter", "PCOUNT"])?;
                let inc = pair["inc_register"].as_str();
                let dec = pair["dec_register"].as_str();
                let (inc, dec) = if let (Some(a), Some(b)) = (inc, dec) {
                    (a.to_owned(), b.to_owned())
                } else {
                    let counters: Vec<_> = storage
                        .iter()
                        .filter(|(k, r)| {
                            si.contains_key(*k)
                                && r["recurrence_classes"]["COUNT"].as_i64().unwrap_or(0) > 0
                        })
                        .collect();
                    let mut pairs = counters.iter().flat_map(|(a, x)| {
                        counters.iter().filter_map(move |(b, y)| {
                            (a != b
                                && x["storage_bits"].as_i64()
                                    == y["storage_bits"].as_i64().and_then(|n| n.checked_add(1)))
                            .then_some((a.as_str(), b.as_str()))
                        })
                    });
                    let (a, b) = pairs.next().ok_or(NO_PRODUCT)?;
                    if pairs.next().is_some() {
                        return Err(NO_PRODUCT.into());
                    }
                    (inc.unwrap_or(a).to_owned(), dec.unwrap_or(b).to_owned())
                };
                if ["class", "phase", "busy", &inc, &dec]
                    .iter()
                    .any(|k| !si.contains_key(*k))
                {
                    return Err(NO_PRODUCT.into());
                }
                let instance_columns = vec![si[&dec], si[&shared]];
                let bindings = [inc, dec]
                    .into_iter()
                    .map(|r| {
                        let column = si[&r];
                        (r, column)
                    })
                    .collect();
                (&legal["topology"], data, bindings, instance_columns, None)
            }
            Context::Production { topology } => {
                let mut bindings = Vec::new();
                let mut instance_columns = Vec::new();
                for r in array(&phase["architectural_registers"])? {
                    let id = name(&r["id"])?;
                    if let Some(&i) = si.get(id) {
                        bindings.push((id.to_owned(), i));
                        if !tracked.iter().any(|r| r == id) {
                            instance_columns.push(i);
                        }
                    }
                }
                instance_columns.sort_unstable();
                let mut startup = Registers::new();
                for r in items(&phase["startup"]["register_values"]) {
                    if r["value"][0] == "CONST" {
                        startup.insert(name(&r["register"])?.to_owned(), int(&r["value"][1])?);
                    }
                }
                (
                    topology,
                    "data".to_owned(),
                    bindings,
                    instance_columns,
                    Some(startup),
                )
            }
        };
        let owned = items(&phase["scheduler_owned_sources"]);
        let source = |field: &str, role: &str| -> Result<(String, u32)> {
            let key = if field == "phase_source" {
                "phase_input_bit"
            } else {
                "data_input_bit"
            };
            if startup.is_some() {
                return Ok((name(&topo[field])?.into(), gpio_bit(int(&topo[key])?)?));
            }
            let id = topo[field].as_str();
            let candidates: Vec<_> = owned
                .iter()
                .filter(|s| s["role"] == role && id.is_none_or(|n| s["id"] == n))
                .collect();
            let candidate = match candidates.as_slice() {
                [r] => Some(*r),
                _ => None,
            };
            let src = id
                .or_else(|| candidate.and_then(|r| r["id"].as_str()))
                .ok_or(NO_PRODUCT)?;
            let bit = topo[key]
                .as_i64()
                .or_else(|| candidate.and_then(|r| r["input_bit"].as_i64()))
                .ok_or(NO_PRODUCT)?;
            Ok((src.into(), gpio_bit(bit)?))
        };
        let (ph, clock) = source("phase_source", "POLLING_PHASE_AUTOMATON")?;
        let (hist, pin) = source("data_history_source", "EDGE_HISTORY_AUX")?;
        let active = if startup.is_some() {
            int(&topo["active_phase_level"])?
        } else {
            topo["active_phase_level"].as_i64().unwrap_or(1)
        };
        let keys: Vec<_> = si.keys().filter(|k| ei.contains_key(*k)).collect();
        let state_keys = keys.iter().map(|k| si[*k]).collect();
        let mut env = ProductEnvironments::new();
        let mut edges = Set::new();
        let ec = col("class")?;
        let ev = col("event")?;
        let nc = col("next_class")?;
        let phase_idx = col("phase")?;
        let data_idx = col(&data)?;
        let next_ph = col("next_phase")?;
        let next_data = col(&format!("next_{data}"))?;
        for row in items(legal.get("unique_edges").unwrap_or(&legal["edges"])) {
            let c = int(&row[ec])?;
            let e = name(&row[ev])?.to_owned();
            edges.insert((c, e.clone(), int(&row[nc])?));
            let key = keys
                .iter()
                .map(|k| int(&row[ei[*k]]))
                .collect::<Result<Vec<_>>>()?;
            let old = int(&row[phase_idx])?;
            let new = int(&row[next_ph])?;
            let d = int(&row[next_data])?;
            let sampled = if old != active && new == active {
                d
            } else {
                int(&row[data_idx])?
            };
            env.entry(key).or_default().entry(e).or_default().push((
                Registers::from([(ph.clone(), old), (hist.clone(), sampled)]),
                ((new & 1) << clock) | ((d & 1) << pin),
            ));
        }
        let mut outgoing: Map<_, Vec<_>> = Map::new();
        for (c, e, n) in &edges {
            outgoing.entry(*c).or_default().push((e.clone(), *n));
        }
        let mut reps = Map::new();
        for c in array(&q["classes"])? {
            reps.insert(
                int(&c["code"])?,
                tracked
                    .iter()
                    .cloned()
                    .zip(ints(&c["representative"])?)
                    .collect(),
            );
        }
        let physical = tracked
            .into_iter()
            .filter(|n| {
                storage.get(n).is_some_and(|r| {
                    r["storage_bits"].as_i64().unwrap_or(0) > 0
                        && !matches!(
                            r["storage_kind"].as_str(),
                            Some("CONST" | "DERIVED_EXPR" | "PHASE_LOCAL_ELIDED")
                        )
                })
            })
            .collect();
        let derived = crate::event_expr::Derived::read(phase)?;
        let mut rows = Map::new();
        for (c, evs) in tab["rows"].as_object().ok_or("missing direct rows")? {
            let c = c.parse::<i64>().map_err(|e| e.to_string())?;
            for (e, entries) in evs.as_object().ok_or("invalid direct events")? {
                let mut group = Vec::new();
                for r in array(entries)? {
                    let mut guards = Vec::new();
                    for gd in items(&r["guard"]) {
                        let ex = &gd["expression"];
                        let mut deps = Set::new();
                        refs(ex, &mut deps);
                        guards.push(Reader {
                            deps,
                            expr: Expression::parse(ex),
                            positive: int(&gd["polarity"])? != 0,
                        });
                    }
                    let next = items(&r["next_map"])
                        .iter()
                        .map(|n| int(&n["code"]))
                        .collect::<Result<_>>()?;
                    group.push(Row {
                        tid: name(&r["transition_id"])?.into(),
                        guards,
                        next,
                    });
                }
                rows.insert((c, e.clone()), group);
            }
        }
        Ok(Self {
            phase,
            legal,
            storage,
            reps,
            physical,
            rows,
            edges,
            outgoing,
            env,
            state_keys,
            si,
            bindings,
            instance_columns,
            startup,
            derived,
            reset: int(&tab["reset_code"])?,
        })
    }
    fn packed_results(&self) -> Result<Vec<Value>> {
        let mut results = Vec::new();
        for r in array(&self.phase["storage_optimization"]["register_storage"])? {
            if r["storage_kind"] == "PACKED_MASK_BITS" && !items(&r["stored_bits"]).is_empty() {
                results.extend(self.rows_for(name(&r["register"])?, &ints(&r["stored_bits"])?)?);
            }
        }
        Ok(results)
    }
    fn observations(&self, rid: &str) -> Result<(Set<i64>, Set<i64>, usize)> {
        let mut readers: Map<i64, Vec<_>> = Map::new();
        for ((c, e), rows) in &self.rows {
            for row in rows {
                if row.guards.iter().any(|g| g.deps.contains(rid)) {
                    readers.entry(*c).or_default().push((e, row));
                }
            }
        }
        let all = readers.keys().copied().collect();
        let mut classes = Set::new();
        let mut instances = Set::new();
        for st in array(&self.legal["states"])? {
            let c = int(&st[self.si["class"]])?;
            let Some(rows) = readers.get(&c) else {
                continue;
            };
            let key = self
                .state_keys
                .iter()
                .map(|&i| int(&st[i]))
                .collect::<Result<Vec<_>>>()?;
            let Some(events) = self.env.get(&key) else {
                continue;
            };
            let mut base = self
                .reps
                .get(&c)
                .ok_or("missing observation representative")?
                .clone();
            for (reg, col) in &self.bindings {
                base.insert(reg.clone(), int(&st[*col])?);
            }
            'readers: for (ev, row) in rows {
                for (sched, gpio) in events.get(*ev).into_iter().flatten() {
                    let mut regs = base.clone();
                    self.derived.augment(&mut regs, sched, *gpio)?;
                    let mut valid = true;
                    for gd in &row.guards {
                        if !gd.deps.contains(rid)
                            && gd.deps.iter().all(|n| regs.contains_key(n))
                            && (gd
                                .expr
                                .as_ref()
                                .map_err(Clone::clone)?
                                .eval(&regs, sched, *gpio)?
                                != 0)
                                != gd.positive
                        {
                            valid = false;
                            break;
                        }
                    }
                    if valid {
                        classes.insert(c);
                        instances.insert((
                            c,
                            self.instance_columns
                                .iter()
                                .map(|&i| int(&st[i]))
                                .collect::<Result<Vec<_>>>()?,
                        ));
                        break 'readers;
                    }
                }
            }
        }
        Ok((all, classes, instances.len()))
    }
    fn rows_for(&self, rid: &str, bits: &[i64]) -> Result<Vec<Value>> {
        let (all, classes, instances) = self.observations(rid)?;
        if all.is_empty() {
            return Ok(Vec::new());
        }
        let mut atoms = Vec::new();
        for n in &self.physical {
            let vs: Set<_> = classes.iter().map(|c| self.reps[c][n]).collect();
            for v in vs {
                atoms.push((n, v));
            }
        }
        let mut output = Vec::new();
        for &bit in bits {
            let mut effects = Map::new();
            let mut updates = Vec::new();
            for rule in array(&self.phase["update_rules"])?
                .iter()
                .filter(|r| r["target"] == rid)
            {
                let vals = possible(&rule["outcome"], bit, &self.storage)?;
                let ids = items(&rule["source_transition_ids"])
                    .iter()
                    .map(|t| name(t))
                    .collect::<Result<Vec<_>>>()?;
                for &t in &ids {
                    effects.insert(t, vals);
                }
                updates.push(json!({"rule_id":rule["rule_id"],"source_transition_ids":ids,"possible_bit_values":(0..=1).filter(|i|vals&(1<<i)!=0).collect::<Vec<_>>()}));
            }
            let initial = self
                .startup
                .as_ref()
                .and_then(|s| s.get(rid))
                .copied()
                .unwrap_or(0);
            let reset_flag = (initial
                .checked_shr(bit.try_into().map_err(|_| "invalid packed bit")?)
                .unwrap_or(if initial < 0 { -1 } else { 0 })
                & 1) as u8;
            let mut flags: Map<i64, u8> = Map::from([(self.reset, 1 << reset_flag)]);
            let mut q = VecDeque::from([(self.reset, reset_flag)]);
            while let Some((c, b)) = q.pop_front() {
                for (ev, n) in self.outgoing.get(&c).into_iter().flatten() {
                    for row in self
                        .rows
                        .get(&(c, ev.clone()))
                        .into_iter()
                        .flatten()
                        .filter(|r| r.next.contains(n))
                    {
                        let mask = effects.get(row.tid.as_str()).copied().unwrap_or(1 << b);
                        let seen = flags.entry(*n).or_insert(0);
                        let fresh = mask & !*seen;
                        *seen |= mask;
                        for nf in 0..=1 {
                            if fresh & (1 << nf) != 0 {
                                q.push_back((*n, nf));
                            }
                        }
                    }
                }
            }
            let mut count = 0;
            let mut best = None;
            let mut test = |x: usize, y: Option<usize>, op: usize| {
                count += 1;
                if best
                    .as_ref()
                    .is_some_and(|((old_op, _, _), _)| *old_op < op)
                {
                    return;
                }
                let (r, v) = atoms[x];
                if !classes.iter().all(|c| {
                    let a = self.reps[c][r] == v;
                    let want = y.map_or(a, |i| {
                        let (s, w) = atoms[i];
                        let b = self.reps[c][s] == w;
                        if op == 1 { a && b } else { a || b }
                    });
                    flags.get(c) == Some(&(1u8 << u8::from(want)))
                }) {
                    return;
                }
                let atom = |(r, v): (&String, i64)| json!({"register":r,"value":v});
                let (text, form, regs) = if let Some(i) = y {
                    let (s, w) = atoms[i];
                    let k = if op == 1 { "AND" } else { "OR" };
                    (
                        format!("(({r}=={v}) {k} ({s}=={w}))"),
                        json!({"kind":k,"left":atom(atoms[x]),"right":atom(atoms[i])}),
                        1 + usize::from(r != s),
                    )
                } else {
                    (
                        format!("({r}=={v})"),
                        json!({"kind":"ATOM","atom":atom(atoms[x])}),
                        1,
                    )
                };
                let rank = (op, regs, text);
                if best.as_ref().is_none_or(|(old, _)| &rank < old) {
                    best = Some((rank, form));
                }
            };
            for x in 0..atoms.len() {
                test(x, None, 0);
                for y in x + 1..atoms.len() {
                    test(x, Some(y), 1);
                    test(x, Some(y), 2);
                }
            }
            let mut row = json!({"register":rid,"semantic_bit":bit,"abstract_reachable_class_flag_states":flags.values().map(|v|v.count_ones() as usize).sum::<usize>(),
                "all_guard_reader_classes":all,"observation_classes":classes,"observation_product_instances":instances,"formulas_checked":count,"update_bit_abstraction":updates});
            if self.startup.is_some() {
                row["reset_flag"] = json!(reset_flag);
            }
            if let Some(((_, _, text), form)) = best {
                row["classification"] = json!("PASS_OBSERVATION_LOCAL_BIT_ELIMINATION");
                row["formula"] = form;
                row["formula_text"] = json!(text);
                row["read_context_mismatches"] = json!(0);
            } else {
                row["classification"] = json!("NO_BOUNDED_FORMULA");
            }
            output.push(row);
        }
        Ok(output)
    }
}
#[derive(clap::Parser)]
struct Inputs {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    quotient: PathBuf,
    #[arg(long)]
    direct_table: PathBuf,
    #[arg(long)]
    legal_product: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

pub(super) fn prove(build: &Path, out: &Path) -> Result<String> {
    let sem = build.join("semantic");
    Inputs {
        ir: sem.join("phase40.ir.json"),
        quotient: sem.join("behavioral_quotient.json"),
        direct_table: sem.join("directfsm_table.json"),
        legal_product: sem.join("legal_product.json"),
        output: out.join("observation_local_bit_elimination.json"),
        report: out.join("observation_local_bit_elimination.txt"),
    }
    .analyze(false)
}

pub(crate) fn diagnostic(args: &[std::ffi::OsString]) -> Result<String> {
    use clap::Parser;
    Inputs::parse_from(args).analyze(true)
}

impl Inputs {
    fn analyze(self, legacy_schema: bool) -> Result<String> {
        let (phase, phase_hash) = read_json_hashed(&self.ir)?;
        let (q, quotient_hash) = read_json_hashed(&self.quotient)?;
        let (tab, table_hash) = read_json_hashed(&self.direct_table)?;
        let (mut legal, product_hash) = read_json_hashed(&self.legal_product)?;
        let proof = self
            .legal_product
            .with_file_name("counter_ownership_proof.json");
        let mut pair = if proof.exists() {
            let mut proof: Value = read_json(&proof)?;
            proof["discovered_pair"].take()
        } else {
            Value::Null
        };
        // Older standalone product files omitted these schema fields. Production uses
        // scheduler descriptors and the discovered pair from the current program.
        if legacy_schema {
            let defaults = json!({"phase_source":"PH00","data_history_source":"H00",
            "phase_input_bit":16,"data_input_bit":17,"active_phase_level":1});
            for (field, value) in defaults.as_object().unwrap() {
                if legal["topology"].get(field).is_none() {
                    legal["topology"][field] = value.clone();
                }
            }
            for (key, register) in [("inc_register", "P06"), ("dec_register", "P10")] {
                if pair.get(key).is_none() {
                    pair[key] = json!(register);
                }
            }
        }
        let sources = Sources::new(
            &phase,
            &q,
            &tab,
            &legal,
            Context::Architecture { pair: &pair },
        )?;
        let results = sources.packed_results()?;
        let payload = json!({"version":"observation-local-packed-bit-specialization-v1-generic","inputs":{"ir_sha256":phase_hash,"quotient_sha256":quotient_hash,"direct_table_sha256":table_hash,"legal_product_sha256":product_hash},"proof_model":"CONSERVATIVE_CLASS_FLAG_REACHABILITY_PLUS_GENERIC_LEGAL_PRODUCT_CONSUMER_CONTEXT","legal_product":{"states":array(&legal["states"])?.len(),"raw_edges":legal["raw_edge_count"],"class_event_edges":sources.edges.len()},"results":results,
        "notes":["Packed-bit reachability is reconstructed from current IR source_transition_ids and current direct-FSM class edges.","Unknown non-target guard state is dropped when discovering observation contexts, conservatively widening them.","Alternative formulas are synthesized from other physical tracked-register equality atoms with bounded one/two-atom search."]});
        let output = crate::event_relation::ascii_json(
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?,
        );
        write_file(&self.output, &(output + "\n"))?;
        let mut lines = vec![
            "BIO2RTL GENERIC OBSERVATION-LOCAL PACKED-BIT SPECIALIZATION".to_owned(),
            "=".repeat(96),
        ];
        result_lines(&mut lines, &results)?;
        let text = lines.join("\n") + "\n";
        write_file(&self.report, &text)?;
        Ok(text)
    }
}

fn result_lines(lines: &mut Vec<String>, results: &[Value]) -> Result<()> {
    for r in results {
        let formula = r["formula_text"]
            .as_str()
            .map(|s| format!(" -> {s}"))
            .unwrap_or_default();
        let obs = ints(&r["observation_classes"])?;
        lines.push(format!(
            "{}[{}]: states={} obs={obs:?} {}{formula}",
            name(&r["register"])?,
            r["semantic_bit"],
            r["abstract_reachable_class_flag_states"],
            name(&r["classification"])?
        ));
    }
    lines.push(
        if results
            .iter()
            .any(|r| r["classification"] == "PASS_OBSERVATION_LOCAL_BIT_ELIMINATION")
        {
            "RESULT: PASS"
        } else {
            "RESULT: NO CANDIDATE"
        }
        .into(),
    );
    Ok(())
}
