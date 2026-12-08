//! Sound ternary propagation through the actual synthesized CPU and registered ROM.
//! X denotes either Boolean. Only the one-bit branch predicate is split. Register
//! file data is arbitrary, no counter or CRC state is enumerated.
mod data;
mod prepare;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const X: u8 = 2;
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Op {
    And,
    Or,
    Xor,
    Not,
    Mux,
}
struct Gate {
    op: Op,
    a: usize,
    b: usize,
    s: usize,
    y: usize,
}
struct Network {
    ports: BTreeMap<String, Vec<usize>>,
    inputs: BTreeSet<usize>,
    gates: Vec<Gate>,
    ff: Vec<(usize, usize)>,
    size: usize,
    solver: PathBuf,
    probes: PathBuf,
}
fn id(x: &Value) -> Result<usize> {
    Ok(match x.as_str() {
        Some("0") => 0,
        Some("1") => 1,
        Some("x") => 2,
        Some(_) => return Err("non-Boolean constant".into()),
        None => usize::try_from(x.as_u64().ok_or("invalid signal")?)? + 3,
    })
}
fn solve(op: Op, a: u8, b: u8, s: u8) -> u8 {
    match op {
        Op::And if a == 0 || b == 0 => 0,
        Op::And if a == 1 && b == 1 => 1,
        Op::Or if a == 1 || b == 1 => 1,
        Op::Or if a == 0 && b == 0 => 0,
        Op::Xor if a != X && b != X => a ^ b,
        Op::Not if a != X => a ^ 1,
        Op::Mux if s == 0 || a == b => a,
        Op::Mux if s == 1 => b,
        _ => X,
    }
}
impl Network {
    fn parse(file: &Path, solver: &Path, output: &Path) -> Result<Self> {
        let doc: Value = serde_json::from_slice(&fs::read(file)?)?;
        let m = &doc["modules"]["control"];
        let mut n = Self {
            ports: BTreeMap::new(),
            inputs: BTreeSet::new(),
            gates: vec![],
            ff: vec![],
            size: 3,
            solver: if solver.components().count() > 1 {
                solver.canonicalize()?
            } else {
                solver.to_path_buf()
            },
            probes: output.join("probes"),
        };
        let mut driven = BTreeSet::from([0, 1, 2]);
        for (name, p) in m["ports"].as_object().ok_or("missing ports")? {
            let v = p["bits"]
                .as_array()
                .ok_or("no port bits")?
                .iter()
                .map(id)
                .collect::<Result<Vec<_>>>()?;
            if p["direction"] == "input" {
                for &bit in &v {
                    if bit < 3 || !n.inputs.insert(bit) {
                        return Err("aliased primary input".into());
                    }
                }
                driven.extend(&v);
            }
            n.size = n.size.max(v.iter().max().unwrap() + 1);
            n.ports.insert(name.clone(), v);
        }
        let mut gates = vec![];
        let mut outputs = BTreeSet::new();
        for c in m["cells"].as_object().ok_or("no cells")?.values() {
            let wire = |p: &str| -> Result<usize> {
                let a = c["connections"][p].as_array().ok_or("missing pin")?;
                if a.len() != 1 {
                    return Err("not a scalar pin".into());
                }
                id(&a[0])
            };
            let kind = c["type"].as_str().ok_or("missing type")?;
            let y = if kind == "$_DFF_P_" {
                let q = wire("Q")?;
                let d = wire("D")?;
                if wire("C")? != n.ports["clk"][0] {
                    return Err("multiple clocks".into());
                }
                n.ff.push((q, d));
                driven.insert(q);
                q
            } else {
                let op = match kind {
                    "$_AND_" => Op::And,
                    "$_OR_" => Op::Or,
                    "$_XOR_" => Op::Xor,
                    "$_MUX_" => Op::Mux,
                    "$_NOT_" => Op::Not,
                    _ => return Err(format!("unsupported primitive {kind}").into()),
                };
                let y = wire("Y")?;
                gates.push(Gate {
                    op,
                    a: wire("A")?,
                    b: if matches!(op, Op::Not) { 0 } else { wire("B")? },
                    s: if matches!(op, Op::Mux) { wire("S")? } else { 0 },
                    y,
                });
                y
            };
            if y < 3 || n.inputs.contains(&y) || !outputs.insert(y) {
                return Err("multiply driven signal".into());
            }
            n.size = n.size.max(y + 1);
        }
        while !gates.is_empty() {
            let count = gates.len();
            let mut rest = Vec::new();
            for g in gates {
                if [g.a, g.b, g.s].iter().all(|v| driven.contains(v)) {
                    driven.insert(g.y);
                    n.gates.push(g);
                } else {
                    rest.push(g);
                }
            }
            if rest.len() == count {
                return Err("combinational loop or missing driver".into());
            }
            gates = rest;
        }
        let clock = n.ports["clk"][0];
        if n.ff.iter().any(|(_, d)| !driven.contains(d) || *d == clock)
            || n.gates.iter().any(|g| [g.a, g.b, g.s].contains(&clock))
            || n.ports.values().flatten().any(|b| !driven.contains(b))
        {
            return Err("undriven signal or clock used as data".into());
        }
        Ok(n)
    }
    fn value(&self, signals: &[u8], p: &str) -> Option<u32> {
        self.ports[p].iter().enumerate().try_fold(0, |v, (b, &i)| {
            if signals[i] == X {
                None
            } else {
                Some(v | (u32::from(signals[i]) << b))
            }
        })
    }
    fn tick(&self, q: &[u8], reset: bool, take: u8, hold: u8) -> (Vec<u8>, Vec<u8>) {
        self.tick_response(q, reset, take, hold, X)
    }
    fn tick_response(
        &self,
        q: &[u8],
        reset: bool,
        take: u8,
        hold: u8,
        parked: u8,
    ) -> (Vec<u8>, Vec<u8>) {
        let mut v = vec![X; self.size];
        v[0] = 0;
        v[1] = 1;
        v[self.ports["rst"][0]] = u8::from(reset);
        v[self.ports["take"][0]] = take;
        if let Some(bus) = self.ports.get("memory_hold") {
            v[bus[0]] = hold;
        }
        if let Some(signal) = self.ports.get("parked_dead") {
            v[signal[0]] = parked;
        }
        for (&b, &(wire, _)) in q.iter().zip(&self.ff) {
            v[wire] = b;
        }
        for g in &self.gates {
            v[g.y] = solve(g.op, v[g.a], v[g.b], v[g.s]);
        }
        let next = self.ff.iter().map(|(_, d)| v[*d]).collect();
        (v, next)
    }
}
#[derive(Clone)]
struct PathState {
    q: Vec<u8>,
    cycles: usize,
    take: u8,
    writes: Vec<u32>,
    write_clocks: BTreeSet<usize>,
    choices: Vec<u8>,
    memory: Vec<u8>,
    hold: Option<u8>,
    conditions: BTreeMap<(usize, usize), u8>,
    quiet_since_entry: bool,
    hold_clear_since_entry: bool,
}
#[derive(Debug)]
struct InconclusiveControl {
    reason: &'static str,
    cycles: usize,
}
impl std::fmt::Display for InconclusiveControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} at clock {}", self.reason, self.cycles)
    }
}
impl std::error::Error for InconclusiveControl {}
fn advance(n: &Network, q: Vec<u8>, boot: bool) -> Result<Vec<(u32, PathState)>> {
    let mut queue = vec![PathState {
        q: q.clone(),
        cycles: 0,
        take: X,
        writes: vec![],
        write_clocks: BTreeSet::new(),
        choices: vec![],
        memory: vec![],
        hold: None,
        conditions: BTreeMap::new(),
        quiet_since_entry: true,
        hold_clear_since_entry: true,
    }];
    let mut ends = Vec::new();
    while let Some(mut p) = queue.pop() {
        let parked = n.ports.get("parked_dead").map(|s| (p.cycles, s[0]));
        let selected = parked.and_then(|bit| p.conditions.get(&bit).copied());
        if let Some(key) = parked
            && p.hold == Some(1)
            && selected.is_none()
        {
            for parity in [0, 1] {
                let mut branch = p.clone();
                branch.conditions.insert(key, parity);
                queue.push(branch);
            }
            continue;
        }
        let (v, next) = n.tick_response(
            &p.q,
            false,
            p.take,
            p.hold.unwrap_or(X),
            selected.unwrap_or(X),
        );
        let val = |s: &str| n.value(&v, s);
        let pc = val("pc");
        if p.cycles > 0 {
            let selector = (p.cycles, n.ports["boundary"][0]);
            let boundary =
                val("boundary").or_else(|| p.conditions.get(&selector).copied().map(u32::from));
            if boundary.is_none() {
                for b in data::observation(n, &q, &p, "boundary")? {
                    let mut path = p.clone();
                    path.conditions.insert(selector, b);
                    if let Some(refined) = data::project(n, &q, &path)? {
                        path.q = refined;
                        queue.push(path);
                    }
                }
                continue;
            }
            match boundary {
                Some(1) => {
                    ends.push((pc.ok_or("indeterminate instruction PC")?, p));
                    continue;
                }
                Some(0) => (),
                _ => return Err(format!("indeterminate read boundary {pc:?}, cycle {}, holds {:?}, takes {:?}, signals {:?}",p.cycles,p.memory,p.choices,["valid","addr","predicate","cmp_active"].map(val)).into()),
            }
        }
        if p.hold.is_none() && n.ports.contains_key("memory_hold") {
            if val("hold_required") == Some(0) {
                p.hold = Some(0);
            } else if let Some(bit) = val("halt") {
                p.hold = Some(bit as u8);
            } else {
                // Ternary state merges can lose the correlation between a
                // fetched instruction and the stall it can actually request.
                // Preserve both choices whenever the selected path admits both.
                let required = match val("hold_required") {
                    Some(value) => vec![value as u8],
                    None => data::observation(n, &q, &p, "hold_required")?,
                };
                let choices = match required.as_slice() {
                    [] => continue,
                    [0] => vec![0],
                    [1] => data::observation(n, &q, &p, "halt")?,
                    _ => vec![0, 1],
                };
                for bit in choices {
                    let mut choice = p.clone();
                    choice.hold = Some(bit);
                    queue.push(choice);
                }
                continue;
            }
            queue.push(p);
            continue;
        }
        if p.cycles >= 40 {
            // Ternary branching can admit an inconsistent combination of earlier
            // comparisons and stalls. Only discard paths that SAT proves empty.
            if data::observation(n, &q, &p, "boundary")?.is_empty() {
                continue;
            }
            return Err(InconclusiveControl {
                reason: "No instruction boundary proved from the admitted control-state cube",
                cycles: p.cycles,
            }
            .into());
        }
        let guaranteed = |name: &str, expected: u8| -> Result<bool> {
            if let Some(found) = val(name) {
                return Ok(found == u32::from(expected));
            }
            Ok(data::observation(n, &q, &p, name)?
                .iter()
                .all(|&v| v == expected))
        };
        if !boot && n.ports.contains_key("quantum_stutter") && !guaranteed("quantum_stutter", 1)? {
            return Err(format!(
                "Quantum wait may change the registered bus at PC {pc:?}, clock {}, halt/valid/pending/dead/external/addr = {:?}",
                p.cycles, ["halt","valid","local_read_pending","local_dead","ext_addr","addr"].map(val)
            )
            .into());
        }
        if n.ports.contains_key("resource_quiet")
            && (!guaranteed("resource_quiet", 1)? || !guaranteed("external_request", 0)?)
        {
            return Err(format!("possible resource strobe at {pc:?}, clock {}", p.cycles).into());
        }
        if !guaranteed("trap", 0)? || (val("valid") != Some(0) && val("wstrb") != Some(0)) {
            return Err(format!("possible trap or memory write at {pc:?}").into());
        }
        if n.ports.contains_key("read_inside_image") && !guaranteed("read_inside_image", 1)? {
            return Err(format!(
                "could not prove that every RAM read lies in the host image at {pc:?}"
            )
            .into());
        }
        if !boot && n.ports.contains_key("halt") && !n.ports.contains_key("quantum_stutter") {
            p.hold_clear_since_entry &= guaranteed("halt", 0)?;
        }
        if val("cmp_active") != Some(0) && p.take == X {
            let active = match val("cmp_active") {
                Some(value) => vec![value as u8],
                None => data::observation(n, &q, &p, "cmp_active")?,
            };
            if active.is_empty() {
                continue;
            }
            if active.contains(&1) {
                let choices = match val("predicate") {
                    Some(value) => vec![value as u8],
                    None if active == [1] => data::observation(n, &q, &p, "predicate")?,
                    None => vec![0, 1],
                };
                for bit in choices {
                    let mut choice = p.clone();
                    choice.take = bit;
                    queue.push(choice);
                }
                continue;
            }
        }
        let selector = (p.cycles, n.ports["wen"][0]);
        let write_enable =
            val("wen").or_else(|| p.conditions.get(&selector).copied().map(u32::from));
        if write_enable.is_none() {
            for b in data::observation(n, &q, &p, "wen")? {
                let mut path = p.clone();
                path.conditions.insert(selector, b);
                if let Some(refined) = data::project(n, &q, &path)? {
                    path.q = refined;
                    queue.push(path);
                }
            }
            continue;
        }
        match write_enable {
            Some(1) => {
                if boot && val("wd") != Some(4095) {
                    return Err("wrong or indeterminate initial stack pointer".into());
                }
                let address = match val("wa") {
                    Some(address) => address,
                    None => match data::word_domain(n, &q, &p, "wa")? {
                        data::WordDomain::Empty => continue,
                        data::WordDomain::Constant(address) => address,
                        data::WordDomain::Varies => return Err(InconclusiveControl {
                            reason: "Write address varies within the admitted control-state cube",
                            cycles: p.cycles,
                        }
                        .into()),
                    },
                };
                p.write_clocks.insert(p.cycles);
                p.writes.push(address);
            }
            Some(0) => (),
            _ => {
                return Err(
                    format!("indeterminate write enable for PC {pc:?}, boot {boot}").into(),
                );
            }
        }
        p.quiet_since_entry &=
            n.ports.contains_key("parked_quiet") && val("parked_quiet") == Some(1);
        p.choices.push(p.take);
        p.memory.push(p.hold.take().unwrap_or(0));
        p.take = X;
        p.cycles += 1;
        p.q = next;
        queue.push(p);
    }
    if ends.is_empty() {
        return Err("no admitted instruction exit".into());
    }
    Ok(ends)
}
fn include_state(
    states: &mut BTreeMap<u32, Vec<u8>>,
    todo: &mut VecDeque<u32>,
    to: u32,
    state: Vec<u8>,
) {
    match states.get_mut(&to) {
        None => {
            states.insert(to, state);
            todo.push_back(to);
        }
        Some(old) => {
            let mut changed = false;
            for (o, b) in old.iter_mut().zip(state) {
                if *o != X && *o != b {
                    *o = X;
                    changed = true;
                }
            }
            if changed && !todo.contains(&to) {
                todo.push_back(to);
            }
        }
    }
}

