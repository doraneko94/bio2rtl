//! Exhaustively prove that history registers duplicate particular GPIO payload bits.
use super::{Result, write_report};
use crate::{
    event_expr::{Expression, Registers},
    file_hash::sha256,
    semantic_json::{array, int, ints, items, name, names, refs},
    xschem::read_json,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    path::Path,
};

pub(super) fn capture(e: &Value) -> Result<Option<(String, i64)>> {
    if e[0] != "OP" || e[1] != "OR" {
        return Ok(None);
    }
    let mut gpio = Vec::new();
    let mut shifts = Vec::new();
    for a in items(&e[2]) {
        if a[0] == "BIT_VALUE" && a[1] == json!(["GPIO_INPUT"]) {
            gpio.push(int(&a[2])?);
        } else if a[0] == "OP" && a[1] == "SHL" {
            let xs = &a[2];
            let bit = &xs[0];
            if items(xs).len() == 2
                && xs[1] == json!(["CONST", 1])
                && bit[0] == "BIT_VALUE"
                && bit[1][0] == "REG"
                && int(&bit[2])? == 0
            {
                shifts.push(name(&bit[1][1])?.to_owned());
            }
        }
    }
    match (&shifts[..], &gpio[..]) {
        ([s], [b]) => Ok(Some((s.clone(), *b))),
        _ => Ok(None),
    }
}

pub(super) fn position(v: i64) -> Result<u32> {
    u32::try_from(v)
        .ok()
        .filter(|b| *b < 32)
        .ok_or_else(|| format!("invalid RV32 bit position {v}"))
}
pub(super) fn insert(base: i64, bits: &[u32], value: i64) -> i64 {
    bits.iter().enumerate().fold(base, |v, (i, b)| {
        (v & !(1 << b)) | (((value >> i) & 1) << b)
    })
}
pub(super) fn extract(value: i64, bits: &[u32]) -> i64 {
    bits.iter()
        .enumerate()
        .fold(0, |v, (i, b)| v | (((value >> b) & 1) << i))
}

