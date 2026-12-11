//! Port graphs over the semantic frontend's event features and observable word cuts.
//! Views describe alternatives at different granularities; only a single view is counted.
use super::*;

#[derive(Clone, Default, Serialize)]
pub(super) struct View {
    pub nodes: BTreeMap<String, Block>,
    pub connections: Vec<Signal>,
}
#[derive(Clone, Serialize)]
pub(super) struct Block {
    pub kind: String,
    pub width: Option<u64>,
    pub spec: Value,
}
#[derive(Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Signal {
    pub from: String,
    pub output: String,
    pub to: String,
    pub input: String,
    pub role: String,
    pub width: u64,
}
impl View {
    fn node(&mut self, id: &str, kind: &str, width: Option<u64>, spec: Value) {
        self.nodes.insert(
            id.into(),
            Block {
                kind: kind.into(),
                width,
                spec,
            },
        );
    }
    fn wire(&mut self, from: &str, output: &str, to: &str, input: &str, role: &str, width: u64) {
        self.connections.push(Signal {
            from: from.into(),
            output: output.into(),
            to: to.into(),
            input: input.into(),
            role: role.into(),
            width,
        });
    }
    fn external(&mut self, id: &str) {
        if !self.nodes.contains_key(id) {
            self.node(
                id,
                if id.starts_with("GPIO") {
                    "GPIO"
                } else {
                    "event source"
                },
                Some(1),
                Value::Null,
            );
        }
    }
}
fn arr(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn source_id(prefix: &str, v: &Value) -> String {
    format!("{prefix}{v}")
}
fn significant(v: &Value) -> u64 {
    let mask = v["variable_mask"].as_u64().unwrap_or(0) | v["fixed_ones"].as_u64().unwrap_or(0);
    u64::from((64 - mask.leading_zeros()).max(1))
}
fn operand(op: &str, i: usize) -> (&'static str, &'static str) {
    match (op, i) {
        ("select", 0) => ("select", "control"),
        ("select", 1) => ("true", "data"),
        ("select", 2) => ("false", "data"),
        ("shl" | "shr" | "sar", 1) => ("distance", "control"),
        (_, 0) => ("a", "data"),
        _ => ("b", "data"),
    }
}

fn features(g: &Value) -> View {
    let mut v = View::default();
    for (id, f) in g["features"].as_object().into_iter().flatten() {
        v.node(
            id,
            f["kind"].as_str().unwrap_or("function"),
            f["width"].as_u64(),
            f.clone(),
        );
    }
    for e in arr(&g["connections"]) {
        let (Some(a), Some(b)) = (e["from"].as_str(), e["to"].as_str()) else {
            continue;
        };
        let role = e["role"].as_str().unwrap_or("data");
        v.external(a);
        v.external(b);
        let bit = e["bit"]
            .as_u64()
            .map_or(String::new(), |k| format!("[{k}]"));
        let label = e["event"].as_str().unwrap_or(role);
        let width = if role.starts_with("capture ") {
            v.nodes[a].width.unwrap_or(1)
        } else {
            1
        };
        let (out, input) = if a.starts_with("GPIO") {
            ("level".into(), format!("{label}{bit}"))
        } else {
            (format!("out{bit}"), label.to_owned())
        };
        v.wire(a, &out, b, &input, role, width);
        if role == "bidirectional_SDA" {
            v.wire(b, "drive low / release", a, "OE", "gpio_enable", 1);
        }
    }
    v
}

fn lower(c: &Value, sampled: bool) -> View {
    let mut v = View::default();
    let clock = if sampled { "Quantum" } else { "retired_read" };
    v.node(clock, "update event", Some(1), Value::Null);
    v.node(
        "start",
        "initialized boundary",
        Some(1),
        json!({"scope":"Recovered seed; startup reachability is assessed separately"}),
    );
    for (id, n) in c["nets"].as_object().into_iter().flatten() {
        let dst = format!("n{id}");
        let op = n["op"].as_str().unwrap();
        v.node(&dst,n["kind"].as_str().unwrap(),Some(significant(n)),json!({"op":op,"value":n["value"],"variable_mask":n["variable_mask"],"fixed_ones":n["fixed_ones"],"sample_edge":c["sample_edges"][id]}));
        for (i, arg) in arr(&n["inputs"]).enumerate() {
            let (port, role) = operand(op, i);
            let src = source_id("n", arg);
            let truth = c["nets"][arg.to_string()]["kind"] == "comparator";
            v.wire(
                &src,
                "value",
                &dst,
                port,
                if truth && role == "data" {
                    "comparison"
                } else {
                    role
                },
                n["operand_widths"][i].as_u64().unwrap_or(32).max(1),
            );
        }
        if op == "previous" {
            let w = source_id("w", &n["value"]);
            v.wire(&w, "Q", &dst, "old", "old_state", significant(n));
        }
        if op == "sample" {
            v.node(
                "gpio_in",
                "sampled GPIO",
                Some(32),
                json!({"pin_mask":n["variable_mask"]}),
            );
            v.wire("gpio_in", "pins", &dst, "sample", "gpio_input", 32);
        }
    }
    for r in arr(&c["storage"]) {
        let w = source_id("w", &r["word"]);
        let bits = r["variable_mask"].as_u64().unwrap_or(0).count_ones();
        v.node(
            &w,
            r["feedback"]
                .as_str()
                .unwrap_or(if arr(&r["write_when"]).next().is_some() {
                    "enabled register"
                } else {
                    "register"
                }),
            Some(u64::from(bits)),
            r.clone(),
        );
        v.wire(
            &source_id("n", &r["write_data"]),
            "value",
            &w,
            "D",
            "data",
            32,
        );
        v.wire(clock, "tick", &w, "update", "event", 1);
        v.wire("start", "seed", &w, "initialize", "initialization", 1);
        for (i, p) in arr(&r["write_when"]).enumerate() {
            v.wire(
                &source_id("n", &p[0]),
                "value",
                &w,
                &format!("enable{i}={}", p[1]),
                "enable",
                1,
            );
        }
        if let Some(p) = r["priority_clear"].as_array() {
            v.wire(
                &source_id("n", &p[0]),
                "value",
                &w,
                &format!("clear={}", p[1]),
                "sync_clear",
                1,
            );
        }
        let role = r["role"].as_str().unwrap_or("");
        if matches!(role, "pad_data" | "pad_enable") {
            v.node(role,role,Some(32),json!({"initial":r["initial"],"publication":"prior Q on update","pin_mask":c["pad_enable"]}));
            v.wire(&w, "Q", role, "published", "prior_publication", 32);
            v.wire(clock, "tick", role, "publish", "event", 1);
            v.wire("start", "seed", role, "initialize", "initialization", 1);
        }
    }
    // Old-bank bits outside the retained state are explicit boundary inputs.
    for w in v
        .connections
        .iter()
        .filter(|e| !v.nodes.contains_key(&e.from))
        .map(|e| e.from.clone())
        .collect::<BTreeSet<_>>()
    {
        v.node(&w, "old state input", Some(32), Value::Null);
    }
    v
}

/// Executable cover of every observed next-state word. State lives in one
/// register bank. A state cell describes the combinational D function of its
/// bound Q, so two matches can never independently commit the same state.
fn functional_netlist(logic: &View, c: &Value) -> View {
    let mut v = logic.clone();
    for r in arr(&c["storage"]).filter(|r| r["preserve_write_bus"] != true) {
        let dst = source_id("w", &r["word"]);
        v.connections.retain(|e| {
            !(e.to == dst && matches!(e.role.as_str(), "data" | "sync_clear" | "enable"))
        });
        let spec = v.nodes.get_mut(&dst).unwrap().spec.as_object_mut().unwrap();
        for split in ["write_data", "write_when", "priority_clear"] {
            spec.remove(split);
        }
        v.wire(&source_id("n", &r["d"]), "value", &dst, "D", "data", 32);
    }
    let selected = arr(&c["groups"]).filter(|g| g["parameters"]["selected"] == true);
    for g in selected {
        let dst = source_id("n", &g["root"]);
        let p = &g["parameters"];
        v.connections.retain(|e| e.to != dst);
        let n = v.nodes.get_mut(&dst).unwrap();
        n.kind = g["kind"].as_str().unwrap().to_owned();
        n.spec["op"] = "functional_cell".into();
        n.spec["cell"] = p["cell"].clone();
        n.spec["equation"] = p["equation"].clone();
        n.spec["state_word"] = p["state_word"].clone();
        if let Some(expansion) = p.get("expansion").filter(|v| v.is_array()) {
            n.spec["expansion"] = expansion.clone();
        }
        if let Some(edge) = p.get("sample_edge").filter(|v| v.is_array()) {
            n.spec["sample_edge"] = edge.clone();
        }
        n.spec["members"] = g["member_nets"].clone();
        for (pin, source) in p["bindings"].as_object().unwrap() {
            let source = source_id("n", source);
            let width = v.nodes[&source].width.unwrap();
            let role = match pin.as_str() {
                "q" => "old_state",
                "event" => "event",
                "clear" => "reset_condition",
                "load" | "sel" | "up" | "down" => "control",
                p if p.starts_with("enable") => "enable",
                _ => "data",
            };
            v.wire(&source, "value", &dst, pin, role, width);
        }
    }
    let mut drivers = BTreeMap::<&str, Vec<&str>>::new();
    for e in &v.connections {
        drivers.entry(&e.to).or_default().push(&e.from);
    }
    let mut pending = v
        .nodes
        .keys()
        .filter(|id| id.starts_with('w') || id.starts_with("pad_"))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let mut live = BTreeSet::new();
    while let Some(k) = pending.pop() {
        if live.insert(k.to_owned())
            && let Some(src) = drivers.get(k)
        {
            pending.extend(src);
        }
    }
    v.nodes.retain(|k, _| live.contains(k));
    v.connections.retain(|e| live.contains(&e.to));
    v
}

// Contract the shared expression DAG at state, input and recognized operator boundaries.
// A path through a selector or guard remains a control dependency in the block view.
fn blocks(logic: &View, c: &Value) -> View {
    let mut v = View::default();
    let mut boundary = BTreeSet::new();
    let mut keep = |id: &str, k: &str, spec: Value, width: Option<u64>| {
        boundary.insert(id.to_string());
        v.node(id, k, width, spec);
    };
    for (id, n) in &logic.nodes {
        if !id.starts_with('n') {
            keep(id, &n.kind, n.spec.clone(), n.width);
        } else if n.kind == "comparator" || n.spec["sample_edge"].is_array() {
            keep(
                id,
                if n.spec["sample_edge"].is_array() {
                    "edge detector"
                } else {
                    "comparator"
                },
                n.spec.clone(),
                n.width,
            );
        }
    }
    for group in arr(&c["groups"]) {
        keep(
            &source_id("n", &group["root"]),
            group["kind"].as_str().unwrap_or("group"),
            group.clone(),
            group["width_bits"].as_u64(),
        );
    }
    let cap = &c["parallel_capture"];
    if let Some(word) = cap["state_word"].as_u64() {
        let id = format!("w{word}");
        if let Some(n) = v.nodes.get_mut(&id) {
            n.kind = "enabled data register".into();
            n.spec["capture"] = cap.clone();
            n.width = Some(arr(&cap["bits"]).count() as u64);
        }
    }
    let mut fanin = BTreeMap::<&str, Vec<&Signal>>::new();
    for e in &logic.connections {
        fanin.entry(&e.to).or_default().push(e);
    }
    for dst in &boundary {
        for input in fanin.get(dst.as_str()).into_iter().flatten() {
            let mut stack = vec![(
                input.from.as_str(),
                input.role.as_str(),
                input.output.as_str(),
            )];
            let mut seen = BTreeSet::new();
            while let Some((src, role, out)) = stack.pop() {
                if !seen.insert((src, role, out)) {
                    continue;
                }
                if boundary.contains(src) {
                    v.wire(
                        src,
                        out,
                        dst,
                        &input.input,
                        role,
                        if src == input.from {
                            input.width
                        } else if matches!(role, "control" | "enable" | "sync_clear") {
                            1
                        } else {
                            logic.nodes[src].width.unwrap_or(32).max(1)
                        },
                    );
                } else {
                    for parent in fanin.get(src).into_iter().flatten() {
                        let r = if parent.role == "control" && role == "data" {
                            "control"
                        } else {
                            role
                        };
                        stack.push((&parent.from, r, &parent.output));
                    }
                }
            }
        }
    }
    v.connections.sort();
    v.connections.dedup();
    v
}
// Aggregate repeated roles only for navigation. Each group's member IDs resolve
// to the individual circuits and their complete connections in functional_blocks.
fn grouped_view(blocks: &View) -> View {
    let mut summary = View::default();
    let mut types = BTreeMap::<&str, Vec<&str>>::new();
    for (id, n) in &blocks.nodes {
        types.entry(&n.kind).or_default().push(id);
    }
    let mut owners = BTreeMap::new();
    for (i, (kind, ids)) in types.into_iter().enumerate() {
        let key = format!("B{}", i + 1);
        let widths = ids
            .iter()
            .map(|id| blocks.nodes[*id].width)
            .collect::<BTreeSet<_>>();
        let uniform = (widths.len() == 1)
            .then(|| *widths.first().unwrap())
            .flatten();
        summary.node(
            &key,
            kind,
            uniform,
            json!({"instances":ids.len(),"member_ids":ids,"widths":widths}),
        );
        for id in ids {
            owners.insert(id, key.clone());
        }
    }
    let mut bundles = BTreeMap::new();
    for e in &blocks.connections {
        *bundles
            .entry((
                &owners[e.from.as_str()],
                &owners[e.to.as_str()],
                e.role.as_str(),
                e.width,
            ))
            .or_insert(0usize) += 1;
    }
    for ((src, dst, role, width), count) in bundles {
        summary.wire(
            src,
            "members",
            dst,
            &format!("{count} connections"),
            role,
            width,
        );
    }
    summary
}
pub(super) fn extract(g: &Value) -> Value {
    let mut overview = features(g);
    let c = g
        .get("circuits")
        .or_else(|| g["evidence"].get("retired_read_circuits"));
    let (logic, blocks) = if let Some(c) = c {
        let logic = lower(
            c,
            g["evidence"]["sample_contract"]["gpio_and_state_update_interval_quantum_ticks"] == 1,
        );
        let blocks = blocks(&logic, c);
        (Some(logic), Some(blocks))
    } else {
        (None, None)
    };
    for (i, reason) in arr(&g["residual"]).enumerate() {
        overview.node(
            &format!("U{}", i + 1),
            "unresolved scope",
            None,
            reason.clone(),
        );
    }
    // The capture recognizer has already traced every output lane to an input
    // and checked the old-state publication. Retain those named lane boundaries.
    if let Some(cap) = c.and_then(|g| g["parallel_capture"].as_object()) {
        let width = arr(&cap["bits"]).count() as u64;
        let id = source_id("w", &cap["state_word"]);
        let clk = if g["evidence"]["sample_contract"]["gpio_and_state_update_interval_quantum_ticks"]
            == 1
        {
            "Quantum"
        } else {
            "retired_read"
        };
        overview.external(clk);
        overview.node(
            "capture-edge",
            "sampled edge detector",
            Some(1),
            json!({"edge":cap["edge"],"initial":cap["history"]}),
        );
        overview.node(
            &id,
            "enabled data register",
            Some(width),
            json!({"edge":cap["edge"],"initial":cap["initial"],"capture":cap}),
        );
        overview.node(
            "publish",
            "previous-value publication",
            Some(width),
            json!({"order":"Publish the preceding captured value at the sampled update"}),
        );
        let trigger = source_id("GPIO", &cap["trigger"]);
        overview.external(&trigger);
        overview.wire(&trigger, "level", "capture-edge", "sample", "gpio_input", 1);
        overview.wire(
            clk,
            "tick",
            "capture-edge",
            "sample clock",
            "sample_clock",
            1,
        );
        overview.wire("capture-edge", "detected", &id, "enable", "enable", 1);
        overview.wire(clk, "tick", &id, "update", "sample_clock", 1);
        overview.wire(&id, "Q", "publish", "previous", "prior_publication", width);
        overview.wire(clk, "tick", "publish", "update", "sample_clock", 1);
        for (i, lane) in arr(&cap["bits"]).enumerate() {
            let (src, dst) = (source_id("GPIO", &lane[1]), source_id("GPIO", &lane[0]));
            overview.external(&src);
            overview.external(&dst);
            overview.wire(&src, "level", &id, &format!("D[{i}]"), "data", 1);
            overview.wire("publish", &format!("Q[{i}]"), &dst, "drive", "output", 1);
        }
    }
    let mut event_views = BTreeMap::new();
    for (id, f) in g["features"].as_object().into_iter().flatten() {
        let p = &f["evidence"]["properties"];
        if f["evidence"]["family"] == "edge-sequence" && p["prefix"] == "" {
            let wave = p["cycle"].as_str().unwrap_or("");
            let Some(reset) = p["reset_output"].as_u64() else {
                continue;
            };
            if wave.is_empty()
                || !wave.is_ascii()
                || !(wave.bytes().all(|b| matches!(b, b'0' | b'1')))
            {
                continue;
            }
            let bits = (usize::BITS - (wave.len() - 1).leading_zeros()).max(1) as u64;
            let mut sub = View::default();
            let trigger = format!("GPIO{}", f["input"]);
            sub.external(&trigger);
            sub.node(
                "phase",
                "modulo counter",
                Some(bits),
                json!({"edge":f["edge"],"initial":0,"modulus":wave.len()}),
            );
            sub.node(
                "decode",
                "phase decoder",
                Some(1),
                json!({"initial":reset,"output_after_each_edge":wave,"phase_zero_output":wave.as_bytes()[wave.len()-1]-b'0',"reset_output_before_first_edge":reset}),
            );
            sub.wire(
                &trigger,
                "level",
                "phase",
                f["edge"].as_str().unwrap_or("active edge"),
                "event",
                1,
            );
            sub.wire("phase", "Q", "decode", "phase", "data", bits);
            if Some(b'0' + reset as u8) != wave.bytes().last() {
                sub.node(
                    "active",
                    "first edge seen",
                    Some(1),
                    json!({"initial":0,"next":1,"edge":f["edge"]}),
                );
                sub.wire(&trigger, "level", "active", "set on edge", "event", 1);
                sub.wire(
                    "active",
                    "Q",
                    "decode",
                    "use reset output until first edge",
                    "control",
                    1,
                );
            }
            for pin in f["outputs"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(pin, _)| format!("GPIO{pin}"))
            {
                sub.external(&pin);
                sub.wire("decode", "value", &pin, "drive", "output", 1);
            }
            event_views.insert(id, sub);
        }
    }
    let mut expansions = BTreeMap::<String, BTreeSet<String>>::new();
    if let Some(logic) = &logic {
        for (id, f) in g["features"].as_object().into_iter().flatten() {
            let e = &f["evidence"];
            let mut words = BTreeSet::new();
            for key in [
                "register",
                "current_register",
                "last_register",
                "latch_register",
            ] {
                words.extend(e[key].as_u64());
            }
            for bit in arr(&e["state_bits_lsb_first"]).filter_map(Value::as_str) {
                if let Some((word, _)) = bit.strip_prefix('x').and_then(|b| b.split_once('[')) {
                    words.extend(word.parse::<u64>().ok());
                }
            }
            for word in words {
                let member = format!("w{word}");
                if logic.nodes.contains_key(&member) {
                    expansions.entry(id.clone()).or_default().insert(member);
                }
            }
        }
    }
    let overview_groups = blocks
        .as_ref()
        .filter(|v| v.nodes.len() > 64)
        .map(grouped_view);
    let default_view = if g["features"].as_object().is_some_and(|v| !v.is_empty())
        || overview.nodes.contains_key("capture-edge")
        || blocks.is_none()
    {
        "overview"
    } else if overview_groups.is_some() {
        "block_groups"
    } else {
        "functional_blocks"
    };
    let executable = c.zip(logic.as_ref()).map(|(c, v)| functional_netlist(v, c));
    json!({"functional_netlist":executable,"view_semantics":{"overview":"Feature summary","functional_blocks":"Transitive dependencies; intermediate operators can be omitted","block_groups":"Inventory only","logic":"Direct operand connections","functional_netlist":"Direct named cell ports and residual word operators. Zero-extended LSB-first word buses, per-output variable masks and fixed ones; simultaneous old-bank reads and previous-Q GPIO publication. Event domain is the one on the register update port."},"default_view":default_view,"block_groups":overview_groups,"event_expansions":event_views,"feature_state_members":expansions,"overview":overview,"functional_blocks":blocks,"logic":logic,"groups":c.map(|c|&c["groups"]),
    "sample_contract":g["evidence"]["sample_contract"],"machine_boundary":{"sample_read_pc":g["evidence"]["read_pc"],"wait_pc":g["evidence"]["wait_pc"],"retirement_events":g["evidence"]["wait_paths"],"observation":g["evidence"]["observation"]},"semantic_model":g["model"],
    "scope":"Views describe the same behavior at alternative levels. Block links express dependencies. Logic ports preserve ordered operands, masks, old Q, guards, clear priority and simultaneous state updates. Register widths count variable bits; masks identify their positions."})
}

/// Board nets are hyperedges: preserve every numbered pin on a shared net, with
/// no inferred driver direction. Packed logical DFFs use their physical alias.
pub(super) fn package_nets(config: &Value) -> Value {
    let rows = &config["assignments"];
    let mut nets = BTreeMap::<String, BTreeSet<String>>::new();
    let mut aliases = BTreeMap::<String, String>::new();
    for a in arr(rows) {
        let Some(unit) = a["unit"].as_str() else {
            continue;
        };
        let b = &a["package_binding"];
        let physical = b["unit"].as_str().unwrap_or(unit);
        if let Some(pins) = a["pins"].as_object() {
            for (pin, net) in pins {
                if let Some(sig) = net.as_str().filter(|n| *n != "NC") {
                    nets.entry(sig.into())
                        .or_default()
                        .insert(format!("{physical}.{pin}"));
                }
            }
            continue;
        }
        // Symbolic pins are retained if the placement has no numbered binding.
        let pin = |role: &str| {
            if let Some(n) = b[role].as_u64() {
                format!("{physical}.{n}")
            } else if let Some(ch) = a["channel"].as_u64() {
                a["part_timing"]["package_channels"][ch as usize - 1][role]
                    .as_u64()
                    .map_or_else(
                        || format!("{physical}.channel{ch}.{role}"),
                        |pin| format!("{physical}.{pin}"),
                    )
            } else {
                format!("{physical}.{role}")
            }
        };
        for role in ["CLK", "D", "CLR_n", "PRE_n"] {
            if b.is_object() && b.get(role).is_none() {
                continue;
            }
            if let Some(n) = a[role].as_str() {
                let key = if n == "Q_n" {
                    format!("{unit}.Q_n")
                } else {
                    n.into()
                };
                nets.entry(key).or_default().insert(pin(role));
            }
        }
        for role in ["Q", "Q_n", "OUT"] {
            aliases.insert(format!("{unit}.{role}"), pin(role));
        }
        aliases.insert(format!("{unit}.Q[0]"), pin("Q"));
        if let Some(x) = a["Q_to_gpio"].as_u64() {
            nets.entry(format!("GPIO{x}")).or_default().insert(pin("Q"));
        }
        if let Some(ch) = a["channel"].as_u64() {
            for bit in a["bio_gpio_to_Q_bit"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(_, v)| v.as_u64())
            {
                let name = format!("{unit}.channel{ch}.Q[{bit}]");
                let num = &a["part_timing"]["package_channels"][ch as usize - 1]["Q"][bit as usize];
                if let Some(p) = num.as_u64() {
                    aliases.insert(name, format!("{physical}.{p}"));
                }
            }
        }
    }
    for (net, terminals) in &mut nets {
        if let Some(pin) = aliases.get(net) {
            terminals.insert(pin.clone());
        }
    }
    json!(nets)
}

/// Order only within an evidence tier. SRAM breaks ties as a size indicator,
/// not as a measure of execution speed across instruction sets.
pub(super) fn placements(a: &Value) -> Value {
    let mut sets = [Vec::new(), Vec::new()];
    for (i, c) in arr(&a["configurations"]).enumerate() {
        let devices = c["devices"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(p, _)| {
                arr(&a["catalog_profiles"]).find(|d| {
                    d["part"] == p.as_str()
                        && d["class"].as_str().is_some_and(|k| k.starts_with("MCU"))
                })
            })
            .collect::<Vec<_>>();
        let row = arr(&a["prototype_choices"])
            .find(|r| r["configuration_index"].as_u64() == Some(i as u64));
        let timing = row.map(|r| &r["selection_basis"]).and_then(Value::as_str);
        let event_coverage = c["assessment"]["qualified_event_output_coverage"] == true;
        let tier = match () {
            _ if (!event_coverage && c["assessment"]["initialized_output_coverage"] != true)
                || c["status"] == "NO MATCH" =>
            {
                4
            }
            _ if c["package_paths"]["zero_skew_hold_closed"] == false
                || matches!(
                    timing,
                    Some(
                        "Configured sample rate exceeds modeled capacity"
                            | "Recovered period cannot be set on this timer grid"
                    )
                ) =>
            {
                3
            }
            _ if timing == Some("Source sample throughput covered") => 0,
            _ if row.is_some_and(|r| r["modeled_sample_ceiling_hz"].as_u64().is_some()) => 1,
            _ => 2,
        };
        let max_ram = devices
            .iter()
            .filter_map(|d| d["silicon"]["sram_bytes"].as_u64())
            .max();
        let key = (
            tier,
            c["chip_count"].as_u64().unwrap_or(u64::MAX),
            max_ram.unwrap_or(u64::MAX),
            i,
        );
        let scope = [
            "source throughput covered",
            "modeled throughput",
            "open timing",
            "timing limitation",
            "partial or unverified coverage",
        ][tier];
        let scope = if event_coverage {
            "Complete on corresponding sample edges; physical timing unverified"
        } else {
            scope
        };
        sets[usize::from(!devices.is_empty())].push((
            key,
            json!({"configuration":i,"scope":scope,"silicon":devices}),
        ));
    }
    let [discrete, mcu] = sets.map(|mut v| {
        v.sort_by_key(|(k, _)| *k);
        v.into_iter().map(|(_, r)| r).collect::<Vec<_>>()
    });
    json!({"discrete":discrete,"microcontrollers":mcu,"order":"Coverage and timing evidence, then package count and installed SRAM. SRAM is a size indicator only; compare different architectures using the per-implementation throughput."})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divider_expansion_preserves_reset_phase_before_first_edge() {
        let g = json!({"features":{"F1":{"kind":"divider","initial":"0","input":7,"edge":"falling","outputs":{"5":0},
            "evidence":{"family":"edge-sequence","properties":{"prefix":"","cycle":"1001","reset_output":0}}}}});
        let a = extract(&g);
        let view = &a["event_expansions"]["F1"];
        assert_eq!(view["nodes"]["phase"]["width"], 2);
        assert_eq!(view["nodes"]["active"]["spec"]["initial"], 0);
        assert_eq!(view["nodes"]["decode"]["spec"]["phase_zero_output"], 1);
        assert_eq!(
            view["nodes"]["decode"]["spec"]["reset_output_before_first_edge"],
            0
        );
        let mut phase = 0;
        let mut active = false;
        let mut previous = true;
        let wave = view["nodes"]["decode"]["spec"]["output_after_each_edge"]
            .as_str()
            .unwrap()
            .as_bytes();
        let mut outputs = Vec::new();
        for level in [
            true, false, false, true, false, true, false, true, false, true, false,
        ] {
            if previous && !level {
                active = true;
                phase = (phase + 1) % wave.len();
            }
            outputs.push(active && wave[(phase + wave.len() - 1) % wave.len()] == b'1');
            previous = level;
        }
        assert_eq!(
            outputs,
            [
                false, true, true, true, false, false, false, false, true, true, true
            ]
        );
        assert!(arr(&view["connections"]).any(|e| e["to"] == "phase" && e["input"] == "falling"));
    }
}
