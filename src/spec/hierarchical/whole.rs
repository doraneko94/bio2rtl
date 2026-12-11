//! Connect word-cell outputs and residual operations on one sample clock.
//! A memoized root denotes the combinational D value; previous-word nodes
//! always refer to registered Q, even when another consumer needs both.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Mode<'a> {
    event: Option<&'a Value>,
    optimized: bool,
}
struct Fabric<'a> {
    graph: &'a Circuits,
    parts: &'a [Value],
    plan: Placement,
    extra: Vec<(&'a Value, Wires, usize, usize)>,
    values: BTreeMap<usize, Bus>,
    cuts: BTreeMap<usize, &'a Value>,
    inputs: BTreeSet<usize>,
    regions: Vec<Value>,
    used: Vec<Value>,
    complements: BTreeMap<String, String>,
    optimized: bool,
}

fn device<'a>(parts: &'a [Value], model: &str) -> Option<&'a Value> {
    parts
        .iter()
        .find(|p| allocation::supply(p) && p["resource"]["model"] == model)
}

impl Fabric<'_> {
    fn select(&mut self, s: &str, a: String, b: String) -> String {
        if (a.as_str(), b.as_str()) == ("GND", "3V3") {
            return s.into();
        }
        if a == "3V3" && b == "GND" {
            if let Some(w) = self.complements.get(s) {
                return w.clone();
            }
            let w = self.plan.select(s, a, b);
            self.complements.insert(w.clone(), s.to_owned());
            self.complements.insert(s.to_owned(), w.clone());
            return w;
        }
        self.plan.select(s, a, b)
    }
    fn nonzero(&mut self, x: &Bus) -> String {
        if !self.optimized {
            return x.iter().fold(rail(0), |v, s| self.select(s, v, rail(1)));
        }
        let mut row = x.clone();
        while row.len() > 1 {
            row = row
                .chunks(2)
                .map(|pair| match pair {
                    [a, b] => self.select(a, b.clone(), rail(1)),
                    _ => pair[0].clone(),
                })
                .collect();
        }
        row.pop().unwrap_or_else(|| rail(0))
    }
    fn add(&mut self, root: usize, x: &Bus, y: &Bus, width: usize, sub: bool) -> Option<Bus> {
        let ic = device(self.parts, "binary_full_adder")?;
        let lanes_per_package = ic["resource"]["lanes"].as_u64()? as usize;
        let mut out = Vec::new();
        let mut carry = rail(u32::from(sub));
        while out.len() < width {
            let base = out.len();
            if self.optimized
                && !sub
                && (base..width).all(|i| bit(x, i) == "GND" && bit(y, i) == "GND")
            {
                out.push(carry);
                out.resize(width, rail(0));
                break;
            }
            let a: Bus = (base..base + lanes_per_package)
                .map(|i| bit(x, i))
                .collect();
            let b: Bus = (base..base + lanes_per_package)
                .map(|i| {
                    let s = bit(y, i);
                    if sub {
                        self.select(&s, rail(1), rail(0))
                    } else {
                        s
                    }
                })
                .collect();
            let mut p = pins(ic, &[("VCC", "3V3"), ("GND", "GND"), ("carry_in", &carry)])?;
            let sum: Bus = (base..width.min(base + lanes_per_package))
                .map(|_| self.plan.wire())
                .collect();
            carry = if base + lanes_per_package < width {
                self.plan.wire()
            } else {
                "NC".into()
            };
            p.insert(ic["resource"]["pins"]["carry_out"].as_u64()?, carry.clone());
            lanes(ic, &mut p, "A", &a, "GND")?;
            lanes(ic, &mut p, "B", &b, "GND")?;
            lanes(ic, &mut p, "sum", &sum, "NC")?;
            self.extra.push((ic, p, root, base));
            out.extend(sum);
        }
        Some(out)
    }
    /// A counter has Q and carry pins, but no combinational next-Q pins.
    /// Tokens may pass through pure wiring into a coalesced register only.
    /// The single-driver check rejects any token consumed by another gate.
    fn counter(&mut self, group: &Value, storage: &mut BTreeMap<String, String>) -> Option<()> {
        let ic = device(self.parts, "synchronous_binary_counter")?;
        let params = &group["parameters"];
        let root = group["root"].as_u64()? as usize;
        let word = params["state_word"].as_u64()? as usize;
        let st = self
            .graph
            .storage
            .iter()
            .find(|s| s.word == word && s.d == root)?;
        let limit = u32::try_from(params["max"].as_u64()?).ok()?;
        if st.initial != 0
            || limit == 0
            || limit != st.variable_mask
            || limit & limit.wrapping_add(1) != 0
        {
            return None;
        }
        let q = self.word(params["bindings"]["q"].as_u64()? as usize, 0)?;
        let e = self.word(params["bindings"]["event"].as_u64()? as usize, 0)?;

        let clear = if let Some((k, high)) = st.priority_clear {
            let cond = self.word(k, 0)?;
            let v = self.nonzero(&cond);
            if high {
                self.select(&v, "reset_n".into(), rail(0))
            } else {
                self.select(&v, rail(0), "reset_n".into())
            }
        } else {
            "reset_n".into()
        };
        let size = ic["resource"]["lanes"].as_u64()? as usize;
        let mut carry = rail(1);
        let carries: Bus = q.chunks(size).map(|_| self.plan.wire()).collect();
        let full = q.len() / size;
        let prefix = if full == 0 {
            rail(1)
        } else {
            carries[full - 1].clone()
        };
        let terminal = q[full * size..]
            .iter()
            .fold(prefix, |v, x| self.select(x, rail(0), v));
        let enable = self.select(&terminal, e.first()?.clone(), rail(0));
        for (digit, (chunk, co)) in q.chunks(size).zip(carries).enumerate() {
            let mut w = pins(
                ic,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("CLK", "sample"),
                    ("CLR_n", &clear),
                    ("LOAD_n", "3V3"),
                    ("ENP", &enable),
                    ("ENT", &carry),
                ],
            )?;
            lanes(ic, &mut w, "D", &[], "GND")?;
            lanes(ic, &mut w, "Q", chunk, "NC")?;
            carry = co;
            w.insert(ic["resource"]["pins"]["RCO"].as_u64()?, carry.clone());
            self.extra.push((ic, w, root, digit * size));
        }
        let next: Bus = (0..q.len()).map(|i| format!("future{word}b{i}")).collect();
        storage.extend(next.iter().cloned().zip(q.iter().cloned()));
        self.values.insert(root, next);
        self.used.push(json!({"cell":params["cell"],"root":root,"state_word":word,"q":q,"event":e,"enable":enable,"synchronous_clear_n":clear,"sample":"sample"}));
        Some(())
    }
    fn shift(&mut self, g: &Value, storage: &mut BTreeMap<String, String>) -> Option<()> {
        let ic = device(self.parts, "bidirectional_shift_register")?;
        let p = &g["parameters"];
        let root = g["root"].as_u64()? as usize;
        let word = p["state_word"].as_u64()? as usize;
        let st = self
            .graph
            .storage
            .iter()
            .find(|st| st.d == root && st.word == word)?;
        let q = self.word(p["bindings"]["q"].as_u64()? as usize, 0)?;
        if st.initial != 0
            || st.priority_clear.is_some()
            || q.len() != g["width_bits"].as_u64()? as usize
            || st.variable_mask != u32::MAX >> (32 - q.len())
        {
            return None;
        }
        let mut order = q.clone();
        match p["direction"].as_str()? {
            "left" => (),
            "right" => order.reverse(),
            _ => return None,
        }
        let mut enable = rail(1);
        for &(gate, high) in &st.write_when {
            let v = self.word(gate, 0)?;
            let b = self.nonzero(&v);
            enable = if high {
                self.select(&b, rail(0), enable)
            } else {
                self.select(&b, enable, rail(0))
            };
        }
        let input = p["serial_gpio"].as_u64()? as usize;
        self.inputs.insert(input);
        let mut serial = format!("GPIO{input}");
        let size = ic["resource"]["lanes"].as_u64()? as usize;
        for (digit, chunk) in order.chunks(size).enumerate() {
            let mut w = pins(
                ic,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("CLK", "sample"),
                    ("MR_n", "reset_n"),
                    ("S0", &enable),
                    ("S1", "GND"),
                    ("DSR", &serial),
                    ("DSL", "GND"),
                ],
            )?;
            lanes(ic, &mut w, "D", &[], "GND")?;
            lanes(ic, &mut w, "Q", chunk, "NC")?;
            serial = chunk.last()?.clone();
            self.extra.push((ic, w, root, digit * size));
        }
        // Retain combinational D for receivers that inspect a just-shifted
        // word before its publication. Only the package owns the state.
        let d = self.word(root, 0)?;
        for (data, reg) in d.iter().zip(&q) {
            if storage.insert(data.clone(), reg.clone()).is_some() {
                return None;
            }
        }
        self.used.push(json!({"cell":p["cell"],"root":root,"state_word":word,"q":q,"enable":enable,"direction":p["direction"],"serial_gpio":input}));
        Some(())
    }
    /// Bottom-up compilation starts at one live state D and stops at memoized
    /// buses. Each region lists the previous regions' nets it actually reads.
    fn partitioned(&mut self, root: usize, owner: usize, stage: &mut Value) -> Option<Bus> {
        let mut pending = vec![(root, false)];
        let mut ordered = Vec::new();
        let mut seen = BTreeSet::new();
        while let Some((id, ready)) = pending.pop() {
            if self.values.contains_key(&id) {
                continue;
            }
            if ready {
                ordered.push(id);
                continue;
            }
            if !seen.insert(id) {
                continue;
            }
            pending.push((id, true));
            let deps = self.operands(id)?;
            pending.extend(deps.into_iter().rev().map(|n| (n, false)));
        }
        for chunk in ordered.chunks(32) {
            let local: BTreeSet<_> = chunk.iter().copied().collect();
            let mut inputs = BTreeSet::new();
            for &id in chunk {
                let deps = self.operands(id)?;
                if !deps.iter().all(|k| self.values.contains_key(k)) {
                    return None;
                }
                inputs.extend(deps.into_iter().filter(|k| !local.contains(k)));
                // Count allocated bit nets (shared once) and materialized word
                // values. The cost budget bounds temporary and physical data.
                let cost = self.plan.serial + self.values.len() * 4;
                if cost > 32768 {
                    *stage = self.partial("placement work budget", root, id, cost);
                    return None;
                }
                if self.word(id, 0).is_none() {
                    *stage = self.partial("word lowering", root, id, cost);
                    return None;
                }
            }
            self.regions.push(json!({"state_d_owner":owner,"words":chunk,"input_words":inputs,"last_word":chunk.last(),"allocated_bit_nets_after":self.plan.serial}));
        }
        self.values.get(&root).cloned()
    }

    /// Keep completed buses and their numbered combinational cones for a
    /// partial trial. Future Q wires are boundary inputs with explicit names.
    fn partial(&self, reason: &str, root: usize, next: usize, cost: usize) -> Value {
        let mut packages = Vec::new();
        let numbered = device(self.parts, "positive_d_register").and_then(|bank| {
            bind_core(
                &self.plan.core,
                bank,
                device(self.parts, "common_select_mux")?,
                &mut |ic, role, w| packages.push(json!({"part":ic["part"], "role":role, "pins":w})),
            )
        });
        packages.extend(self.extra.iter().map(|(ic,w,owner,lane)| {
            json!({"part":ic["part"],"pins":w,"root":owner,"first_lane_in_cascade":lane})
        }));
        if let Some(cmp) = device(self.parts, "cascaded_unsigned_compare") {
            packages.extend(
                self.plan
                    .comparisons
                    .iter()
                    .map(|w| json!({"part":cmp["part"],"pins":w})),
            );
        }
        json!({"operation":reason,"root":root,"next_word":next,"operator":self.graph.nets[&next].op,
            "used":cost,"closed_regions":self.regions,"available_buses":self.values,
            "candidate_packages":packages,"core_pins_bound":numbered.is_some(),
            "partial_scope":"Unclosed placement prefix. Q, sample, reset and GPIO are boundary nets. Whole-board equivalence is unproved."})
    }

    // select(g,x+k,x) = x + select(g,k,0) modulo the original word.
    // The old x also feeds the false arm. Rounding and saturation remain outside.
    fn enabled_add(&self, id: usize) -> Option<[usize; 3]> {
        let n = &self.graph.nets[&id];
        if !self.optimized || n.op != "select" || self.cuts.contains_key(&id) {
            return None;
        }
        let &[gate, yes, old] = n.inputs.as_slice() else {
            return None;
        };
        let sum = &self.graph.nets[&yes];
        if sum.op != "add" {
            return None;
        }
        let &[a, b] = sum.inputs.as_slice() else {
            return None;
        };
        let k = if a == old {
            b
        } else if b == old {
            a
        } else {
            return None;
        };
        (self.graph.nets[&k].variable_mask == 0).then_some([gate, old, k])
    }
    fn operands(&self, id: usize) -> Option<Vec<usize>> {
        if let Some(&cut) = self.cuts.get(&id) {
            let g = self
                .graph
                .groups
                .iter()
                .find(|g| g["root"] == id && g["parameters"]["cell"] == cut["cell"])?;
            return g["parameters"]["bindings"]
                .as_object()?
                .values()
                .map(|k| Some(k.as_u64()? as usize))
                .collect();
        }
        if let Some(args) = self.enabled_add(id) {
            return Some(args.to_vec());
        }
        Some(self.graph.nets.get(&id)?.inputs.clone())
    }

    fn word(&mut self, id: usize, depth: usize) -> Option<Bus> {
        if let Some(bus) = self.values.get(&id) {
            return Some(bus.clone());
        }
        if depth > 96 {
            return None;
        }
        let n = &self.graph.nets[&id];
        let width = (32 - (n.variable_mask | n.fixed_ones).leading_zeros()).max(1) as usize;
        let cmp = device(self.parts, "cascaded_unsigned_compare");
        let values = if let Some([gate, old, k]) = self.enabled_add(id) {
            let g = self.word(gate, depth + 1)?;
            let en = self.nonzero(&g);
            let a = self.word(old, depth + 1)?;
            let b = (0..width)
                .map(|i| {
                    if self.graph.nets[&k].fixed_ones >> i & 1 != 0 {
                        en.clone()
                    } else {
                        rail(0)
                    }
                })
                .collect();
            self.add(id, &a, &b, width, false)?
        } else if let Some(&cut) = self.cuts.get(&id) {
            let mut ports = BTreeMap::new();
            let g = self
                .graph
                .groups
                .iter()
                .find(|g| g["root"] == id && g["parameters"]["cell"] == cut["cell"])?;
            for (name, k) in g["parameters"]["bindings"].as_object()? {
                ports.insert(name.clone(), self.word(k.as_u64()? as usize, depth + 1)?);
            }
            let bus = self.plan.lower(&cut["expansion"], &ports, cmp, 12)?;
            self.used.push(json!({"cell":cut["cell"],"state_word":cut["state_word"],"root":id,"ports":ports,"d":bus}));
            bus
        } else {
            let args = n
                .inputs
                .iter()
                .map(|&k| self.word(k, depth + 1))
                .collect::<Option<Vec<_>>>()?;
            match n.op {
                "sample" => (0..width)
                    .map(|i| {
                        if n.variable_mask >> i & 1 == 1 {
                            self.inputs.insert(i);
                        }
                        format!("GPIO{i}")
                    })
                    .collect(),
                "previous" => (0..width)
                    .map(|i| format!("state{}b{i}", n.value.unwrap()))
                    .collect(),
                "literal" => vec![],
                "select" => {
                    let sel = self.nonzero(&args[0]);
                    (0..width)
                        .map(|i| self.select(&sel, bit(&args[2], i), bit(&args[1], i)))
                        .collect()
                }
                "shl" | "shr" | "sar" => {
                    let k = &self.graph.nets[&n.inputs[1]];
                    if k.variable_mask & 31 != 0 {
                        // Each stage conditionally shifts the full old word. A
                        // projection on the final output cannot discard its input.
                        let mut current: Bus = (0..32).map(|i| bit(&args[0], i)).collect();
                        for j in 0..5 {
                            let amount = 1 << j;
                            let sel = bit(&args[1], j);
                            current = (0usize..32)
                                .map(|i| {
                                    let other = match n.op {
                                        "shl" => i
                                            .checked_sub(amount)
                                            .map_or_else(|| rail(0), |k| bit(&current, k)),
                                        "sar" => bit(&current, (i + amount).min(31)),
                                        _ => bit(&current, i + amount),
                                    };
                                    self.select(&sel, current[i].clone(), other)
                                })
                                .collect();
                        }
                        current
                    } else {
                        let shift = (k.fixed_ones & 31) as usize;
                        (0..width)
                            .map(|i| match n.op {
                                "shl" => i
                                    .checked_sub(shift)
                                    .map_or_else(|| rail(0), |j| bit(&args[0], j)),
                                "sar" => bit(&args[0], (i + shift).min(31)),
                                _ => bit(&args[0], i + shift),
                            })
                            .collect()
                    }
                }
                "add" | "sub" => self.add(id, &args[0], &args[1], width, n.op == "sub")?,
                "ltu"
                    if n.inputs.get(1).is_some_and(|k| {
                        self.graph.nets[k].variable_mask == 0 && self.graph.nets[k].fixed_ones == 1
                    }) =>
                {
                    let v = self.nonzero(&args[0]);
                    vec![self.select(&v, rail(1), rail(0))]
                }
                "lts" => {
                    let mut a: Bus = (0..32).map(|i| bit(&args[0], i)).collect();
                    let mut b: Bus = (0..32).map(|i| bit(&args[1], i)).collect();
                    a[31] = self.select(&a[31], rail(1), rail(0));
                    b[31] = self.select(&b[31], rail(1), rail(0));
                    self.plan.lower(
                        &json!(["ltu", "a", "b"]),
                        &BTreeMap::from([("a".into(), a), ("b".into(), b)]),
                        cmp,
                        4,
                    )?
                }
                "ltu" => self.plan.lower(
                    &json!(["ltu", "a", "b"]),
                    &BTreeMap::from([("a".into(), args[0].clone()), ("b".into(), args[1].clone())]),
                    cmp,
                    4,
                )?,
                "either" | "both" => {
                    let x = self.nonzero(&args[0]);
                    let y = self.nonzero(&args[1]);
                    vec![if n.op == "both" {
                        self.select(&x, rail(0), y)
                    } else {
                        self.select(&x, y, rail(1))
                    }]
                }
                "eq" | "ne" | "and" | "or" | "xor" => {
                    let length = if matches!(n.op, "eq" | "ne") {
                        args[0].len().max(args[1].len())
                    } else {
                        width
                    };
                    let result: Bus = (0..length)
                        .map(|i| {
                            let x = bit(&args[0], i);
                            let y = bit(&args[1], i);
                            match n.op {
                                "and" => self.select(&x, rail(0), y),
                                "or" => self.select(&x, y, rail(1)),
                                _ if x == y => rail(0),
                                _ => {
                                    let inv = self.select(&y, rail(1), rail(0));
                                    self.select(&x, y, inv)
                                }
                            }
                        })
                        .collect();
                    if matches!(n.op, "eq" | "ne") {
                        let nz = self.nonzero(&result);
                        vec![if n.op == "eq" {
                            self.select(&nz, rail(1), rail(0))
                        } else {
                            nz
                        }]
                    } else {
                        result
                    }
                }
                _ => return None,
            }
        };
        let bus: Bus = (0..width)
            .map(|i| {
                if n.variable_mask >> i & 1 != 0 {
                    bit(&values, i)
                } else {
                    rail(n.fixed_ones >> i & 1)
                }
            })
            .collect();
        self.values.insert(id, bus.clone());
        Some(bus)
    }
}

