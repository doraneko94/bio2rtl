use super::*;

/// An encoding assigns one number to each connected component. Unused code
/// permutations are equivalent, so enumerate partitions in restricted growth order.
fn partitions(n: usize, k: usize) -> Vec<Vec<usize>> {
    fn extend(codes: &mut [usize], i: usize, used: usize, k: usize, result: &mut Vec<Vec<usize>>) {
        if k - used > codes.len() - i {
            return;
        }
        if i == codes.len() {
            result.push(codes.to_vec());
            return;
        }
        for code in 0..(used + 1).min(k) {
            codes[i] = code;
            extend(codes, i + 1, used.max(code + 1), k, result);
        }
    }
    let mut result = Vec::new();
    extend(&mut vec![0; n], 0, 0, k, &mut result);
    result
}
fn components(
    n: usize,
    edges: &[(String, usize, usize, i64)],
    event: &str,
) -> (Vec<Vec<usize>>, Vec<usize>) {
    let mut neighbours = vec![Vec::new(); n];
    for (ev, a, b, _) in edges {
        if ev == event {
            neighbours[*a].push(*b);
            neighbours[*b].push(*a);
        }
    }
    let mut groups = Vec::new();
    let mut index = vec![usize::MAX; n];
    for start in 0..n {
        if index[start] != usize::MAX {
            continue;
        }
        let i = groups.len();
        let mut stack = vec![start];
        let mut members = Vec::new();
        index[start] = i;
        while let Some(s) = stack.pop() {
            members.push(s);
            for &next in &neighbours[s] {
                if index[next] == usize::MAX {
                    index[next] = i;
                    stack.push(next);
                }
            }
        }
        members.sort_unstable();
        groups.push(members);
    }
    (groups, index)
}
fn latch_candidates(ctx: &Context) -> Result<Vec<String>> {
    let qualify = array(&ctx.phase["scheduler_detectors"])?
        .iter()
        .filter(|d| d["kind"] == "QUALIFIED_INPUT_EDGE")
        .map(|d| name(&d["event_id"]))
        .collect::<Result<Set<_>>>()?;
    let mut latches = Vec::new();
    for r in array(&ctx.phase["storage_optimization"]["register_storage"])? {
        let reg = name(&r["register"])?;
        if r["storage_bits"] != 1
            || !ctx
                .registers
                .get(reg)
                .is_some_and(|a| a["kind"] == "SEMANTIC")
        {
            continue;
        }
        let mut edge_values = Set::new();
        let mut constant = true;
        for rule in array(&ctx.phase["update_rules"])?
            .iter()
            .filter(|x| x["target"] == reg)
        {
            let o = &rule["outcome"];
            if items(o).len() != 2 || o[0] != "CONST" || !matches!(int(&o[1])?, 0 | 1) {
                constant = false;
                break;
            }
            if name(&rule["event_class"])?
                .split('+')
                .any(|k| qualify.contains(k))
            {
                edge_values.insert(int(&o[1])?);
            }
        }
        if constant && edge_values.len() == 2 {
            latches.push(reg.to_owned());
        }
    }
    Ok(latches)
}
struct Encoding {
    rise: Vec<usize>,
    fall: Vec<usize>,
    rbits: u32,
    fbits: u32,
}
fn encode(ri: &[usize], fi: &[usize], phases: &[u8], nr: usize, nf: usize) -> Option<Encoding> {
    let mut choices = Vec::new();
    for kr in 1..=nr {
        for kf in 1..=nf {
            choices.push((
                (usize::BITS - (kr - 1).leading_zeros()) + (usize::BITS - (kf - 1).leading_zeros()),
                kr + kf,
                kr,
                kf,
            ));
        }
    }
    choices.sort_unstable();
    let pairs: Vec<_> = (0..ri.len())
        .flat_map(|a| (a + 1..ri.len()).map(move |b| (a, b)))
        .filter(|&(a, b)| phases[a] & phases[b] != 0)
        .collect();
    let mut best = None;
    let mut best_cost = None;
    for (bits, sum, kr, kf) in choices {
        if best_cost.is_some_and(|score| (bits, sum) > score) {
            break;
        }
        let fs = partitions(nf, kf);
        for r in partitions(nr, kr) {
            let collisions: Vec<_> = pairs
                .iter()
                .filter(|&&(a, b)| r[ri[a]] == r[ri[b]])
                .map(|&(a, b)| (fi[a], fi[b]))
                .collect();
            // Distinct states in the same phase and same rise/fall components
            // can never be distinguished by any fall code.
            if collisions.iter().any(|(a, b)| a == b) {
                continue;
            }
            if let Some(f) = fs
                .iter()
                .find(|f| collisions.iter().all(|(a, b)| f[*a] != f[*b]))
            {
                let e = Encoding {
                    rise: r,
                    fall: f.clone(),
                    rbits: usize::BITS - (kr - 1).leading_zeros(),
                    fbits: usize::BITS - (kf - 1).leading_zeros(),
                };
                if best
                    .as_ref()
                    .is_none_or(|b: &Encoding| (&e.rise, &e.fall) < (&b.rise, &b.fall))
                {
                    best = Some(e);
                    best_cost = Some((bits, sum));
                }
                break;
            }
        }
    }
    best
}

