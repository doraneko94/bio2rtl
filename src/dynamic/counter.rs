use super::*;
use std::collections::VecDeque;

fn event(g: &Graph, pred: impl Fn(&Edge) -> bool, what: &str) -> Check<String> {
    exactly_one(
        g.edges
            .iter()
            .filter(|e| pred(e))
            .map(|e| e.event.clone())
            .collect::<Set<_>>()
            .into_iter(),
        what,
    )
}

pub(super) fn prove(g: &Graph, files: &Files) -> Check<Value> {
    let rise = event(
        g,
        |e| e.from.phase == 'L' && e.to.phase == 'H',
        "rise event",
    )?;
    let fall = event(
        g,
        |e| e.from.phase == 'H' && e.to.phase == 'L',
        "fall event",
    )?;
    let open = event(g, |e| !e.from.busy && e.to.busy, "frame open event")?;
    let inc_reads = &g.reads[&g.inc];
    let dec_reads = &g.reads[&g.dec];
    let high: Set<_> = dec_reads
        .iter()
        .filter(|(_, phase)| *phase == 'H')
        .map(|(c, _)| *c)
        .collect();
    let seeds: Set<_> = g
        .edges
        .iter()
        .filter(|e| e.event == fall && e.to.dec == g.max && e.from.dec != g.max)
        .map(|e| e.from.class)
        .collect();
    let seed = |a: &str, b: State| a == rise && b.phase == 'H' && seeds.contains(&b.class);
    let exit: Set<_> = g
        .edges
        .iter()
        .filter(|e| e.event == fall && high.contains(&e.from.class) && e.from.dec == 0)
        .map(|e| e.to.point())
        .collect();
    if !exit.is_disjoint(inc_reads) || !exit.is_disjoint(dec_reads) {
        return Err("stale TX-exit low phase intersects counter readpoint".into());
    }
    let control = |s: State| {
        g.controls
            .get(&s.class)
            .copied()
            .ok_or_else(|| format!("unknown class {}", s.class))
    };
    let terminal =
        |a: State, ev: &str, b: State| ev == rise && a.inc == g.max && b.inc == g.max + 1;
    let mut groups = Map::new();
    let mut holds = Set::new();
    for e in &g.edges {
        if terminal(e.from, &e.event, e.to) {
            let p = (control(e.from)?, control(e.to)?);
            *groups.entry(p).or_insert(0usize) += 1;
            if p.0 == p.1 {
                if inc_reads.contains(&e.to.point()) || dec_reads.contains(&e.to.point()) {
                    return Err("terminal hold post-state is a counter readpoint".into());
                }
                holds.insert((e.from, e.event.as_str(), e.to));
            }
        }
    }
    if holds.is_empty() {
        return Err("no terminal same-control hold edge discovered".into());
    }
    let same = exactly_one(
        groups.keys().filter(|(a, b)| a == b),
        "terminal same-control hold group",
    )
    .map_err(|_| "terminal hold control ambiguity".to_string())?;
    let start = *exactly_one(
        g.adjacency
            .keys()
            .filter(|s| s.class == g.reset && !s.busy && s.inc == 0 && s.dec == 0),
        "reset semantic source",
    )
    .map_err(|_| "reset semantic source ambiguity".to_string())?;
    let mut queue = VecDeque::from([(start, 0)]);
    let mut seen = Set::from([(start, 0)]);
    let mut ops = Map::new();
    let mut families: Map<&str, Map<&str, Set<ValueKey>>> = Map::new();
    let mut transitions = 0usize;
    let mut checks = 0usize;
    let mut stale_count = 0usize;
    let mut hold_count = 0usize;
    while let Some((a, pc)) = queue.pop_front() {
        if inc_reads.contains(&a.point()) {
            checks += 1;
            if !(0..=g.max).contains(&a.inc) || pc != a.inc {
                return Err(format!(
                    "INC_READ class={} observed={} expected={}",
                    a.class, pc, a.inc
                ));
            }
        }
        if dec_reads.contains(&a.point()) {
            checks += 1;
            let want = if a.phase == 'H' { (pc + 1) & g.max } else { pc };
            if want != a.dec {
                return Err(format!(
                    "DEC_READ class={} observed={} expected={}",
                    a.class, want, a.dec
                ));
            }
        }
        for (ev, b) in g.adjacency.get(&a).into_iter().flatten() {
            let hold = holds.contains(&(a, ev.as_str(), *b));
            let (npc, op) = if *ev == open {
                (0, "FRAME_RESET")
            } else if seed(ev, *b) {
                (g.max, "TX_EARLY_SEED_MAX")
            } else if *ev == rise && b.phase == 'H' && high.contains(&b.class) {
                ((pc - 1) & g.max, "TX_EARLY_DEC")
            } else if *ev == rise && exit.contains(&a.point()) {
                (0, "TX_EXIT_SYNC_CLEAR")
            } else if hold {
                (pc, "RX_TERMINAL_HOLD_MAX")
            } else if *ev == rise && Some(b.inc) == a.inc.checked_add(1) {
                ((pc + 1) & g.max, "RX_INC_MOD")
            } else {
                (pc, "HOLD")
            };
            transitions += 1;
            *ops.entry(op).or_insert(0usize) += 1;
            let f = families.entry(op).or_default();
            for (key, v) in [
                ("source_control_states", ValueKey::Number(control(a)?)),
                ("next_control_states", ValueKey::Number(control(*b)?)),
                ("source_phases", ValueKey::Text(a.phase.to_string())),
                ("next_phases", ValueKey::Text(b.phase.to_string())),
                ("events", ValueKey::Text(ev.clone())),
            ] {
                f.entry(key).or_default().insert(v);
            }
            if hold {
                hold_count += 1;
                if pc != g.max || npc != g.max {
                    return Err("terminal counter hold proof failed".into());
                }
            }
            if exit.contains(&a.point()) {
                stale_count += 1;
                if pc != g.max {
                    return Err("counter exit synchronization proof failed".into());
                }
            }
            if seen.insert((*b, npc)) {
                queue.push_back((*b, npc));
            }
        }
    }
    let mut sq = VecDeque::from([start]);
    let mut sources = Set::from([start]);
    while let Some(a) = sq.pop_front() {
        for (_, b) in g.adjacency.get(&a).into_iter().flatten() {
            if sources.insert(*b) {
                sq.push_back(*b);
            }
        }
    }
    if sources != seen.iter().map(|(a, _)| *a).collect() {
        return Err("missing source states in shared-counter proof".into());
    }
    let inputs = json!({"phase40_ir_sha256":files.digest("phase40.ir.json")?,"direct_fsm_sha256":files.digest("directfsm_table.json")?,"legal_product_sha256":files.digest("legal_product.json")?});
    let names = json!({"increment_source":g.inc,"decrement_source":g.dec});
    let (inc, dec, max) = (&g.inc, &g.dec, g.max);
    let t = max + 1;
    let shared = json!({
        "version":"bio2rtl-stage7-shared-counter-generic-v2","status":"PASS","semantic_sources":names,
        "source_widths":{inc:g.width+1,dec:g.width},"counter_width":g.width,"max_value":max,"terminal_value":t,
        "readpoints_by_source":g.reads,"semantic_source_states":sources.len(),"semantic_unique_edges":g.edges.len(),"lifted_states":seen.len(),
        "lifted_transition_checks":transitions,"readpoint_checks":checks,"seed_high_classes":seeds,"dec_read_high_classes":high,
        "seed_entry_edge_count":g.edges.iter().filter(|e|seed(&e.event,e.to)).count(),"operation_counts":ops,"missing_source_states":0,"counterexamples":[],
        "operation_families":families,"representation":{"bits":g.width,"increment_view":format!("PC={inc} at all discovered readpoints; terminal {t} represented by PC=0 plus recovered control completion"),"decrement_low_view":format!("PC={dec}"),"decrement_high_view":format!("{dec}=(PC+1) mod {t}"),"clocking":"arithmetic/seed actions retimed to recovered phase-completion rising domain; frame-open event provides reset"},
        "proof_scope":"STRUCTURALLY_DISCOVERED_COUNT_PAIR + DIRECT-FSM GUARD READPOINTS + EXACT LEGAL PRODUCT; NO SEMANTIC REGISTER NAME ASSUMPTIONS","hardcoded_semantic_register_names":false,"inputs":inputs});
    files.save("shared_counter.json", &shared)?;
    files.save("shared_counter_index_projection.json",&json!({"version":"bio2rtl-shared-counter-index-projection-v1","status":"PASS","semantic_count_source":dec,"semantic_count_width":g.width,"physical_counter_width":g.width,"modulus":t,"relations_by_phase":{"L":{"semantic_count":"PC","offset_mod":0},"H":{"semantic_count":"PC_PLUS_1_MOD","offset_mod":1}},"decrement_read_high_classes":high,"readpoint_checks":checks,"counterexamples":[],"proof_anchor":{"shared_counter_status":"PASS","shared_counter_semantic_sources":names,"legal_product_sha256":inputs["legal_product_sha256"]},"hardcoded_semantic_register_names":false}))?;
    files.save("shared_counter_sync_exit.json",&json!({"version":"bio2rtl-stage7-shared-counter-sync-exit-generic-v2","status":"PASS","semantic_sources":names,"tx_exit_low_class_phase":exit,"tx_exit_low_intersection_increment_read":[],"tx_exit_low_intersection_decrement_read":[],"reachable_stale_interval_states":stale_count,"stale_pc_nonmax_counterexamples":[],"stale_pc_non7_counterexamples":[],"operation_counts":ops,"counterexamples":[],"representation":{"final_decrement_fall":format!("PC remains {max}"),"following_phase_rise":"PC synchronously loads 0 before subsequent counter readpoint"},"proof_scope":"STRUCTURALLY_DISCOVERED FINAL-DECREMENT EXIT INTERVAL","hardcoded_semantic_register_names":false,"inputs":inputs}))?;
    let edge_groups: Map<_, _> = groups
        .iter()
        .map(|((a, b), v)| (format!("{a}->{b}"), v))
        .collect();
    files.save("shared_counter_terminal_hold.json",&json!({"version":"bio2rtl-stage7-shared-counter-terminal-hold-generic-v2","status":"PASS","semantic_sources":names,"terminal_same_control_group":same,"terminal_edge_groups":edge_groups,"mismatch_semantic_edges":holds.len(),"mismatch_lifted_cases":hold_count,"mismatch_hold_failures":[],"counterexamples":[],"operation_counts":ops,"physical_consequence":format!("On the structurally discovered terminal reject path shared PC remains {max} through the following high phase; phase-qualified clear may occur after counter/observation state settles."),"proof_scope":"TERMINAL COUNT EDGE + RECOVERED CONTROL-STATE PRESERVATION + NO POST-HIGH COUNTER READPOINT","hardcoded_semantic_register_names":false,"inputs":inputs}))?;
    Ok(
        json!({"sources":[inc,dec],"bits":g.width,"lifted_states":seen.len(),"transition_checks":transitions,"readpoint_checks":checks,"terminal_hold_edges":holds.len()}),
    )
}

#[derive(PartialEq, Eq, Ord, PartialOrd, serde::Serialize)]
#[serde(untagged)]
enum ValueKey {
    Number(usize),
    Text(String),
}