pub(in crate::spec) fn configuration(
    c: &Circuits,
    partial: Option<&Value>,
    parts: &[Value],
    clock: &Value,
    direct: Option<&str>,
    diagnostics: &mut Vec<Value>,
) -> Option<Value> {
    if c.pad_enable == Some(0) {
        if direct.is_none() {
            diagnostics.push(json!({"stage":"input contract","constant_output_enable":c.pad_enable,"word_nodes":c.nets.len()}));
        }
        return None;
    }
    let cuts = partial
        .into_iter()
        .flat_map(|p| p["cell_bindings"].as_array().into_iter().flatten())
        .map(|b| Some((b["root"].as_u64()? as usize, b)))
        .collect::<Option<BTreeMap<_, _>>>()?;
    let mut choices = vec![cuts.clone()];
    if !cuts.is_empty() {
        for root in cuts.keys().take(3) {
            let mut trial = cuts.clone();
            trial.remove(root);
            choices.push(trial);
        }
        if cuts.len() > 1 {
            choices.push(BTreeMap::new());
        }
    }
    let mut failures = Vec::new();
    let mut best = None;
    let mut best_cost = (usize::MAX, usize::MAX, u64::MAX, u64::MAX);
    let mut feasible = Vec::new();
    let mut trials = 0;
    for (index, choice) in choices.into_iter().enumerate() {
        trials += 1;
        let omitted: Vec<_> = cuts
            .keys()
            .filter(|k| !choice.contains_key(k))
            .copied()
            .collect();
        let mut stage = Value::Null;
        if let Some(mut cfg) = place(c, parts, clock, direct, choice, &mut stage, Mode::default()) {
            cfg["placement_search"] =
                json!({"trials":index+1,"expanded_by_residual_instead":omitted});
            let rows = cfg["assignments"].as_array()?;
            let cost = (
                rows.len(),
                rows.iter()
                    .flat_map(|p| p["pins"].as_object().into_iter().flat_map(|p| p.values()))
                    .filter(|s| *s != "NC")
                    .count(),
                cfg["fabric_metrics"]["combinational_package_levels"].as_u64()?,
                cfg["fabric_metrics"]["unused_gate_or_mux_channels"].as_u64()?,
            );
            feasible.push(json!({"omitted_roots":omitted, "packages":cost.0,"connected_pins":cost.1,"package_levels":cost.2,"unused_gate_or_mux_channels":cost.3}));
            if cost < best_cost {
                best = Some(cfg);
                best_cost = cost;
            }
            continue;
        }
        if direct.is_none() {
            failures.push(
                json!({"trial":index+1,"omitted_roots":omitted,"first_unclosed_stage":stage}),
            );
        }
    }
    if let Some(mut cfg) = best {
        cfg["placement_search"]["trials"] = json!(trials);
        cfg["placement_search"]["feasible_trials"] = json!(feasible);
        return Some(cfg);
    }
    diagnostics.extend(failures);
    None
}
pub(super) fn place<'a>(
    c: &'a Circuits,
    parts: &'a [Value],
    clock: &Value,
    direct: Option<&str>,
    cuts: BTreeMap<usize, &'a Value>,
    stage: &mut Value,
    mode: Mode,
) -> Option<Value> {
    let event = mode.event;
    let dynamic = c.pad_enable.is_none();
    let oe = c.storage.iter().find(|s| s.role == "pad_enable")?;
    let seed = |i: usize| event.and_then(|e| e[i]["reset"].as_u64()).unwrap_or(0) as u32;
    let mask = c
        .pad_enable
        .unwrap_or(oe.variable_mask | oe.initial | seed(oe.word));
    if mask == 0 {
        return None;
    }
    let mut pad_q = BTreeMap::new();
    let mut drivers = Vec::new();
    let mut f = Fabric {
        graph: c,
        parts,
        plan: Placement::default(),
        cuts,
        extra: vec![],
        values: BTreeMap::new(),
        inputs: BTreeSet::new(),
        regions: Vec::new(),
        used: vec![],
        complements: BTreeMap::new(),
        optimized: mode.optimized,
    };
    let mut storage = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    let mut counter_lanes = BTreeMap::new();
    if let Some(cell) = direct {
        let mut found = false;
        for g in c.groups.iter().filter(|g| g["parameters"]["cell"] == cell) {
            let id = g["root"].as_u64()? as usize;
            if !f.values.contains_key(&id) {
                match cell {
                    "event_saturating_up" => f.counter(g, &mut counter_lanes)?,
                    "serial_shift" => f.shift(g, &mut counter_lanes)?,
                    _ => return None,
                }
                found = true;
            }
        }
        if !found {
            return None;
        }
        storage.clone_from(&counter_lanes);
    }
    for st in &c.storage {
        *stage = json!({"operation":"state binding","word":st.word,"root":st.d,"nodes_visited":f.values.len(),"allocated_signals":f.plan.serial});
        if st.role == "pad_enable" && !dynamic {
            if st.initial != mask || st.variable_mask != 0 || c.nets[&st.d].fixed_ones != mask {
                return None;
            }
            continue;
        }
        if st.initial & st.variable_mask != 0 {
            return None;
        }
        let d = f.partitioned(st.d, st.word, stage)?;
        for i in 0..32 {
            let q = format!("state{}b{i}", st.word);
            let val = if st.variable_mask >> i & 1 != 0 {
                let data = bit(&d, i);
                let state = storage.entry(data).or_insert_with(|| q.clone()).clone();
                if q != state {
                    aliases.insert(q.clone(), state.clone());
                }
                state
            } else {
                rail(st.initial >> i & 1)
            };
            if dynamic && matches!(st.role, "pad_enable" | "pad_data") && mask >> i & 1 != 0 {
                let registered = if event.is_some() {
                    if seed(st.word) >> i & 1 != 0 {
                        f.select(&val, rail(1), rail(0))
                    } else {
                        val
                    }
                } else if matches!(val.as_str(), "3V3" | "GND") {
                    val
                } else {
                    let published = format!("publish{}b{i}", st.word);
                    f.plan.core.storage.push((val, published.clone()));
                    published
                };
                pad_q.insert((st.role, i), registered);
            } else if st.role == "pad_data" && mask >> i & 1 != 0 {
                f.plan.core.publication.push((val, format!("GPIO{i}")))
            }
        }
    }
    // Leaf sample pins outside the read mask were already replaced by rails.
    *stage = json!({"operation":"pad boundary","input_bits":f.inputs,"output_enable":mask,"bound_outputs":f.plan.core.publication.len()});
    if dynamic {
        for i in (0..32).filter(|i| mask >> i & 1 != 0) {
            let en = pad_q.get(&("pad_enable", i))?;
            let disabled = f.select(
                en,
                rail(1),
                if event.is_some() {
                    rail(0)
                } else {
                    "disable".into()
                },
            );
            drivers.push(super::super::fsmd::driver(
                parts,
                pad_q.get(&("pad_data", i))?,
                &disabled,
                &format!("GPIO{i}"),
            )?);
        }
    } else if f.inputs.iter().any(|&i| mask >> i & 1 != 0)
        || f.plan.core.publication.len() != mask.count_ones() as usize
    {
        return None;
    }
    *stage = json!({"operation":"find a functional product or hierarchy"});
    let residual_only =
        !dynamic && f.extra.is_empty() && f.used.is_empty() && f.plan.comparisons.is_empty();
    f.plan.core.storage.extend(
        storage
            .into_iter()
            .filter(|(d, _)| !counter_lanes.contains_key(d)),
    );
    *stage = json!({"operation":"bind residual register, selector and publication pins","visited_word_nodes":f.values.len(),"allocated_signals":f.plan.serial});
    let packed = super::gates::pack(
        &mut f.plan.core,
        parts,
        &f.complements,
        device(parts, "common_select_mux")?["resource"]["lanes"].as_u64()? as usize,
    )?;
    if residual_only
        && !packed
            .iter()
            .any(|(p, _)| p["resource"]["model"] == "active_low_decoder")
    {
        return None;
    }
    let mut cfg = super::super::discrete_capture::bind_clocked(
        &f.plan.core,
        match direct {
            _ if event.is_some() => "Common-clock event controller and registered GPIO",
            Some("event_saturating_up") => "Synchronous counter with wired residual logic",
            Some("serial_shift") => "Shift register with wired residual logic",
            _ => "Functional cells with wired residual logic",
        },
        parts,
        clock,
        event.is_none(),
    )?;
    let mut package = |ic: &Value, pins: Wires, owner: Option<(usize, usize)>| -> Option<()> {
        let name = ic["part"].as_str()?;
        let count = cfg["devices"][name].as_u64().unwrap_or(0) + 1;
        cfg["devices"][name] = json!(count);
        let mut row = json!({"part":name,"unit":format!("{name}#{count}"),"role":ic["resource"]["model"].as_str().unwrap_or("independent gate channels"),"pins":pins});
        if let Some((root, lane)) = owner {
            row["root"] = json!(root);
            row["first_lane_in_cascade"] = json!(lane);
        }
        cfg["assignments"].as_array_mut()?.push(row);
        Some(())
    };
    for (ic, w) in drivers {
        package(ic, w, None)?;
    }
    for (ic, w) in packed {
        package(ic, w, None)?;
    }
    for (ic, pins, root, lane) in f.extra {
        package(ic, pins, Some((root, lane)))?;
    }
    for w in f.plan.comparisons {
        package(device(parts, "cascaded_unsigned_compare")?, w, None)?;
    }
    let rows = cfg["assignments"].as_array_mut()?;
    for row in rows.iter_mut() {
        for pin in row["pins"].as_object_mut()?.values_mut() {
            if let Some(net) = aliases.get(pin.as_str()?) {
                *pin = json!(net);
            }
        }
    }
    let count = rows.len();
    *stage = json!({"operation":"resolve numbered pins and unique drivers","packages":count});
    validate(rows, parts, &f.inputs, mask)?;
    cfg["fabric_metrics"] = super::gates::metrics(rows, parts)?;
    cfg["dynamic_pad_enable"] = json!(dynamic);
    cfg["external_components"][0]["quantity"] = json!(count);
    // Preserve the physical bus at inter-region boundaries. Alias resolution
    // must use the same Q owner as the final numbered package connections.
    let mut boundaries = BTreeSet::new();
    for region in &f.regions {
        boundaries.extend(
            region["input_words"]
                .as_array()?
                .iter()
                .filter_map(Value::as_u64)
                .map(|v| v as usize),
        );
    }
    boundaries.extend(c.storage.iter().map(|s| s.d));
    let mut ports = BTreeMap::new();
    for id in boundaries {
        if let Some(bus) = f.values.get(&id) {
            ports.insert(
                id,
                bus.iter()
                    .map(|n| aliases.get(n).unwrap_or(n))
                    .collect::<Vec<_>>(),
            );
        }
    }
    cfg["region_ports"] = json!(ports);
    cfg["combinational_regions"] = json!(f.regions);
    cfg["integrated_state_cells"] = json!(f.used);
    cfg["shared_registers"] = json!(aliases);
    cfg["residual_word_nets"] = json!(f.values.keys().collect::<Vec<_>>());
    Some(cfg)
}