pub(super) struct Guard {
    expr: Result<Expression>,
    deps: Set<String>,
    polarity: bool,
}
impl Guard {
    pub(super) fn new(e: &Value, p: &Value) -> Result<Self> {
        let mut deps = Set::new();
        refs(e, &mut deps);
        Ok(Self {
            expr: Expression::parse(e),
            deps,
            polarity: int(p)? != 0,
        })
    }
}
struct Direct {
    tid: String,
    guards: Vec<Guard>,
}
pub(super) struct Rule {
    pub(super) expr: Result<Expression>,
    pub(super) guards: Vec<Guard>,
}
struct Product {
    reset: Registers,
    derived: crate::event_expr::Derived,
    rules: Map<(String, String), Vec<Rule>>,
    representatives: Map<i64, Registers>,
    rows: Map<i64, Vec<Direct>>,
    scheduler_phase: String,
    history_inputs: Vec<(String, u32)>,
    phase_bit: u32,
    sampled_bit: u32,
    terminal: String,
    terminal_value: i64,
    shift: String,
    shift_width: u32,
    histories: [String; 2],
    gpios: [String; 2],
    payload: Vec<u32>,
}
pub(super) fn enabled(
    guards: &[Guard],
    r: &Registers,
    s: &Registers,
    gpio: i64,
    require_known: bool,
) -> Result<bool> {
    for g in guards {
        if require_known && g.deps.iter().any(|n| !r.contains_key(n)) {
            return Ok(false);
        }
        if (g.expr.as_ref().map_err(Clone::clone)?.eval(r, s, gpio)? != 0) != g.polarity {
            return Ok(false);
        }
    }
    Ok(true)
}
pub(super) fn next_value(
    rules: &Map<(String, String), Vec<Rule>>,
    tid: &str,
    rid: &str,
    r: &Registers,
    s: &Registers,
    gpio: i64,
) -> Result<i64> {
    let mut result = None;
    for rule in rules.get(&(tid.into(), rid.into())).into_iter().flatten() {
        if enabled(&rule.guards, r, s, gpio, false)? {
            let val = rule.expr.as_ref().map_err(Clone::clone)?.eval(r, s, gpio)?;
            if result.replace(val).is_some_and(|old| old != val) {
                return Err(format!("ambiguous update target={rid} tid={tid}"));
            }
        }
    }
    Ok(result.unwrap_or(r[rid]))
}
impl Product {
    fn induct(&self, order: [usize; 2], inv: [i64; 2]) -> Result<Option<(usize, Set<String>)>> {
        let mask = (1 << self.payload.len()) - 1;
        for i in 0..2 {
            if self.reset[&self.histories[order[i]]] & mask
                != (extract(self.reset[&self.gpios[i]], &self.payload) ^ inv[i])
            {
                return Ok(None);
            }
        }
        let mut contexts = 0;
        let mut ids = Set::new();
        for (class, mem) in &self.representatives {
            for shift in 0..1i64 << self.shift_width {
                for a in 0..=mask {
                    for b in 0..=mask {
                        for sampled in [0, 1] {
                            let h = [a, b];
                            contexts += 1;
                            let gpio = (1i64 << self.phase_bit) | (sampled << self.sampled_bit);
                            let mut s = Registers::from([(self.scheduler_phase.clone(), 0)]);
                            for (n, bit) in &self.history_inputs {
                                s.insert(n.clone(), (gpio >> bit) & 1);
                            }
                            let mut r = self.reset.clone();
                            r.extend(mem.clone());
                            r.insert(self.terminal.clone(), self.terminal_value);
                            r.insert(self.shift.clone(), shift);
                            for (i, reg) in self.histories.iter().enumerate() {
                                r.insert(reg.clone(), h[i]);
                            }
                            for i in 0..2 {
                                let g = &self.gpios[i];
                                r.insert(
                                    g.clone(),
                                    insert(self.reset[g], &self.payload, h[order[i]] ^ inv[i]),
                                );
                            }
                            self.derived.augment(&mut r, &s, gpio)?;
                            let mut matched = None;
                            for row in &self.rows[class] {
                                if enabled(&row.guards, &r, &s, gpio, true)?
                                    && matched.replace(&row.tid).is_some()
                                {
                                    return Ok(None);
                                }
                            }
                            let Some(tid) = matched else {
                                return Ok(None);
                            };
                            ids.insert(tid.clone());
                            for i in 0..2 {
                                let history = next_value(
                                    &self.rules,
                                    tid,
                                    &self.histories[order[i]],
                                    &r,
                                    &s,
                                    gpio,
                                )? & mask;
                                let next =
                                    next_value(&self.rules, tid, &self.gpios[i], &r, &s, gpio)?;
                                if history != (extract(next, &self.payload) ^ inv[i]) {
                                    return Ok(None);
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(Some((contexts, ids)))
    }
}
fn index<'a>(rows: &'a Value, key: &str) -> Result<Map<String, &'a Value>> {
    array(rows)?
        .iter()
        .map(|r| Ok((name(&r[key])?.into(), r)))
        .collect()
}

pub(crate) fn prove(build: &Path, out: &Path) -> Result<String> {
    let sem = build.join("semantic");
    let read = |n: &str| -> Result<Value> { read_json(&sem.join(n)) };
    let hash = |n: &str| sha256(&sem.join(n)).map_err(|e| e.to_string());
    let phase = read("phase40.ir.json")?;
    let quotient = read("behavioral_quotient.json")?;
    let tab = read("directfsm_table.json")?;
    let legal = read("legal_product.json")?;
    let detectors = array(&phase["scheduler_detectors"])?;
    let completion: Vec<_> = detectors
        .iter()
        .filter(|d| {
            d["kind"] == "POLLING_PHASE_COMPLETION"
                && d["phase_before"] == 0
                && d["phase_after"] == 1
        })
        .collect();
    let [det] = completion[..] else {
        return Err("expected unique low->high polling completion event".into());
    };
    let event = name(&det["event_id"])?;
    let arch = index(&phase["architectural_registers"], "id")?;
    let stored = index(
        &phase["storage_optimization"]["register_storage"],
        "register",
    )?;
    let gpio_by_provenance: Map<_, _> = array(&phase["architectural_registers"])?
        .iter()
        .filter(|r| r["kind"] == "GPIO")
        .map(|r| {
            Ok((
                r["provenance"].as_str().unwrap_or("").to_lowercase(),
                name(&r["id"])?.to_owned(),
            ))
        })
        .collect::<Result<_>>()?;
    let role = |k: &str| -> Result<String> {
        let mut rs = gpio_by_provenance.iter().filter(|(p, _)| p.contains(k));
        let v = rs.next().map(|(_, r)| r.clone());
        if rs.next().is_some() {
            return Err("ambiguous GPIO data/direction roles".into());
        }
        v.ok_or_else(|| "ambiguous GPIO data/direction roles".into())
    };
    let gpios = [role("data")?, role("dir")?];
    let qual = detectors
        .iter()
        .filter(|d| d["kind"] == "QUALIFIED_INPUT_EDGE")
        .map(|d| int(&d["input_bit"]))
        .collect::<Result<Set<_>>>()?;
    let bits = |r: &str| -> Result<Vec<i64>> {
        items(&stored.get(r).ok_or("missing GPIO storage")?["stored_bits"])
            .iter()
            .map(int)
            .collect()
    };
    let mut data = bits(&gpios[0])?;
    data.sort();
    let dir: Set<_> = bits(&gpios[1])?
        .into_iter()
        .filter(|b| !qual.contains(b))
        .collect();
    if dir.len() != 2 || data != dir.iter().copied().collect::<Vec<_>>() {
        return Err("expected matched 2-bit GPIO payload".into());
    }
    let payload: Vec<_> = data.into_iter().map(position).collect::<Result<_>>()?;
    let tracked = names(&quotient["tracked_registers"])?;
    let rules = array(&phase["update_rules"])?;
    let mut captures = Vec::new();
    let mut commit = Set::new();
    for r in rules {
        if r["event_class"] != event {
            continue;
        }
        let tgt = name(&r["target"])?;
        if gpios.iter().any(|n| n == tgt) {
            commit.extend(names(&r["source_transition_ids"])?);
        }
        if let Some(reg) = arch.get(tgt)
            && reg["kind"] == "PHYSICAL"
            && !tracked.iter().any(|n| n == tgt)
            && int(&reg["width"])? == payload.len() as i64
            && let Some(sig) = capture(&r["outcome"])?
        {
            captures.push((tgt.to_owned(), sig));
        }
    }
    let [a, b] = &captures[..] else {
        return Err("expected two untracked history captures".into());
    };
    if a.1 != b.1 {
        return Err("expected two untracked history captures with shared signature".into());
    }
    let mut histories = [a.0.clone(), b.0.clone()];
    histories.sort();
    let (shift, sampled_bit) = &a.1;
    let shift_width = u32::try_from(int(
        &arch.get(shift).ok_or("unknown shift register")?["width"],
    )?)
    .map_err(|e| e.to_string())?;
    if shift_width > 32 {
        return Err("invalid RV32 shift-register width".into());
    }
    let cols = names(&legal["edge_tuple"])?;
    let col = |n: &str| {
        cols.iter()
            .position(|s| s == n)
            .ok_or_else(|| format!("legal edge tuple lacks {n}"))
    };
    let ci = col("class")?;
    let ei = col("event")?;
    let edges = array(&legal["unique_edges"])?;
    let mut possible = Set::new();
    for e in edges {
        if e[ei] == event {
            possible.insert(int(&e[ci])?);
        }
    }
    let mut rows = Map::new();
    let mut guard_regs = Set::new();
    for c in possible {
        let mut list = Vec::new();
        for ent in items(&tab["rows"][c.to_string()][event]) {
            let tid = name(&ent["transition_id"])?;
            if !commit.contains(tid) {
                continue;
            }
            let mut guards = Vec::new();
            for g in items(&ent["guard"]) {
                let guard = Guard::new(&g["expression"], &g["polarity"])?;
                guard_regs.extend(guard.deps.iter().cloned());
                guards.push(guard);
            }
            list.push(Direct {
                tid: tid.into(),
                guards,
            });
        }
        if !list.is_empty() {
            rows.insert(c, list);
        }
    }
    if rows.len() != 2 {
        return Err("expected two legal payload-commit classes".into());
    }
    let mut reps = Map::new();
    for c in array(&quotient["classes"])? {
        let i = int(&c["code"])?;
        if !rows.contains_key(&i) {
            continue;
        }
        let [z] = array(&c["states"])? else {
            return Err(format!("commit class {i} not canonical singleton"));
        };
        reps.insert(
            i,
            tracked.iter().cloned().zip(ints(z)?).collect::<Registers>(),
        );
    }
    let values: Vec<_> = reps.values().collect();
    let [a, b] = values[..] else {
        return Err("missing commit representative".into());
    };
    let diffs: Vec<_> = tracked
        .iter()
        .filter(|n| {
            a.get(*n) != b.get(*n)
                && stored
                    .get(*n)
                    .is_some_and(|r| r["storage_bits"].as_i64().unwrap_or(0) > 0)
        })
        .collect();
    let selector = if let [n] = diffs[..] { Some(n) } else { None };
    let count: Vec<_> = guard_regs
        .iter()
        .filter(|n| {
            stored
                .get(*n)
                .is_some_and(|r| r["recurrence_classes"]["COUNT"].as_i64().unwrap_or(0) > 0)
        })
        .collect();
    let [terminal] = count[..] else {
        return Err("commit guard COUNT ambiguity".into());
    };
    let tc = col(terminal)?;
    let mut terminal_value = None;
    for e in edges {
        if e[ei] == event && reps.contains_key(&int(&e[ci])?) {
            let v = int(&e[tc])?;
            terminal_value = Some(terminal_value.map_or(v, |x: i64| x.max(v)));
        }
    }
    let terminal_value = terminal_value.ok_or("no terminal count on commit edges")?;
    let mut reset = Registers::new();
    for (n, reg) in &arch {
        if reg["reset"][0] != "CONST" {
            return Err(format!("non-constant reset for {n}"));
        }
        reset.insert(n.clone(), int(&reg["reset"][1])?);
    }
    let basis = index(&phase["predicate_basis"], "id")?;
    let mut by_id: Map<_, Vec<Rule>> = Map::new();
    for r in rules {
        let tgt = name(&r["target"])?;
        if r["event_class"] != event || !histories.iter().chain(&gpios).any(|n| n == tgt) {
            continue;
        }
        for tid in names(&r["source_transition_ids"])? {
            if !commit.contains(&tid) {
                continue;
            }
            let mut guards = Vec::new();
            for atom in items(&r["enable"]) {
                let p = basis
                    .get(name(&atom["basis"])?)
                    .ok_or("unknown predicate basis")?;
                guards.push(Guard::new(&p["expression"], &atom["polarity"])?);
            }
            by_id.entry((tid, tgt.into())).or_default().push(Rule {
                expr: Expression::parse(&r["outcome"]),
                guards,
            });
        }
    }
    let der = &phase["storage_optimization"]["derived_state_elimination"];
    let derived = crate::event_expr::Derived::read(&phase)?;
    let mut history_inputs = Vec::new();
    for s in items(&phase["scheduler_owned_sources"]) {
        if s["role"] == "EDGE_HISTORY_AUX" {
            history_inputs.push((name(&s["id"])?.into(), position(int(&s["input_bit"])?)?));
        }
    }
    let classes: Vec<_> = reps.keys().copied().collect();
    let p = Product {
        reset,
        derived,
        rules: by_id,
        representatives: reps,
        rows,
        scheduler_phase: name(&det["phase_state"])?.into(),
        history_inputs,
        phase_bit: position(int(&det["input_bit"])?)?,
        sampled_bit: position(*sampled_bit)?,
        terminal: terminal.clone(),
        terminal_value,
        shift: shift.clone(),
        shift_width,
        histories,
        gpios,
        payload,
    };
    let mask = (1 << p.payload.len()) - 1;
    let mut solutions = Vec::new();
    let mut candidates = 0;
    for order in [[0, 1], [1, 0]] {
        for x in [0, mask] {
            for y in [0, mask] {
                let inv = [x, y];
                candidates += 1;
                if let Some((contexts, ids)) = p.induct(order, inv)? {
                    solutions.push((order, inv, contexts, ids));
                }
            }
        }
    }
    let [(order, inv, contexts, ids)] = &solutions[..] else {
        return Err(format!(
            "mirror invariant search expected one solution, got {}",
            solutions.len()
        ));
    };
    let mut structural = 0;
    for r in rules {
        let target = name(&r["target"])?;
        if p.histories.iter().any(|h| h == target) {
            structural += 1;
            if r["event_class"] != event {
                return Err(
                    "structural mirror preservation failed: noncommit history write".into(),
                );
            }
        }
        if r["event_class"] == event || !p.gpios.iter().any(|g| g == target) {
            continue;
        }
        let expr = Expression::parse(&r["outcome"])?;
        for v in 0..=mask {
            let state = Registers::from([(target.into(), insert(p.reset[target], &p.payload, v))]);
            let next = expr.eval(&state, &Registers::new(), 0)?;
            structural += 1;
            if extract(next, &p.payload) != v {
                return Err(
                    "structural mirror preservation failed: noncommit payload write".into(),
                );
            }
        }
    }
    if der["source_relation_preserved"] != true || der["expression_kind"] != "NONZERO" {
        return Err("unexpected derived-state proof".into());
    }
    let target = name(&der["target"])?;
    let src = name(&der["source"])?;
    let hi = p.payload.last().ok_or("empty payload")?;
    let lo = p.payload[0];
    let relations: Vec<_> = (0..2)
        .map(|i| {
            format!(
                "{} = {}{}[{hi}:{lo}]",
                p.histories[order[i]],
                if inv[i] != 0 { "~" } else { "" },
                p.gpios[i]
            )
        })
        .collect();
    let checks = contexts + structural + 1;
    write_report(
        &out.join("storage_relations.json"),
        &json!({"version":"storage-relations-proof-v4-generated-generic-search","status":"PASS","relation_sha256":hash("corrected_relation.json")?,
        "inputs":{"phase40_ir_sha256":hash("phase40.ir.json")?,"behavioral_quotient_sha256":hash("behavioral_quotient.json")?,"direct_table_sha256":hash("directfsm_table.json")?,"legal_product_sha256":hash("legal_product.json")?},
        "gpio_mirror_fusion":{"status":"PASS","checks":checks,"counterexamples":[],"relations":relations,"base_case":{"status":"PASS"},"induction_contexts":contexts,"structural_preservation_checks":structural,
        "transition_ids_hit":ids,"commit_event":event,"commit_classes":classes,"terminal_count_source":terminal,"terminal_value":terminal_value,"selector_context_candidate":selector,"history_capture_registers":p.histories,"shift_source":shift,"sampled_input_bit":sampled_bit,"payload_bits":p.payload,"relation_candidates_checked":candidates,"unique_solution":true,"proof_model":"STRUCTURAL_DISCOVERY + BASE_CASE + EXHAUSTIVE_INDUCTIVE_RELATION_SEARCH + NONCOMMIT_PAYLOAD_PRESERVATION"},
        "p09_derived":{"status":"PASS","checks":der["transition_checks"].as_i64().unwrap_or(0),"counterexamples":[],"relation":format!("{target} = 1 iff {src} != 0"),"source":"fresh_phase40.storage_optimization.derived_state_elimination"}}),
    )?;
    write_report(
        &build.join("stage7_storage_relation_generic_report.json"),
        &json!({"status":"PASS","relations":relations,"contexts":contexts,"checks":checks,"commit_event":event,"commit_classes":classes,"terminal_count_source":terminal,"terminal_value":terminal_value,"selector_context_candidate":selector,"hardcoded_semantic_register_names":false}),
    )
}
