//! Match the two-leaf Boolean cut of a selector to catalog truth tables.
//! Each output keeps its original net name; a package site has one owner.
use super::*;
type Lane = (String, String, String);
type CutGroups = BTreeMap<(u8, usize), Vec<(Vec<String>, String)>>;
type Channels = BTreeMap<String, Vec<Lane>>;

pub(super) fn cut(
    s: &str,
    f: &str,
    t: &str,
    inverses: &BTreeMap<String, String>,
) -> Option<(u8, Vec<String>)> {
    // Use a canonical representative for complementary nets. Only unfold
    // a complemented data arm when its opposite is also in the cut.
    let signals = [s, f, t];
    let mut leaves = Vec::new();
    for &x in &signals {
        if !matches!(x, "3V3" | "GND")
            && !leaves.contains(&x)
            && !inverses
                .get(x)
                .is_some_and(|y| leaves.contains(&y.as_str()))
        {
            leaves.push(x);
        }
    }
    if !(1..=2).contains(&leaves.len()) {
        return None;
    }
    let mut truth = 0;
    for row in 0..1 << leaves.len() {
        let val = |x: &str| match x {
            "3V3" => true,
            "GND" => false,
            _ => leaves.iter().position(|y| *y == x).map_or_else(
                || {
                    leaves
                        .iter()
                        .position(|y| inverses.get(*y).is_some_and(|n| n == x))
                        .is_some_and(|i| row >> i & 1 == 0)
                },
                |i| row >> i & 1 == 1,
            ),
        };
        if val(if val(s) { t } else { f }) {
            truth |= 1 << row;
        }
    }
    Some((truth, leaves.into_iter().map(str::to_owned).collect()))
}

pub(super) fn pack<'a>(
    plan: &mut PackagePlan,
    parts: &'a [Value],
    complements: &BTreeMap<String, String>,
    mux_width: usize,
) -> Option<Vec<(&'a Value, Wires)>> {
    let decoder = parts
        .iter()
        .find(|ic| allocation::supply(ic) && ic["resource"]["model"] == "active_low_decoder");
    let mut candidate = plan.clone();
    let decoded = decoder.and_then(|part| super::decoder::bind(&mut candidate, part, complements));
    let mut best = pack_gates(plan, parts, complements, mux_width)?;
    if let Some(mut chips) = decoded
        && !chips.is_empty()
    {
        chips.extend(pack_gates(&mut candidate, parts, complements, mux_width)?);
        let count = |p: &PackagePlan, n: usize| {
            n + p
                .selectors
                .values()
                .map(|g| g.len().div_ceil(mux_width))
                .sum::<usize>()
        };
        if count(&candidate, chips.len()) < count(plan, best.len()) {
            *plan = candidate;
            best = chips;
        }
    }
    Some(best)
}