pub(in crate::spec) fn quality_candidate(
    c: &Circuits,
    parts: &[Value],
    clock: &Value,
    previous: &Value,
) -> Option<Value> {
    let mut stage = Value::Null;
    let mut cfg = place(
        c,
        parts,
        clock,
        None,
        BTreeMap::new(),
        &mut stage,
        Mode {
            event: None,
            optimized: true,
        },
    )?;
    let count = |v: &Value| v["assignments"].as_array().map(Vec::len);
    let depth = |v: &Value| v["fabric_metrics"]["combinational_package_levels"].as_u64();
    if count(&cfg)? >= count(previous)? && depth(&cfg)? >= depth(previous)? {
        return None;
    }
    cfg["implementation"] = json!("Factored arithmetic with shared residual gates");
    cfg["quality_alternative"] = json!({"reference":previous["implementation"],"reference_packages":count(previous),"reference_depth":depth(previous),"scope":"Parallel modular arithmetic, unchanged sample and publication stages; compare physical timing independently."});
    Some(cfg)
}

pub(in crate::spec) fn event_board(
    net: &Value,
    parts: &[Value],
    clock: &Value,
    failures: &mut Vec<Value>,
) -> Option<Value> {
    let (graph, bank) = crate::word_updates::event_bank::lower(net)?;
    let mut stage = Value::Null;
    let Some(mut cfg) = place(
        &graph,
        parts,
        clock,
        None,
        BTreeMap::new(),
        &mut stage,
        Mode {
            event: Some(&bank),
            optimized: true,
        },
    ) else {
        failures.push(json!({"stage":"event register bank","first_unclosed_stage":stage}));
        return None;
    };
    cfg["event_bank"] = bank;
    cfg["logical_scope"] = json!(
        "After source activation and reset, every active sample reads the resolved pads and old history, commits all enabled state together and publishes the new registered data and enable."
    );
    cfg["event_contract"] = json!({"activation":net["activation"],"common_clock":"sample rising edge","input":"Each sample must see the same settled levels as the source event observer. No added synchronizer.","pulse":"To guarantee observing an asynchronous level at unknown phase it must persist longer than a sample period plus the input setup and hold aperture. Both levels of an edge pair must be observed.","simultaneity":"Transitions between samples are visible only through their final levels. Ordered input changes must be separated by an observation if their order matters.","publication":"Settled Q following the same edge, with combinational pad drivers.","source_retirement_timing":"UNKNOWN","physical_timing":"UNKNOWN"});
    Some(cfg)
}

