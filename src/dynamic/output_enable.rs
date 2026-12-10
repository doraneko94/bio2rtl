use super::*;

fn out_bit(expr: &Value, reg: &str, bit: u32, old: u8) -> Check<u8> {
    match expr[0].as_str() {
        Some("REG") if expr[1] == reg => Ok(old),
        Some("CONST") => {
            let value = int(&expr[1])?;
            Ok((value
                .checked_shr(bit)
                .unwrap_or(if value < 0 { -1 } else { 0 })
                & 1) as u8)
        }
        Some("OP") if expr[1] == "AND" || expr[1] == "OR" => {
            let and = expr[1] == "AND";
            array(&expr[2])?
                .iter()
                .try_fold(u8::from(and), |acc, child| {
                    let v = out_bit(child, reg, bit, old)?;
                    Ok(if and { acc & v } else { acc | v })
                })
        }
        _ => Err(format!("invalid output-enable expression {expr}")),
    }
}

type Key = (u8, u8, u8);
type Recurrence = (&'static str, fn(Key) -> u8);

fn candidate(
    g: &Graph,
    phase: &Value,
    obs: &str,
    reg: &str,
    bit: u32,
    files: &Files,
    fall: &str,
) -> Check<Result<Value, String>> {
    let rules: Vec<_> = array(&phase["update_rules"])?
        .iter()
        .filter(|r| r["target"] == reg && r["materialize"] == true && r["event_class"] == fall)
        .collect();
    if rules.is_empty() {
        return Ok(Err("no fall-domain OE rules".into()));
    }
    let mut basis = Map::new();
    let mut used = Set::new();
    for b in array(&phase["predicate_basis"])? {
        basis.insert(name(&b["id"])?, &b["expression"]);
    }
    for r in &rules {
        for a in items(&r["enable"]) {
            used.insert(name(&a["basis"])?);
        }
    }
    let mut candidates = Vec::new();
    let mut dependencies = Map::new();
    for pid in used {
        let e = basis
            .get(pid)
            .ok_or_else(|| format!("unknown predicate {pid}"))?;
        let mut deps = Set::new();
        refs(e, &mut deps);
        if deps.contains(obs) {
            candidates.push(pid);
        }
        dependencies.insert(pid, deps);
    }
    let [data_basis] = candidates[..] else {
        return Ok(Err(format!(
            "data predicate set {}",
            py_list(candidates.into_iter().map(quoted))
        )));
    };
    let mut truth: Map<usize, Map<Key, Option<u8>>> = Map::new();
    let mut counts = Map::new();
    let mut checks = 0usize;
    let mut overlaps = 0usize;
    let mut bad = 0usize;
    for (c, _, pdec) in &g.falls {
        let st = *g.controls.get(c).ok_or("unknown fall class")?;
        *counts.entry(st).or_insert(0usize) += 1;
        let mut regs = g.representatives[c].clone();
        regs.insert(g.dec.clone(), *pdec);
        for old in [0, 1] {
            for data in [0, 1] {
                let mut matches = 0usize;
                let mut outs = Set::new();
                for r in &rules {
                    let mut enabled = true;
                    for a in items(&r["enable"]) {
                        let pid = name(&a["basis"])?;
                        let val = if pid == data_basis {
                            data != 0
                        } else {
                            let missing: Vec<_> = dependencies[pid]
                                .iter()
                                .filter(|n| !regs.contains_key(*n))
                                .map(|s| quoted(s))
                                .collect();
                            if !missing.is_empty() {
                                return Ok(Err(format!(
                                    "OE predicate {pid} has undiscovered dependencies {}",
                                    py_list(missing)
                                )));
                            }
                            match crate::event_expr::Expression::parse(basis[pid])
                                .and_then(|e| e.eval(&regs, &Map::new(), 0))
                            {
                                Ok(v) => v != 0,
                                Err(s) => return Ok(Err(s)),
                            }
                        };
                        if val != (int(&a["polarity"])? != 0) {
                            enabled = false;
                            break;
                        }
                    }
                    if enabled {
                        matches += 1;
                        match out_bit(&r["outcome"], reg, bit, old) {
                            Ok(v) => {
                                outs.insert(v);
                            }
                            Err(s) => return Ok(Err(s)),
                        }
                    }
                }
                let val = match outs.len() {
                    0 => Some(old),
                    1 => outs.first().copied(),
                    _ => None,
                };
                let key = (u8::from(*pdec == 0), data, old);
                let t = truth.entry(st).or_default();
                if let Some(previous) = t.get(&key)
                    && *previous != val
                {
                    bad += 1;
                } else {
                    t.insert(key, val);
                }
                bad += usize::from(outs.len() > 1);
                checks += 1;
                overlaps += usize::from(matches > 1);
            }
        }
    }
    let mut recurrence = Map::new();
    let mut tables = Map::new();
    let functions: [Recurrence; 6] = [
        ("hold", |(_, _, o)| o),
        ("0", |_| 0),
        ("1", |_| 1),
        ("data_predicate", |(_, d, _)| d),
        ("not_data_predicate", |(_, d, _)| 1 - d),
        ("count_zero ? 0 : data_predicate", |(z, d, _)| {
            if z != 0 { 0 } else { d }
        }),
    ];
    for (st, t) in &truth {
        let Some((f, _)) = functions
            .iter()
            .find(|(_, f)| t.iter().all(|(k, v)| Some(f(*k)) == *v))
        else {
            return Ok(Err(format!("no simple OE recurrence fit state={st}")));
        };
        recurrence.insert(format!("state{st}"), f);
        tables.insert(
            st,
            t.iter()
                .map(|((z, d, o), v)| json!({"count_zero":z,"data_predicate":d,"oe":o,"next_oe":v}))
                .collect::<Vec<_>>(),
        );
    }
    if bad > 0 {
        return Ok(Err(format!("counterexamples={bad}")));
    }
    Ok(Ok(
        json!({"version":"bio2rtl-stage7-open-drain-oe-recurrence-generic-v2","status":"PASS","oe_semantic_source":{"register":reg,"bit":bit},
        "fall_event":fall,"fall_source_points":g.falls.len(),"checks":checks,"matching_rule_overlaps":overlaps,"control_state_source_point_counts":counts,"data_predicate_basis":data_basis,
        "decrement_count_source":g.dec,"natural_recurrence":recurrence,"truth_table_by_control_state":tables,"counterexamples":[],"proof_scope":"STRUCTURAL OE-BIT DISCOVERY + RECOVERED CONTROL FACTORIZATION + EXACT FALL SOURCE POINTS + ABSTRACT DATA-SELECT PREDICATE","hardcoded_semantic_register_names":false,
        "inputs":{"phase40_ir_sha256":files.digest("phase40.ir.json")?,"legal_product_sha256":files.digest("legal_product.json")?,"behavioral_quotient_sha256":files.digest("behavioral_quotient.json")?,"control_factorization_sha256":sha256(&files.out.join("control_factorization.json")).map_err(|e|e.to_string())?}}),
    ))
}

pub(super) fn prove(
    g: &Graph,
    phase: &Value,
    snapshot: &Value,
    files: &Files,
) -> Check<Result<Value, String>> {
    let fall = exactly_one(
        g.edges
            .iter()
            .filter(|e| e.from.phase == 'H' && e.to.phase == 'L')
            .map(|e| e.event.as_str())
            .collect::<Set<_>>()
            .into_iter(),
        "fall event",
    )?;
    let bits: Set<_> = array(&phase["scheduler_detectors"])?
        .iter()
        .filter(|r| r["kind"] == "QUALIFIED_INPUT_EDGE")
        .map(|r| int(&r["input_bit"]))
        .collect::<Check<_>>()?;
    let gpio: Set<_> = array(&phase["architectural_registers"])?
        .iter()
        .filter(|r| r["kind"] == "GPIO")
        .map(|r| name(&r["id"]))
        .collect::<Check<_>>()?;
    let mut candidates = Vec::new();
    for r in array(&phase["storage_optimization"]["register_storage"])? {
        let reg = name(&r["register"])?;
        if gpio.contains(reg) {
            for b in items(&r["stored_bits"]).iter().map(int) {
                let b = b?;
                if bits.contains(&b) {
                    candidates.push((reg, u32::try_from(b).map_err(|e| e.to_string())?));
                }
            }
        }
    }
    candidates.sort();
    let mut proven = Vec::new();
    let mut rejected = Vec::new();
    for (reg, bit) in candidates {
        match candidate(
            g,
            phase,
            name(&snapshot["observation_register"])?,
            reg,
            bit,
            files,
            fall,
        )? {
            Ok(v) => proven.push(v),
            Err(s) => rejected.push(format!("(({}, {bit}), {})", quoted(reg), quoted(&s))),
        }
    }
    if proven.is_empty() {
        return Ok(Err(format!(
            "no proven OE recurrence candidate; rejected={}",
            py_list(rejected)
        )));
    }
    Ok(Ok(exactly_one(
        proven.into_iter(),
        "proven OE recurrence candidate",
    )
    .map_err(|_| {
        "ambiguous proven OE recurrence candidates".to_owned()
    })?))
}