fn pack_gates<'a>(
    plan: &mut PackagePlan,
    parts: &'a [Value],
    complements: &BTreeMap<String, String>,
    mux_width: usize,
) -> Option<Vec<(&'a Value, Wires)>> {
    let mut library = BTreeMap::new();
    for d in parts
        .iter()
        .filter(|d| allocation::supply(d) && d["logic_sites"]["supply_pins"].is_object())
    {
        let sites = d["logic_sites"]["sites"].as_array()?;
        library.insert(
            (
                d["logic_sites"]["fixed_truth"].as_u64()? as u8,
                sites.first()?["inputs"].as_array()?.len(),
            ),
            d,
        );
    }
    let mut best = plan
        .selectors
        .values()
        .map(|v| v.len().div_ceil(mux_width))
        .sum::<usize>();
    let mut winner = None;
    for sparse_only in [true, false] {
        let mut residual = Channels::new();
        let mut groups: CutGroups = BTreeMap::new();
        for (s, lanes) in &plan.selectors {
            for (i, (f, t, y)) in lanes.iter().enumerate() {
                if (!sparse_only || i >= lanes.len() / mux_width * mux_width)
                    && let Some((truth, inputs)) = cut(s, f, t, complements)
                    && library.contains_key(&(truth, inputs.len()))
                {
                    groups
                        .entry((truth, inputs.len()))
                        .or_default()
                        .push((inputs, y.clone()));
                } else {
                    residual
                        .entry(s.clone())
                        .or_default()
                        .push((f.clone(), t.clone(), y.clone()));
                }
            }
        }
        let count = residual
            .values()
            .map(|v| v.len().div_ceil(mux_width))
            .sum::<usize>()
            + groups
                .iter()
                .map(|(k, v)| {
                    v.len()
                        .div_ceil(library[k]["logic_sites"]["sites"].as_array().unwrap().len())
                })
                .sum::<usize>();
        if count < best {
            best = count;
            winner = Some((groups, residual));
        }
    }
    let Some((groups, residual)) = winner else {
        return Some(vec![]);
    };
    let mut packages = Vec::new();
    for (k, channels) in groups {
        let d = library[&k];
        let layout = &d["logic_sites"];
        let sites = layout["sites"].as_array()?;
        for chunk in channels.chunks(sites.len()) {
            let mut w = Wires::from([
                (layout["supply_pins"]["VCC"].as_u64()?, "3V3".into()),
                (layout["supply_pins"]["GND"].as_u64()?, "GND".into()),
            ]);
            if let Some(fixed) = layout["fixed_pins"].as_object() {
                for (id, net) in fixed {
                    w.insert(id.parse().ok()?, net.as_str()?.into());
                }
            }
            for (i, site) in sites.iter().enumerate() {
                for (j, pin) in site["inputs"].as_array()?.iter().enumerate() {
                    w.insert(
                        pin.as_u64()?,
                        chunk.get(i).map_or_else(|| rail(0), |ch| ch.0[j].clone()),
                    );
                }
                w.insert(
                    site["output"].as_u64()?,
                    chunk.get(i).map_or("NC", |ch| ch.1.as_str()).into(),
                );
            }
            packages.push((d, w));
        }
    }
    plan.selectors = residual;
    Some(packages)
}

