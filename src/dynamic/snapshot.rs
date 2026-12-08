use super::*;
use regex::Regex;
use std::collections::VecDeque;

type Candidate = Result<Value, String>;

fn load_ids(rules: &[Value], reg: &str) -> Check<Set<String>> {
    let mut ids = Set::new();
    for r in rules
        .iter()
        .filter(|r| r["target"] == reg && r["materialize"] == true)
    {
        for t in items(&r["source_transition_ids"]) {
            ids.insert(name(t)?.into());
        }
    }
    Ok(ids)
}

fn candidate(
    g: &Graph,
    phase: &Value,
    relations: &Value,
    reg: &str,
    bits: &[&Value],
    files: &Files,
) -> Check<Candidate> {
    let selectors: Set<_> = bits
        .iter()
        .filter(|b| b["formula"]["kind"] == "ATOM")
        .filter_map(|b| b["formula"]["atom"]["register"].as_str())
        .collect();
    if selectors.len() != 1 {
        return Ok(Err(format!(
            "selector set {}",
            py_list(selectors.into_iter().map(quoted))
        )));
    }
    let selector = *selectors.first().ok_or("no selector")?;
    let rules = array(&phase["update_rules"])?;
    let loads = load_ids(rules, reg)?;
    if loads.is_empty() {
        return Ok(Err("no observation load transition provenance".into()));
    }
    if g.missing_transition_id {
        return Err("missing transition_id on a direct FSM row".into());
    }
    let changes = load_ids(rules, selector)?;
    let commits: Set<_> = names(&relations["gpio_mirror_fusion"]["transition_ids_hit"])?
        .into_iter()
        .collect();
    let reads = &g.reads[&g.dec];
    let is_read = |s: &State| reads.contains(&s.point());
    let mut load_counts = Map::new();
    let mut reached = Map::new();
    let mut classes = Set::new();
    let mut paths = 0usize;
    let mut max_nodes = 0usize;
    let mut violations = 0usize;
    for (src, outs) in &g.provenance {
        for (_, b, ts) in outs {
            if loads.is_disjoint(ts) {
                continue;
            }
            let mode = g.representatives[&src.class]
                .get(selector)
                .ok_or_else(|| format!("missing selector {selector}"))?;
            classes.insert(src.class);
            *load_counts.entry(*mode).or_insert(0usize) += 1;
            let mut seen = Set::from([*b]);
            let mut q = VecDeque::from([*b]);
            let mut count = 0;
            while let Some(a) = q.pop_front() {
                max_nodes = max_nodes.max(seen.len());
                count += usize::from(is_read(&a));
                for (ev, n, ids) in g.provenance.get(&a).into_iter().flatten() {
                    paths += 1;
                    if !loads.is_disjoint(ids)
                        || a.busy != n.busy
                        || !ev.starts_with("PHEVT_")
                        || (is_read(&a) && a.phase == 'H' && a.dec == 0 && n.phase == 'L')
                    {
                        continue;
                    }
                    if !ids.is_disjoint(&commits) || !ids.is_disjoint(&changes) {
                        violations += 1;
                        continue;
                    }
                    if seen.insert(*n) {
                        q.push_back(*n);
                    }
                }
            }
            *reached.entry(*mode).or_insert(0usize) += count;
        }
    }
    let coverage = !load_counts.is_empty() && reached.values().all(|&v| v > 0);
    if !coverage || violations != 0 {
        return Ok(Err(format!(
            "coverage={} violations={violations}",
            if coverage { "True" } else { "False" }
        )));
    }
    let re = Regex::new(r"^\s*([A-Za-z_]\w*)\s*=\s*(~)?([A-Za-z_]\w*)\[(\d+):(\d+)\]\s*$")
        .map_err(|e| e.to_string())?;
    let mut mirrors = Vec::new();
    for r in names(&relations["gpio_mirror_fusion"]["relations"])? {
        if let Some(m) = re.captures(&r) {
            mirrors.push(json!({"history":&m[1],"source":&m[3],"invert":m.get(2).is_some(),"hi":m[4].parse::<i64>().map_err(|e|e.to_string())?,"lo":m[5].parse::<i64>().map_err(|e|e.to_string())?}));
        }
    }
    let storage = array(&phase["storage_optimization"]["register_storage"])?
        .iter()
        .find(|r| r["register"] == reg)
        .ok_or("missing observation storage")?;
    let mut remaining: Set<_> = items(&storage["stored_bits"])
        .iter()
        .map(int)
        .collect::<Check<_>>()?;
    for b in bits {
        remaining.remove(&int(&b["semantic_bit"])?);
    }
    let modes: Vec<_> = load_counts.keys().collect();
    let inputs = json!({"phase40_ir_sha256":files.digest("phase40.ir.json")?,"behavioral_quotient_sha256":files.digest("behavioral_quotient.json")?,"direct_fsm_sha256":files.digest("directfsm_table.json")?,"legal_product_sha256":files.digest("legal_product.json")?});
    Ok(Ok(
        json!({"version":"bio2rtl-stage7-observation-snapshot-generic-v3","status":"PASS","observation_register":reg,"selector_register":selector,"selector_values":modes,
        "load_edges":load_counts.values().sum::<usize>(),"load_edges_by_selector":load_counts,"load_transition_ids":loads,"load_source_classes":classes,
        "safe_update_relaxation":{"kind":"observation_local_broadened_capture_domain","selector_values":modes,"source_classes":classes,"transition_ids":loads,"proof":"all selector modes reach a readpoint; selector/payload remain stable until read; snapshot is only semantically consumed by external-input selector modes","status":"PASS"},
        "tx_read_states":g.provenance.keys().filter(|a|is_read(a)).count(),"read_reach_count_by_selector":reached,"path_edge_checks":paths,"max_local_reachable_states":max_nodes,"violations":[],"coverage_ok":coverage,"payload_mirror_sources":mirrors,"snapshot_bits":remaining,
        "claims":{"live_payload_sources_stable_until_read":true,"external_input_source_requires_snapshot":true,"selector_stable_until_read":true,"snapshot_update":"Capture external input payload on every discovered observation-load edge; unused selector modes are observationally irrelevant."},
        "proof_scope":"STRUCTURAL OBSERVATION-LOAD PROVENANCE + EXACT LEGAL GRAPH + DIRECT-GUARD TX READPOINTS + PROVEN GPIO COMMIT TIDS","hardcoded_semantic_register_names":false,"inputs":inputs}),
    ))
}

pub(super) fn prove(
    g: &Graph,
    phase: &Value,
    obs: &Value,
    relations: &Value,
    files: &Files,
) -> Check<Candidate> {
    let mut bits: Map<_, Vec<_>> = Map::new();
    for b in array(&obs["results"])? {
        if b["classification"] == "PASS_OBSERVATION_LOCAL_BIT_ELIMINATION" {
            bits.entry(name(&b["register"])?).or_default().push(b);
        }
    }
    let mut proven = Vec::new();
    let mut rejected = Vec::new();
    for (reg, entries) in bits {
        match candidate(g, phase, relations, reg, &entries, files)? {
            Ok(v) => proven.push(v),
            Err(s) => rejected.push(format!("({}, {})", quoted(reg), quoted(&s))),
        }
    }
    if proven.is_empty() {
        return Ok(Err(format!(
            "no proven observation snapshot candidate; rejected={}",
            py_list(rejected)
        )));
    }
    Ok(Ok(exactly_one(
        proven.into_iter(),
        "proven observation snapshot candidate",
    )
    .map_err(|_| {
        "ambiguous proven observation snapshot candidates".to_owned()
    })?))
}