// All catalog pins must be terminated. Every used internal net has one driver.
fn validate(rows: &[Value], parts: &[Value], inputs: &BTreeSet<usize>, pads: u32) -> Option<()> {
    let mut drivers: BTreeSet<String> = ["GND", "3V3", "rset"].map(str::to_owned).into();
    drivers.extend(
        inputs
            .iter()
            .filter(|&&i| pads >> i & 1 == 0)
            .map(|i| format!("GPIO{i}")),
    );
    let mut loads = BTreeSet::new();
    for row in rows {
        let ic = parts.iter().find(|p| p["part"] == row["part"])?;
        let mut gate_pins;
        let pinout = if let Some(supply) = ic["logic_sites"]["supply_pins"].as_object() {
            let sites = ic["logic_sites"]["sites"].as_array()?;
            gate_pins = json!({"VCC":supply["VCC"],"GND":supply["GND"],"A":sites.iter().flat_map(|s|s["inputs"].as_array().into_iter().flatten()).collect::<Vec<_>>(),"Y":sites.iter().map(|s|&s["output"]).collect::<Vec<_>>()});
            if let Some(fixed) = ic["logic_sites"]["fixed_pins"].as_object() {
                gate_pins["strap"] = json!(
                    fixed
                        .keys()
                        .map(|p| p.parse::<u64>().ok())
                        .collect::<Option<Vec<_>>>()?
                );
                for (id, net) in fixed {
                    if row["pins"].get(id)? != net {
                        return None;
                    }
                }
            }
            gate_pins.as_object()?
        } else {
            ic["resource"]["pins"].as_object()?
        };
        let mut seen = BTreeSet::new();
        for (role, ids) in pinout {
            let output = matches!(
                role.as_str(),
                "OUT" | "RESET_n" | "Q" | "Q_n" | "Y" | "result" | "sum" | "carry_out" | "RCO"
            );
            for id in ids
                .as_array()
                .into_iter()
                .flatten()
                .chain(std::iter::once(ids).filter(|n| n.is_u64()))
            {
                let id = id.as_u64()?;
                if !seen.insert(id) {
                    return None;
                }
                let net = row["pins"][id.to_string()].as_str()?;
                if net == "NC" {
                    if !output && role != "DIV" && role != "NC" {
                        return None;
                    }
                    continue;
                }
                if output {
                    if !drivers.insert(net.to_owned()) {
                        return None;
                    }
                } else {
                    loads.insert(net.to_owned());
                }
            }
        }
        if seen.len() != row["pins"].as_object()?.len() {
            return None;
        }
    }
    ((0..32)
        .filter(|i| pads >> i & 1 != 0)
        .all(|i| drivers.contains(&format!("GPIO{i}")))
        && loads.is_subset(&drivers))
    .then_some(())
}