/// Topological depth in combinational packages. Clocked Q outputs are launch
/// points. Arithmetic digits conservatively depend on their operand and carry pins.
pub(super) fn metrics(rows: &[Value], parts: &[Value]) -> Option<Value> {
    let mut gates: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut part_for = BTreeMap::new();
    let mut net_pins = BTreeMap::new();
    let mut stored = BTreeSet::new();
    let mut registered_arcs = BTreeMap::new();
    let mut uncharacterized = BTreeSet::new();
    let mut used = 0;
    let mut spare = 0;
    for row in rows {
        let ic = parts.iter().find(|p| p["part"] == row["part"])?;
        let res = &ic["resource"];
        let part = row["part"].as_str()?;
        for net in row["pins"].as_object()?.values().filter_map(Value::as_str) {
            if !matches!(net, "3V3" | "GND" | "NC") {
                *net_pins.entry(net).or_insert(0usize) += 1;
            }
        }
        if let Some(timing) = res["timing"].as_object() {
            registered_arcs.insert(part, json!(timing));
        } else if res["max_data_y_ps"].is_u64() {
            registered_arcs.insert(part, json!({"max_data_y_ps":res["max_data_y_ps"],"max_select_y_ps":res["max_select_y_ps"],"min_input_y_ps":res["min_input_y_ps"],"conditions":res["reference"]}));
        } else if !matches!(
            res["model"].as_str(),
            Some("resistor_clock" | "active_low_por")
        ) {
            uncharacterized.insert(part);
        }
        let pin = |id: &Value| row["pins"].get(id.as_u64()?.to_string())?.as_str();
        let role = |s: &str| -> Option<Vec<&str>> {
            let p = res["pins"].get(s)?;
            if let Some(ids) = p.as_array() {
                ids.iter().map(pin).collect()
            } else {
                Some(vec![pin(p)?])
            }
        };
        if matches!(
            res["model"].as_str(),
            Some(
                "positive_d_register"
                    | "synchronous_binary_counter"
                    | "bidirectional_shift_register"
            )
        ) {
            stored.extend(role("Q")?.into_iter().filter(|n| n.starts_with("state")));
        }
        let mut insert = |out, inputs: Vec<_>| {
            if out != "NC" {
                part_for.insert(out, part);
                gates.insert(out, inputs.into_iter().collect());
            }
        };
        if let Some(sites) = ic["logic_sites"]["sites"].as_array() {
            for site in sites {
                let y = pin(&site["output"])?;
                let inputs = site["inputs"]
                    .as_array()?
                    .iter()
                    .map(pin)
                    .collect::<Option<Vec<_>>>()?;
                insert(y, inputs);
                if y == "NC" {
                    spare += 1;
                } else {
                    used += 1;
                }
            }
        } else {
            match res["model"].as_str()? {
                "active_low_decoder" => {
                    let (a, b, e) = (role("A")?, role("B")?, role("enable_n")?);
                    for (j, y) in role("Y")?.into_iter().enumerate() {
                        let i = j / 4;
                        insert(y, vec![a[i], b[i], e[i]]);
                    }
                }
                "common_select_mux" => {
                    let a = role("A")?;
                    let b = role("B")?;
                    let s = role("select")?[0];
                    for (i, y) in role("Y")?.into_iter().enumerate() {
                        insert(y, vec![a[i], b[i], s, role("enable_n")?[0]]);
                        if y == "NC" {
                            spare += 1;
                        } else {
                            used += 1;
                        }
                    }
                }
                "binary_full_adder" | "cascaded_unsigned_compare" => {
                    let sum = res["model"] == "binary_full_adder";
                    let mut inputs = role("A")?;
                    inputs.extend(role("B")?);
                    inputs.extend(role(if sum { "carry_in" } else { "cascade" })?);
                    let mut outputs = role(if sum { "sum" } else { "result" })?;
                    if sum {
                        outputs.extend(role("carry_out")?);
                    }
                    for y in outputs {
                        insert(y, inputs.clone());
                    }
                }
                "tristate_buffer" | "open_drain_buffer" => {
                    // The sense port is the externally resolved pad level. The
                    // local data and OE paths terminate at its output driver.
                    let mut ins = role("A")?;
                    if res["model"] == "tristate_buffer" {
                        ins.extend(role("OE_n")?);
                    }
                    insert(role("Y")?[0], ins);
                }
                "synchronous_binary_counter" => insert(role("RCO")?[0], role("ENT")?),
                "sample_or_toggle"
                | "resistor_clock"
                | "active_low_por"
                | "tristate_output_register"
                | "positive_d_register"
                | "bidirectional_shift_register" => (),
                _ => return None,
            }
        }
    }
    let mut users: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut left = BTreeMap::new();
    let mut depth = BTreeMap::new();
    let mut ready = Vec::new();
    for (&y, inputs) in &gates {
        let mut deps = 0;
        for &x in inputs.iter().filter(|x| gates.contains_key(**x)) {
            users.entry(x).or_default().push(y);
            deps += 1;
        }
        left.insert(y, deps);
        depth.insert(y, 1);
        if deps == 0 {
            ready.push(y);
        }
    }
    let mut parent = BTreeMap::new();
    let mut done = 0;
    while let Some(x) = ready.pop() {
        done += 1;
        let next = depth[x] + 1;
        for &y in users.get(x).into_iter().flatten() {
            let d = depth.get_mut(y)?;
            if *d < next {
                *d = next;
                parent.insert(y, x);
            }
            let count = left.get_mut(y)?;
            *count -= 1;
            if *count == 0 {
                ready.push(y);
            }
        }
    }
    let mut end = depth.iter().max_by_key(|(_, d)| **d).map(|(&net, _)| net);
    let mut stages = BTreeMap::new();
    while let Some(net) = end {
        *stages.entry(part_for[net]).or_insert(0usize) += 1;
        end = parent.get(net).copied();
    }
    let largest = net_pins
        .iter()
        .max_by_key(|(_, count)| **count)
        .map(|(&net, &pins)| json!({"net":net,"pins":pins}));
    (done==gates.len()).then(||json!({"combinational_package_levels":depth.values().max().copied().unwrap_or(0),
        "longest_path_package_histogram":stages,"stored_variable_lanes":stored.len(),"largest_non_supply_pin_net":largest,"known_package_arcs_ps":registered_arcs,"packages_without_registered_delay_model":uncharacterized,"used_gate_or_mux_channels":used,"unused_gate_or_mux_channels":spare,
        "scope":"Worst structural depth between clocked boundaries; an arithmetic digit counts as one package level."}))
}