pub(super) fn prove(ctx: &Context, target: Option<&str>, out: &Path) -> Result<Value> {
    let latches = latch_candidates(ctx)?;
    let latch = if let [r] = &latches[..] {
        Some(r.as_str())
    } else {
        None
    };
    let mut regs = Vec::new();
    let mut cols = Vec::new();
    for r in names(&ctx.phase["joint_control_domain"]["core_registers"])? {
        if [target, latch].contains(&Some(&r)) {
            continue;
        }
        let arch = ctx
            .registers
            .get(&r)
            .ok_or_else(|| format!("unknown core register {r}"))?;
        let upper = ctx
            .storage
            .get(&r)
            .map_or(&[][..], |s| items(&s["reachable_values_upper_bound"]));
        if int(&arch["width"])? <= 2
            && upper
                .iter()
                .map(int)
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .max()
                .unwrap_or(0)
                <= 1
        {
            cols.push(ctx.column(&r)?);
            regs.push(r);
        }
    }
    if regs.is_empty() {
        return Ok(
            json!({"status":"N_A","reason":"no residual one-bit control substrate discovered","event_latch_candidates":latches}),
        );
    }
    let pattern = |r: &Vec<i64>| cols.iter().map(|&i| r[i]).collect::<Vec<_>>();
    let patterns: Vec<_> = ctx
        .classes
        .values()
        .map(pattern)
        .collect::<Set<_>>()
        .into_iter()
        .collect();
    if patterns.is_empty() {
        return Ok(
            json!({"status":"N_A","reason":"empty control pattern set","event_latch_candidates":latches}),
        );
    }
    let ids: Map<_, _> = patterns.iter().enumerate().map(|(i, p)| (p, i)).collect();
    let state: Map<_, _> = ctx
        .classes
        .iter()
        .map(|(c, r)| (*c, ids[&pattern(r)]))
        .collect();
    let state_id = |c: i64| {
        state
            .get(&c)
            .copied()
            .ok_or_else(|| format!("missing quotient class {c}"))
    };
    let schema = crate::legal_product::EdgeSchema::new(ctx.legal)?;
    let field = |k: &str| ctx.edge_columns.get(k).copied();
    let event_idx = field("event").ok_or("legal product has no event column")?;
    let mut edges = Vec::new();
    for e in array(&ctx.legal["unique_edges"])? {
        let ev = name(&e[event_idx])?;
        let sample = schema.sample(e, ev)?;
        edges.push((
            ev.to_owned(),
            state_id(ctx.edge(e, "class")?)?,
            state_id(ctx.edge(e, "next_class")?)?,
            sample,
        ));
    }
    let (rg, ri) = components(patterns.len(), &edges, "PHEVT_FALL");
    let (fg, fi) = components(patterns.len(), &edges, "PHEVT_RISE");
    let sn = names(&ctx.legal["state_tuple"])?;
    let column = |k: &str| {
        sn.iter()
            .position(|v| v == k)
            .ok_or_else(|| format!("no legal state field {k}"))
    };
    let (ci, pi) = (column("class")?, column("phase")?);
    let mut phases = vec![0; patterns.len()];
    for s in array(&ctx.legal["states"])? {
        phases[state_id(int(&s[ci])?)?] |= if schema.phase(&s[pi])? == "L" { 1 } else { 2 };
    }
    if rg.len() > 10 || fg.len() > 10 {
        return Ok(
            json!({"status":"N_A","reason":"exact factorization enumeration cap exceeded","rise_components":rg.len(),"fall_components":fg.len()}),
        );
    }
    let Some(e) = encode(&ri, &fi, &phases, rg.len(), fg.len()) else {
        return Ok(
            json!({"status":"N_A","reason":"no phase-factorized encoding satisfies exact reachable-phase injectivity"}),
        );
    };
    let rs: Vec<_> = ri.iter().map(|&i| e.rise[i]).collect();
    let fs: Vec<_> = fi.iter().map(|&i| e.fall[i]).collect();
    let mut collisions: Map<_, Vec<_>> = Map::new();
    let mut rows = Vec::new();
    let mut pairs = Vec::new();
    let mut by_phase = Vec::new();
    for (i, p) in patterns.iter().enumerate() {
        let ph: Vec<_> = [("HIGH", 2), ("LOW", 1)]
            .into_iter()
            .filter(|(_, m)| phases[i] & m != 0)
            .map(|(s, _)| s)
            .collect();
        for label in &ph {
            pairs.push(json!({"state":i,"phase":label}));
        }
        rows.push(json!({"state":i,"pattern":p,"rise_code":rs[i],"fall_code":fs[i],"reachable_phases":ph}));
        by_phase.push(ph);
        collisions.entry((rs[i], fs[i])).or_default().push(i);
    }
    let mut proof = Vec::new();
    for (code, states) in collisions {
        if states.len() > 1 {
            let mut used = 0;
            for &st in &states {
                if used & phases[st] != 0 {
                    return Ok(json!({"status":"N_A","reason":"phase collision proof failed"}));
                }
                used |= phases[st];
            }
            proof.push(json!({"code":code,"states":states,"phases":states.iter().map(|&i|(i,&by_phase[i])).collect::<Map<_,_>>(),"disjoint":true}));
        }
    }
    let total = edges.len();
    let mut counts = Map::new();
    for edge in edges {
        *counts.entry(edge).or_insert(0usize) += 1;
    }
    let transitions:Vec<_>=counts.into_iter().map(|((ev,a,b,s),n)|json!({"event":ev,"source_state":a,"next_state":b,"event_sample":s,"edge_count":n})).collect();
    let bits = e.rbits + e.fbits;
    write_certificate(
        &out.join("control_factorization.json"),
        &json!({"version":"phase-factorized-control-strong-v3-generated","status":"PASS","semantic_mode":"io_edges_event_refinement","control_registers":regs,"patterns":patterns,"state_rows":rows,"semantic_transition_relation":transitions,"semantic_transition_instances":total,"rise_components":rg,"rise_component_codes":e.rise,"fall_components":fg,"fall_component_codes":e.fall,"rise_clocked_bits":e.rbits,"fall_clocked_bits":e.fbits,"total_ff_bits":bits,"rise_preserves_fall_code":true,"fall_preserves_rise_code":true,"collision_phase_ok":true,"collision_phase_proof":proof,"three_ff_search_rejected":bits>3,"reset_code":{"rise_code":rs[0],"fall_code":fs[0]},"phase_reachable_pairs":pairs,"inputs":ctx.inputs}),
    )?;
    Ok(
        json!({"status":"APPLIED","total_ff_bits":bits,"three_ff_rejected":bits>3,"event_latch_candidates":latches}),
    )
}
