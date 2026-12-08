use super::*;

fn initial(source: &Value, description: &str) -> Result<i64> {
    let value = &source["initial_value"];
    if value[0] == "CONST"
        && let Ok(v @ (0 | 1)) = int(&value[1])
    {
        return Ok(v);
    }
    Err(format!(
        "UNSUPPORTED non-binary {description} initial state"
    ))
}

pub(super) fn history(
    mut sources: Vec<&Value>,
    detectors: &[Value],
    table: &Table,
) -> Result<Product> {
    sources.sort_by_key(|s| s["id"].as_str());
    let mut names = vec!["class".into()];
    let mut bits = Vec::new();
    let mut start = vec![table.reset];
    let mut history = Vec::new();
    for s in sources {
        let id = name(&s["id"])?;
        let bit = int(&s["input_bit"])?;
        bits.push(bit);
        names.push(id.to_owned());
        start.push(initial(s, "history")?);
        history.push(json!({"id":id,"input_bit":bit}));
    }
    let mut detectors_by_bit = Map::new();
    let mut events = Map::new();
    for d in detectors
        .iter()
        .filter(|d| d["kind"] == "QUALIFIED_INPUT_EDGE")
    {
        let bit = d.get("input_bit").map(int).transpose()?.unwrap_or(-1);
        let event = name(&d["event_id"])?;
        let edge = d["edge"].as_str().unwrap_or("None");
        events.insert(event, json!({"edge":edge,"input_bit":bit}));
        let before = match edge.to_ascii_uppercase().as_str() {
            "RISE" => 0,
            "FALL" => 1,
            _ => continue,
        };
        let mut qualifiers = Vec::new();
        for q in items(&d["qualifiers"])
            .iter()
            .filter(|q| q["source"] == "GPIO_INPUT")
        {
            let qb = q.get("bit").map(int).transpose()?.unwrap_or(-1);
            let level = q.get("level").map(int).transpose()?.unwrap_or(0);
            qualifiers.extend(
                bits.iter()
                    .enumerate()
                    .filter(|(_, b)| **b == qb)
                    .map(|(i, _)| (i + 1, level)),
            );
        }
        detectors_by_bit
            .entry(bit)
            .or_insert_with(Vec::new)
            .push((event, before, qualifiers));
    }
    let graph = Graph::walk(start, |state, g| {
        let code = state[0];
        if table.event(code, "EVENT_FREE").is_some() {
            for nc in table.successors(code, "EVENT_FREE")? {
                let mut next = state.clone();
                next[0] = nc;
                g.edge(state, "EVENT_FREE", next);
            }
        }
        for (i, bit) in bits.iter().enumerate() {
            let Some(matches) = detectors_by_bit.get(bit) else {
                continue;
            };
            for (event, before, quals) in matches {
                if state[i + 1] != *before
                    || quals.iter().any(|&(column, level)| state[column] != level)
                {
                    continue;
                }
                for nc in table.successors(code, event)? {
                    let mut next = state.clone();
                    next[0] = nc;
                    for (j, source) in bits.iter().enumerate() {
                        if source == bit {
                            next[j + 1] = 1 - before;
                        }
                    }
                    g.edge(state, event, next);
                }
            }
        }
        Ok(())
    })?;
    let report = format!(
        concat!(
            "GENERIC EVENT LEGAL PRODUCT\n{}\nstrategy                  : CANONICAL_EDGE_HISTORY_ONLY\n",
            "history sources           : {}\nreachable states          : {}\nreachable classes         : {}\n",
            "raw / unique edges        : {} / {}\nby event                  : {}\nRESULT                    : PASS\n"
        ),
        "=".repeat(88),
        bits.len(),
        graph.states.len(),
        graph.classes(),
        graph.raw(),
        graph.edges.len(),
        graph.counts_text()
    );
    Ok(Product {
        graph,
        version: "legal-generic-event-product-v2",
        model: "CANONICAL_EDGE_HISTORY_ONLY",
        topology: json!({"history_sources":history,"data_events":events}),
        assumptions: &[
            "Canonical edge detectors update only recovered previous-sample history; no polling phase or free-running clock is synthesized.",
            "EVENT_FREE denotes stable tracked input history when that class exists in the proofed direct relation.",
        ],
        edge_tuple: event_columns(&names),
        state_tuple: names,
        unique_event_counts: false,
        report,
    })
}