type Durations = BTreeMap<u32, Vec<(u32, usize)>>;

// An unresolved cycle outside the target set has no uniform progress proof
// in this finite control graph. Keep that result separate from a zero bound.
fn time_to(targets: &BTreeSet<u32>, costs: &Durations) -> BTreeMap<u32, usize> {
    let mut bounds: BTreeMap<_, _> = targets.iter().map(|&pc| (pc, 0)).collect();
    loop {
        let before = bounds.len();
        for (&pc, exits) in costs {
            if !bounds.contains_key(&pc)
                && let Some(bound) = next_time(exits, &bounds)
            {
                bounds.insert(pc, bound);
            }
        }
        if before == bounds.len() {
            return bounds;
        }
    }
}

fn next_time(exits: &[(u32, usize)], bounds: &BTreeMap<u32, usize>) -> Option<usize> {
    let mut longest = None;
    for (to, clocks) in exits {
        let time = bounds.get(to)?.checked_add(*clocks)?;
        longest = Some(longest.unwrap_or(0).max(time));
    }
    longest
}

#[test]
fn repeated_reads_count_the_self_edge_and_reject_an_unbounded_detour() {
    let reads = BTreeSet::from([4, 8]);
    let mut edges = BTreeMap::from([
        (0, vec![(4, 3)]),
        (4, vec![(4, 5), (12, 6)]),
        (8, vec![(8, 4)]),
        (12, vec![(8, 7)]),
    ]);
    let bounds = time_to(&reads, &edges);
    assert_eq!(bounds[&0], 3);
    assert_eq!(next_time(&edges[&4], &bounds), Some(13));
    assert_eq!(next_time(&edges[&8], &bounds), Some(4));
    edges.get_mut(&12).unwrap().push((12, 1));
    let bounds = time_to(&reads, &edges);
    assert_eq!(next_time(&edges[&4], &bounds), None);
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|s| s == "prepare") {
        return prepare::run(&args[1..]);
    }
    let (required, additional) = args.split_at_checked(4).ok_or("missing proof arguments")?;
    let free_bus = additional.last().is_some_and(|v| v == "--free-reset-bus");
    let additional = &additional[..additional.len() - usize::from(free_bus)];
    let park_by = match additional {
        [] => None,
        [bound] => Some(bound.parse::<usize>()?),
        _ => return Err("unexpected proof arguments".into()),
    };
    let [file, rule_file, out, exe] = required else {
        return Err("expected scalar.json, instruction rules, result.json".into());
    };
    fs::write(out, "{\"status\":\"INCOMPLETE\"}\n")?;
    let n = Network::parse(
        Path::new(file),
        Path::new(exe),
        Path::new(out).parent().unwrap_or(Path::new(".")),
    )?;
    let rules: Value = serde_json::from_slice(&fs::read(rule_file)?)?;
    let sites = rules["sites"].as_object().ok_or("missing program sites")?;
    if free_bus && !n.ports.contains_key("local_read_pending") {
        return Err("--free-reset-bus requires the registered memory model".into());
    }
    if n.ports.contains_key("quantum_stutter") {
        // Changing the ready response on a held ACLK must not create or remove
        // the very x20 strobe used to select a parked response.
        let mut changing = n.inputs.clone();
        changing.remove(&n.ports["rst"][0]);
        changing.insert(n.ports["local_dead"][0]);
        for g in &n.gates {
            if [g.a, g.b, g.s].iter().any(|v| changing.contains(v)) {
                changing.insert(g.y);
            }
        }
        if n.ports["halt"].iter().any(|v| changing.contains(v)) {
            return Err("x20 strobe depends on a signal that can change while parked".into());
        }
    }
    let mut reset = n.tick(&vec![X; n.ff.len()], true, X, X).1;
    for name in ["local_read_pending", "local_dead"] {
        let Some(port) = n.ports.get(name) else {
            continue;
        };
        // This boundary is an explicit premise for the registered BIO bus.
        // The independent local-ROM lemma starts with all memory state free.
        if let Some(i) = n.ff.iter().position(|(q, _)| *q == port[0]) {
            if !free_bus {
                reset[i] = 0;
            }
        } else {
            return Err("missing registered memory state".into());
        }
    }
    let boot = advance(&n, reset, true)?;
    let boot_clocks = boot
        .iter()
        .map(|(_, p)| p.cycles)
        .max()
        .ok_or("missing boot")?;
    let mut safe_loops = BTreeSet::new();
    let mut hold_clear = BTreeMap::new();
    let mut costs = BTreeMap::new();
    let mut states = BTreeMap::new();
    let mut todo = VecDeque::new();
    for (pc, p) in boot {
        if pc != 0 || p.writes != [2] {
            return Err("invalid stack initialization or initial PC".into());
        }
        include_state(&mut states, &mut todo, pc, p.q);
    }
    let mut edges = BTreeMap::new();
    while let Some(pc) = todo.pop_front() {
        let Some(at) = sites.get(&pc.to_string()) else {
            if let Some(excluded) = rules["excluded"].as_array().and_then(|entries| {
                entries
                    .iter()
                    .find(|entry| entry["pc"].as_u64() == Some(u64::from(pc)))
            }) {
                let result = json!({"status":"UNSUPPORTED", "pc":pc,
                    "word":excluded["word"], "reason":excluded["reason"],
                    "scope":"A reachable instruction has no official retirement rule."});
                fs::write(out, serde_json::to_vec_pretty(&result)?)?;
                return Err(
                    format!("unsupported retirement at {pc:#x}: {}", excluded["reason"]).into(),
                );
            }
            return Err(format!("reachable PC {pc:#x} has no matching instruction rule").into());
        };
        let targets = at["successors"].as_array().ok_or("missing successors")?;
        let expected = at["rd"].as_u64().ok_or("missing destination")? as u32;
        let mut details = Vec::new();
        let ends = match advance(&n, states[&pc].clone(), false) {
            Ok(ends) => ends,
            Err(e) => {
                if let Some(unknown) = e.downcast_ref::<InconclusiveControl>() {
                    let record = json!({"status":"UNKNOWN","pc":pc,"clocks":unknown.cycles,
                        "reason":unknown.reason});
                    fs::write(out, serde_json::to_vec_pretty(&record)?)?;
                }
                return Err(format!("from {pc:#x}: {e}").into());
            }
        };
        // Recompute when a cutpoint cube widens. Stopping at any microcycle
        // is justified only if every externally visible strobe stays quiet.
        hold_clear.insert(pc, ends.iter().all(|(_, path)| path.hold_clear_since_entry));
        safe_loops.remove(&pc);
        if ends.iter().all(|(to, p)| *to == pc && p.quiet_since_entry) {
            safe_loops.insert(pc);
        }
        costs.insert(
            pc,
            ends.iter()
                .map(|(to, p)| (*to, p.cycles))
                .collect::<Vec<_>>(),
        );
        for (to, p) in ends {
            if !targets.contains(&json!(to))
                || (expected == 0 && !p.writes.is_empty())
                || (expected != 0 && p.writes != [expected])
            {
                return Err(format!(
                    "wrong transition at {pc:#x} -> {to:#x}, writes {:?}",
                    p.writes
                )
                .into());
            }
            let mut edge = json!({"to":to,"clocks":p.cycles,"writes":p.writes,"branch_choices":p.choices,"memory_holds":p.memory});
            if n.ports.contains_key("quantum_stutter") {
                edge["write_clocks"] = json!(p.write_clocks);
            }
            details.push(edge);
            include_state(&mut states, &mut todo, to, p.q);
        }
        edges.insert(pc, details);
    }
    let latency = time_to(&safe_loops, &costs);
    let maximum = latency.get(&0).map(|v| v + boot_clocks);
    if let Some(limit) = park_by
        && maximum.is_none_or(|cycles| cycles > limit)
    {
        return Err(
            format!("a quiet loop within {limit} advancing clocks was not established").into(),
        );
    }
    let parking = json!({"quiescent_self_loops":safe_loops,"max_advancing_clocks_from_core_reset_to_quiescent_loop":maximum,"scope":"In the closed loop, any microcycle can be frozen: GPIO, FIFO, events, and Quantum strobes are zero for every admitted state and arbitrary external data. The host must establish the clocked reset and advancing-clock premises."});
    let results = data::prove(
        &n,
        &states,
        &rules,
        Path::new(out).parent().unwrap_or(Path::new(".")),
        exe,
    )?;
    let verified_load_words = n
        .ports
        .get("checked_load_words")
        .map(|bits| {
            bits.iter().enumerate().try_fold(0, |v, (i, id)| {
                if *id > 1 {
                    Err("variable host image extent")
                } else {
                    Ok(v | (*id << i))
                }
            })
        })
        .transpose()?;
    let image_access = verified_load_words.filter(|w| *w>0).map(|words| json!({
        "loaded_bytes":words*4, "status":"PASS",
        "scope":"From the admitted effective reset through every microcycle of the closed instruction graph: every valid registered RAM access selects a loaded word, including lookahead fetched through a valid transfer. No local stores or external requests. Outside data and initial read data are unrestricted except under the separately identified uniform-bank readback lemma."
    }));
    let mut reads = BTreeSet::new();
    for &pc in states.keys() {
        let operands = &sites[&pc.to_string()];
        if ["source1", "source2"]
            .iter()
            .any(|key| operands[key].as_u64() == Some(21))
        {
            reads.insert(pc);
        }
    }
    let until_read = time_to(&reads, &costs);
    let intervals: BTreeMap<_, _> = reads
        .iter()
        .map(|pc| (pc, next_time(&costs[pc], &until_read)))
        .collect();
    let sampling = json!({
        "first_read_from_effective_reset":until_read.get(&0).map(|t|t+boot_clocks),
        "max_clocks_until_next_read_by_read_pc":intervals,
        "scope":"Upper bounds in advancing core clocks between actual operand-read boundaries of instructions using GPIO x21. Maximum over all closed instruction exits, including infeasible combinations. Null means the graph does not establish a finite bound. Excludes host startup, gated-clock stalls, pin synchronizer delay and ACK publication."
    });
    let mut evidence = json!({"scalar_sha256":bio2rtl::file_hash::sha256(Path::new(file))?,
        "rules_sha256":bio2rtl::file_hash::sha256(Path::new(rule_file))?});
    if n.ports.contains_key("quantum_stutter") {
        evidence["parked_bank"] = json!({"status":"PASS","scope":"From each initialized instruction cutpoint. While x20 is held on a gated clock, the registered RAM word, pending bit and external selector are stable. The dead-cycle response may toggle. Both response parities are included on every resumption. The halt strobe depends only on fixed CPU storage and reset. Boot prefix before the first instruction is outside this lemma."});
    }
    if n.ports.contains_key("halt") && !n.ports.contains_key("quantum_stutter") {
        let unresolved: Vec<_> = hold_clear
            .iter()
            .filter(|(_, low)| !**low)
            .map(|(pc, _)| *pc)
            .collect();
        evidence["quantum_hold_during_initialized_execution"] = json!({
            "status": if unresolved.is_empty() { "PASS" } else { "UNKNOWN" },
            "instruction_intervals": hold_clear.len(),
            "not_established_at_pc": unresolved,
            "scope":"Each advancing microcycle of the initialized closed instruction graph with the old image, normal reset released. An interval closes onto the next instruction cutpoint. Excludes image handover and the initial boot prefix."
        });
    }
    if verified_load_words.is_some_and(|words| words > 0) {
        let dir = Path::new(file)
            .parent()
            .ok_or("missing elaboration directory")?;
        evidence["image_sha256"] = json!(bio2rtl::file_hash::sha256(&dir.join("imem.bin"))?);
    }
    // Export the net IDs in the same order as the invariant. Downstream SAT
    // checks the actual DFF outputs against the cube instead of assuming entry.
    let cutpoint_q_order: Vec<_> = n.ff.iter().map(|(q, _)| q - 3).collect();
    let bus = if n.ports.get("uniform_readback").is_some_and(|p| p == &[1]) {
        "Fully loaded uniform bank with a completed read; every address and the RAM output contain the same known word at the effective CPU reset boundary. Response-valid and dead-cycle flops arbitrary. No stores are allowed on reachable execution paths. No proof of host-to-reset handover."
    } else if n.ports.contains_key("resource_quiet") {
        if free_bus {
            "BIO registered fetch/DMA mux, initial CPU and bus flops arbitrary; one effective clocked reset, no idle bus premise. Clock advancing; DMA data and grant arbitrary."
        } else {
            "BIO registered fetch/DMA mux and register-file side effects, initially idle local transaction flops; clock advancing, all DMA data and grant arbitrary. ROM padding policy is recorded by the invoking suite."
        }
    } else {
        "Local registered ROM, continuously advancing clock, arbitrary ROM padding and initial memory flops."
    };
    fs::write(
        out,
        serde_json::to_string_pretty(
            &json!({"status":"PASS","arbitrary_initial_response_flops":free_bus,"evidence":evidence,"parking":parking,"gpio_sampling":sampling,"image_access":image_access,"memory_environment":bus,"data_refinement":results,"scope":"Inductive overapproximation of control at instruction read boundaries on an advancing CPU clock with registered local ROM. Data inputs free. Branch choice ranges over all Boolean comparator values admitted by the cube. Checks progress, possible next PCs and each architectural write strobe/address. Each closed boundary also has a SAT obligation for written data and the successor selected by the actual comparator.","flops":n.ff.len(),"gates":n.gates.len(),"edges":edges,"cutpoint_q_order":cutpoint_q_order,"cutpoints":states}),
        )? + "\n",
    )?;
    Ok(())
}
