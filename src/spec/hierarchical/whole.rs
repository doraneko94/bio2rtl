//! Connect word-cell outputs and residual operations on one sample clock.
//! A memoized root denotes the combinational D value; previous-word nodes
//! always refer to registered Q, even when another consumer needs both.
use super::*;

struct Fabric<'a> {
    graph: &'a Circuits,
    parts: &'a [Value],
    plan: Placement,
    extra: Vec<(&'a Value, Wires, usize, usize)>,
    values: BTreeMap<usize, Bus>,
    cuts: BTreeMap<usize, &'a Value>,
    inputs: BTreeSet<usize>,
    used: Vec<Value>,
    complements: BTreeMap<String, String>,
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
        x.iter().fold(rail(0), |v, s| self.select(s, v, rail(1)))
    }
    fn add(&mut self, root: usize, x: &Bus, y: &Bus, width: usize, sub: bool) -> Option<Bus> {
        let ic = device(self.parts, "binary_full_adder")?;
        let lanes_per_package = ic["resource"]["lanes"].as_u64()? as usize;
        let mut out = Vec::new();
        let mut carry = rail(u32::from(sub));
        while out.len() < width {
            let base = out.len();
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
    fn word(&mut self, id: usize, depth: usize) -> Option<Bus> {
        if let Some(bus) = self.values.get(&id) {
            return Some(bus.clone());
        }
        if depth > 96 || self.values.len() > 256 || self.plan.serial > 384 {
            return None;
        }
        let n = &self.graph.nets[&id];
        let width = (32 - (n.variable_mask | n.fixed_ones).leading_zeros()).max(1) as usize;
        let cmp = device(self.parts, "cascaded_unsigned_compare");
        let values = if let Some(&cut) = self.cuts.get(&id) {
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
                    if k.variable_mask != 0 {
                        return None;
                    }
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
                "add" | "sub" => self.add(id, &args[0], &args[1], width, n.op == "sub")?,
                "ltu"
                    if n.inputs.get(1).is_some_and(|k| {
                        self.graph.nets[k].variable_mask == 0 && self.graph.nets[k].fixed_ones == 1
                    }) =>
                {
                    let v = self.nonzero(&args[0]);
                    vec![self.select(&v, rail(1), rail(0))]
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
    if c.pad_enable.is_none_or(|mask| mask == 0) || c.nets.len() > 256 {
        if direct.is_none() {
            diagnostics.push(json!({"stage":"input contract","constant_output_enable":c.pad_enable,"word_nodes":c.nets.len(),"limit_word_nodes":256}));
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
    for (index, choice) in choices.into_iter().enumerate() {
        let omitted: Vec<_> = cuts
            .keys()
            .filter(|k| !choice.contains_key(k))
            .copied()
            .collect();
        let mut stage = Value::Null;
        if let Some(mut cfg) = place(c, parts, clock, direct, choice, &mut stage) {
            cfg["placement_search"] =
                json!({"trials":index+1,"expanded_by_residual_instead":omitted});
            return Some(cfg);
        }
        if direct.is_none() {
            failures.push(
                json!({"trial":index+1,"omitted_roots":omitted,"first_unclosed_stage":stage}),
            );
        }
    }
    diagnostics.extend(failures);
    None
}
fn place<'a>(
    c: &'a Circuits,
    parts: &'a [Value],
    clock: &Value,
    direct: Option<&str>,
    cuts: BTreeMap<usize, &'a Value>,
    stage: &mut Value,
) -> Option<Value> {
    let mask = c.pad_enable?;
    let mut f = Fabric {
        graph: c,
        parts,
        plan: Placement::default(),
        cuts,
        extra: vec![],
        values: BTreeMap::new(),
        inputs: BTreeSet::new(),
        used: vec![],
        complements: BTreeMap::new(),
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
        if st.role == "pad_enable" {
            if st.initial != mask || st.variable_mask != 0 || c.nets[&st.d].fixed_ones != mask {
                return None;
            }
            continue;
        }
        if st.initial & st.variable_mask != 0 {
            return None;
        }
        let d = f.word(st.d, 0)?;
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
            if st.role == "pad_data" && mask >> i & 1 != 0 {
                f.plan.core.publication.push((val, format!("GPIO{i}")))
            }
        }
    }
    // Leaf sample pins outside the read mask were already replaced by rails.
    *stage = json!({"operation":"pad boundary","input_bits":f.inputs,"output_enable":mask,"bound_outputs":f.plan.core.publication.len()});
    if f.inputs.iter().any(|&i| mask >> i & 1 != 0)
        || f.plan.core.publication.len() != mask.count_ones() as usize
    {
        return None;
    }
    *stage = json!({"operation":"find a functional product or hierarchy"});
    if f.extra.is_empty() && f.used.is_empty() && f.plan.comparisons.is_empty() {
        return None;
    }
    f.plan.core.storage.extend(
        storage
            .into_iter()
            .filter(|(d, _)| !counter_lanes.contains_key(d)),
    );
    *stage = json!({"operation":"bind residual register, selector and publication pins","visited_word_nodes":f.values.len(),"allocated_signals":f.plan.serial});
    let mut cfg = super::super::discrete_capture::bind(
        &f.plan.core,
        match direct {
            Some("event_saturating_up") => "Synchronous counter with wired residual logic",
            Some("serial_shift") => "Shift register with wired residual logic",
            _ => "Functional cells with wired residual logic",
        },
        parts,
        clock,
    )?;
    let mut package = |ic: &Value, pins: Wires, owner: Option<(usize, usize)>| -> Option<()> {
        let name = ic["part"].as_str()?;
        let count = cfg["devices"][name].as_u64().unwrap_or(0) + 1;
        cfg["devices"][name] = json!(count);
        let mut row = json!({"part":name,"unit":format!("{name}#{count}"),"role":ic["resource"]["model"],"pins":pins});
        if let Some((root, lane)) = owner {
            row["root"] = json!(root);
            row["first_lane_in_cascade"] = json!(lane);
        }
        cfg["assignments"].as_array_mut()?.push(row);
        Some(())
    };
    for (ic, pins, root, lane) in f.extra {
        package(ic, pins, Some((root, lane)))?;
    }
    for w in f.plan.comparisons {
        package(device(parts, "cascaded_unsigned_compare")?, w, None)?;
    }
    let rows = cfg["assignments"].as_array_mut()?;
    *stage = json!({"operation":"package count","required":rows.len(),"search_limit":64});
    if rows.len() > 64 {
        return None;
    }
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
    cfg["external_components"][0]["quantity"] = json!(count);
    cfg["integrated_state_cells"] = json!(f.used);
    cfg["shared_registers"] = json!(aliases);
    cfg["residual_word_nets"] = json!(f.values.keys().collect::<Vec<_>>());
    Some(cfg)
}

// All catalog pins must be terminated. Every used internal net has one driver.
fn validate(rows: &[Value], parts: &[Value], inputs: &BTreeSet<usize>, pads: u32) -> Option<()> {
    let mut drivers: BTreeSet<String> = ["GND", "3V3", "rset"].map(str::to_owned).into();
    drivers.extend(inputs.iter().map(|i| format!("GPIO{i}")));
    let mut loads = BTreeSet::new();
    for row in rows {
        let ic = parts.iter().find(|p| p["part"] == row["part"])?;
        let pinout = ic["resource"]["pins"].as_object()?;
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
                    if !output && role != "DIV" {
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