pub(super) fn qualified(
    phase: &Value,
    data: &Value,
    detectors: &[Value],
    table: &Table,
) -> Result<Product> {
    let phase_id = name(&phase["id"])?;
    let phase_bit = int(&phase["input_bit"])?;
    let data_id = name(&data["id"])?;
    let data_bit = int(&data["input_bit"])?;
    let start = vec![
        table.reset,
        initial(phase, "scheduler")?,
        initial(data, "scheduler")?,
    ];
    let mut by_before = [Vec::new(), Vec::new()];
    for d in detectors
        .iter()
        .filter(|d| d["kind"] == "POLLING_PHASE_COMPLETION" && d["phase_state"] == phase_id)
    {
        if int(&d["input_bit"])? != phase_bit {
            continue;
        }
        let (before, after) = (int(&d["phase_before"])?, int(&d["phase_after"])?);
        if !matches!(before, 0 | 1) || !matches!(after, 0 | 1) {
            return Err("UNSUPPORTED non-binary phase detector".into());
        }
        by_before[before as usize].push((name(&d["event_id"])?, after));
    }
    if by_before.iter().map(Vec::len).sum::<usize>() < 2 {
        return Err("UNSUPPORTED missing phase completion detector pair".into());
    }
    let ([low], [high]) = (by_before[0].as_slice(), by_before[1].as_slice()) else {
        return Err("UNSUPPORTED phase transition fanout".into());
    };
    let phase_events = [low, high];
    let mut levels = Set::new();
    let mut data_events = Map::new();
    for d in detectors
        .iter()
        .filter(|d| d["kind"] == "QUALIFIED_INPUT_EDGE")
    {
        if d.get("input_bit").map(int).transpose()?.unwrap_or(-1) != data_bit {
            continue;
        }
        let mut matches = Vec::new();
        for q in items(&d["qualifiers"])
            .iter()
            .filter(|q| q["source"] == "GPIO_INPUT")
        {
            if int(&q["bit"])? == phase_bit {
                matches.push(q);
            }
        }
        if let [q] = matches.as_slice() {
            levels.insert(int(&q["level"])?);
            data_events.insert(
                name(&d["edge"])?.to_ascii_uppercase(),
                name(&d["event_id"])?,
            );
        }
    }
    let active = levels
        .first()
        .copied()
        .filter(|v| levels.len() == 1 && matches!(v, 0 | 1))
        .ok_or("UNSUPPORTED qualified-edge topology or active phase")?;
    let (Some(&rise), Some(&fall)) = (data_events.get("RISE"), data_events.get("FALL")) else {
        return Err("UNSUPPORTED missing qualified data rise/fall detector pair".into());
    };
    let graph = Graph::walk(start, |state, g| {
        let (code, phase, data) = (state[0], state[1], state[2]);
        let &(event, next_phase) = phase_events[phase as usize];
        let samples: &[i64] = if phase != active && next_phase == active {
            &[0, 1]
        } else {
            std::slice::from_ref(&data)
        };
        for nc in table.successors(code, event)? {
            for &nd in samples {
                g.edge(state, event, vec![nc, next_phase, nd]);
            }
        }
        if phase == active {
            let edge = if data == 0 { rise } else { fall };
            for nc in table.successors(code, edge)? {
                g.edge(state, edge, vec![nc, phase, 1 - data]);
            }
        }
        Ok(())
    })?;
    let report = format!(
        concat!(
            "GENERIC QUALIFIED-EDGE LEGAL PRODUCT\n{}\nphase source / input bit : {} / {}\ndata source / input bit  : {} / {}\n",
            "active phase level       : {}\nreachable states         : {}\nreachable classes        : {}\nraw / unique edges       : {} / {}\nby event                 : {}\nRESULT                   : PASS\n"
        ),
        "=".repeat(88),
        phase_id,
        phase_bit,
        data_id,
        data_bit,
        active,
        graph.states.len(),
        graph.classes(),
        graph.raw(),
        graph.edges.len(),
        graph.counts_text()
    );
    let names = vec!["class".into(), "phase".into(), "sampled_data".into()];
    Ok(Product {
        graph,
        version: "legal-qualified-edge-product-v1",
        model: "RECOVERED_PHASE_AUTOMATON_PLUS_QUALIFIED_EDGE_STABILITY",
        topology: json!({"phase_source":phase_id,"phase_input_bit":phase_bit,"data_history_source":data_id,"data_input_bit":data_bit,
            "active_phase_level":active,"phase_events":{"0":low.0,"1":high.0},"data_events":data_events}),
        assumptions: &[
            "Qualified data edges occur only while their recovered GPIO qualifier is active.",
            "At a phase-completion edge, qualified data is stable; no qualified-data detector fires simultaneously.",
            "While the qualifier is inactive, data may change arbitrarily and is sampled nondeterministically when the active phase begins.",
        ],
        edge_tuple: event_columns(&names),
        state_tuple: names,
        unique_event_counts: false,
        report,
    })
}
