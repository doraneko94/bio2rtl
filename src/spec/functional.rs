//! Library cuts over the existing word DAG. A pattern proposes a pin binding;
//! the cell equation must independently reproduce the root's observable bits.
mod actions;
use super::*;
use crate::word_updates::gpio::{
    cuts::Circuits,
    functions::{Sample, binary, bits},
};
use std::sync::OnceLock;

type Binding = BTreeMap<String, usize>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cell {
    id: String,
    kind: String,
    patterns: Vec<Value>,
    expression: Value,
    expansion: Option<Value>,
    state: Option<String>,
    low_mask: Option<String>,
    half_ulp: Option<[String; 2]>,
    #[serde(default)]
    boolean_parameters: Vec<String>,
    #[serde(default)]
    bit_ports: Vec<String>,
    #[serde(default)]
    min_parameter: BTreeMap<String, u32>,
}
fn library() -> &'static [Cell] {
    static CELLS: OnceLock<Vec<Cell>> = OnceLock::new();
    CELLS.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../technology/deployment/functional_cells.json"
        ))
        .expect("functional cell catalog")
    })
}

fn bind(c: &Circuits, pattern: &Value, id: usize, pins: &mut Binding) -> bool {
    let n = &c.nets[&id];
    if let Some(port) = pattern.as_str() {
        if port.starts_with('#') && n.op != "literal" {
            return false;
        }
        return *pins
            .entry(port.trim_start_matches('#').to_owned())
            .or_insert(id)
            == id;
    }
    if let Some(k) = pattern.as_u64() {
        return n.op == "literal" && n.value.map(u64::from) == Some(k);
    }
    let Some(args) = pattern.as_array() else {
        return false;
    };
    if args[0] != n.op || args.len() != n.inputs.len() + 1 {
        return false;
    }
    let mut attempt = |inputs: &[usize]| {
        let mut trial = pins.clone();
        if args[1..]
            .iter()
            .zip(inputs)
            .all(|(p, i)| bind(c, p, *i, &mut trial))
        {
            *pins = trial;
            return true;
        }
        false
    };
    if attempt(&n.inputs) {
        return true;
    }
    if matches!(
        n.op,
        "and" | "or" | "xor" | "eq" | "ne" | "both" | "either" | "add"
    ) {
        return attempt(&[n.inputs[1], n.inputs[0]]);
    }
    if n.op == "select" {
        let g = &c.nets[&n.inputs[0]];
        if g.op == "eq" || g.op == "ne" {
            for (i, &x) in g.inputs.iter().enumerate() {
                let k = &c.nets[&g.inputs[1 - i]];
                if k.op == "literal" && k.value == Some(0) {
                    let (t, f) = (n.inputs[1], n.inputs[2]);
                    return attempt(&[
                        x,
                        if g.op == "eq" { f } else { t },
                        if g.op == "eq" { t } else { f },
                    ]);
                }
            }
        }
    }
    false
}

fn equation(
    s: &mut Sample,
    expr: &Value,
    ports: &BTreeMap<String, [usize; 32]>,
) -> Option<[usize; 32]> {
    if let Some(k) = expr.as_u64() {
        return Some(bits(k as u32));
    }
    if let Some(p) = expr.as_str() {
        return ports.get(p).copied();
    }
    let a = expr.as_array()?;
    let x = equation(s, &a[1], ports)?;
    let y = equation(s, &a[2], ports)?;
    if a[0] == "select" {
        let z = equation(s, &a[3], ports)?;
        let g = x.into_iter().fold(0, |v, b| s.bdd.or(v, b));
        return Some(std::array::from_fn(|i| s.bdd.mux(g, y[i], z[i])));
    }
    binary(&mut s.bdd, a[0].as_str()?, x, y, u32::MAX).ok()
}

pub(super) fn equivalent(
    s: &mut Sample,
    c: &Circuits,
    id: usize,
    pins: &Binding,
    expr: &Value,
) -> bool {
    let words = pins
        .iter()
        .map(|(name, &i)| {
            let pin = &c.nets[&i];
            let w = std::array::from_fn(|b| {
                if pin.variable_mask >> b & 1 != 0 {
                    s.net_bits[i][b]
                } else {
                    ((pin.fixed_ones >> b) & 1) as usize
                }
            });
            (name.clone(), w)
        })
        .collect();
    equation(s, expr, &words).is_some_and(|out| {
        (0..32).all(|b| c.nets[&id].variable_mask >> b & 1 == 0 || out[b] == s.net_bits[id][b])
    })
}

/// Instantiate register-transfer equations from the established symbolic
/// recognizers. A range-only counter proof is insufficient for substitution
/// into a word miter that allows every state satisfying the bit invariant.
fn sequential(c: &Circuits, g: &Value) -> Option<(Binding, Vec<Value>)> {
    let root = g["root"].as_u64()? as usize;
    let reg = c
        .storage
        .iter()
        .find(|r| r.d == root && r.role == "internal")?;
    let (&q, _) = c
        .nets
        .iter()
        .find(|(_, n)| n.op == "previous" && n.value == Some(reg.word as u32))?;
    let mut pins = BTreeMap::from([("q".to_owned(), q)]);
    let p = &g["parameters"];
    let mut alternatives = Vec::new();
    let expr = match g["kind"].as_str()? {
        "serial_shift" => {
            let (&sample, _) = c.nets.iter().find(|(_, n)| n.op == "sample")?;
            pins.insert("pins".into(), sample);
            let bit = json!(["and", ["shr", "pins", p["serial_gpio"]], 1]);
            let right = p["direction"] == "right";
            let mut data = if right {
                json!([
                    "or",
                    ["shr", "q", 1],
                    ["shl", bit, reg.variable_mask.count_ones() - 1]
                ])
            } else {
                json!(["or", ["shl", "q", 1], bit])
            };
            data = json!(["and", data, reg.variable_mask]);
            for (i, &(gate, high)) in reg.write_when.iter().enumerate().rev() {
                let port = format!("enable{i}");
                pins.insert(port.clone(), gate);
                data = if high {
                    json!(["select", port, data, "q"])
                } else {
                    json!(["select", port, "q", data])
                };
            }
            data
        }
        "saturating_counter" => {
            pins.insert("up".into(), p["increment_when"].as_u64()? as usize);
            let mut idle = if p["idle"] == "clear" {
                json!(0)
            } else {
                json!("q")
            };
            if let Some(d) = p["decrement_when"].as_u64() {
                pins.insert("down".into(), d as usize);
                idle = json!([
                    "select",
                    "down",
                    ["select", ["ltu", 0, "q"], ["sub", "q", 1], 0],
                    idle
                ]);
            }
            // Equality gating and clamping coincide on the inductive interval
            // but can differ above max. Check the actual full-word extension.
            alternatives.push(json!([
                "select",
                "up",
                ["select", ["eq", "q", p["max"]], "q", ["add", "q", 1]],
                idle
            ]));
            json!([
                "select",
                "up",
                ["select", ["ltu", "q", p["max"]], ["add", "q", 1], p["max"]],
                idle
            ])
        }
        "hysteresis" => {
            pins.insert("x".into(), p["input_net"].as_u64()? as usize);
            json!([
                "select",
                ["ltu", "x", p["set_at_or_above"]],
                ["select", ["ltu", p["clear_at_or_below"], "x"], "q", 0],
                1
            ])
        }
        _ => return None,
    };
    alternatives.push(expr);
    Some((pins, alternatives))
}

pub(super) fn recognize(s: &mut Sample, c: &Circuits, existing: &mut Vec<Value>) {
    let mut matches = Vec::new();
    for (&id, n) in &c.nets {
        if n.kind == "wire" {
            continue;
        }
        for cell in library() {
            if s.bdd.len() > 160_000 {
                break;
            }
            for pat in &cell.patterns {
                let mut pins = Binding::new();
                if !bind(c, pat, id, &mut pins) {
                    continue;
                }
                let state = cell.state.as_ref().and_then(|p| {
                    let old = &c.nets[&pins[p]];
                    c.storage.iter().find(|r| {
                        r.role == "internal"
                            && r.d == id
                            && old.op == "previous"
                            && old.value == Some(r.word as u32)
                    })
                });
                if cell.state.is_some() && state.is_none() {
                    continue;
                }
                if cell
                    .bit_ports
                    .iter()
                    .chain(&cell.boolean_parameters)
                    .any(|p| (c.nets[&pins[p]].variable_mask | c.nets[&pins[p]].fixed_ones) > 1)
                {
                    continue;
                }
                if let Some([bias, shift]) = &cell.half_ulp {
                    let amount = c.nets[&pins[shift]].fixed_ones & 31;
                    if amount == 0 || c.nets[&pins[bias]].fixed_ones != 1 << (amount - 1) {
                        continue;
                    }
                }
                if cell.low_mask.iter().any(|p| {
                    c.nets[&pins[p]]
                        .value
                        .is_none_or(|k| k == 0 || k & k.wrapping_add(1) != 0)
                }) {
                    continue;
                }
                if cell
                    .min_parameter
                    .iter()
                    .any(|(p, min)| c.nets[&pins[p]].value.is_none_or(|x| x < *min))
                {
                    continue;
                }
                if !equivalent(s, c, id, &pins, &cell.expression) {
                    continue;
                }
                let truth = if cell.bit_ports.is_empty() {
                    None
                } else {
                    let mut table = 0u32;
                    for row in 0..1 << cell.bit_ports.len() {
                        let values = cell
                            .bit_ports
                            .iter()
                            .enumerate()
                            .map(|(i, p)| (p.clone(), bits((row >> i) & 1)))
                            .collect();
                        table |= (equation(s, &cell.expression, &values).expect("boolean cell")[0]
                            as u32)
                            << row;
                    }
                    Some(table)
                };
                let expansion = cell
                    .expansion
                    .as_ref()
                    .filter(|e| equivalent(s, c, id, &pins, e));
                let params = json!({"cell":cell.id,"bindings":pins,"equation":cell.expression,"expansion":expansion,"state_word":state.map(|r|r.word),
                    "truth_table":truth,"truth_ports_lsb_first":cell.bit_ports,"proof":"ROBDD equality on every retained root bit under the word-transfer invariant; fixed output bits are explicit at the root."});
                matches.push(super::groups::group(
                    c,
                    id,
                    &cell.kind,
                    &pins.values().copied().collect::<Vec<_>>(),
                    state.map_or(32 - (n.variable_mask | n.fixed_ones).leading_zeros(), |r| {
                        r.variable_mask.count_ones()
                    }),
                    params,
                ));
                break;
            }
        }
    }
    for g in existing.iter_mut() {
        if let Some((pins, alternatives)) = sequential(c, g) {
            let id = g["root"].as_u64().unwrap() as usize;
            if let Some(expr) = alternatives
                .into_iter()
                .find(|e| equivalent(s, c, id, &pins, e))
            {
                let cell = g["kind"].clone();
                let p = &mut g["parameters"];
                p["cell"] = cell;
                p["equation"] = expr;
                p["state_word"] = c
                    .storage
                    .iter()
                    .find(|r| r.d == id && r.role == "internal")
                    .unwrap()
                    .word
                    .into();
                p["bindings"] = json!(pins);
            }
        }
    }
    for reg in c.storage.iter().filter(|r| r.role == "internal") {
        if let Some(action) = actions::recognize(s, c, reg) {
            matches.push(action);
        }
    }
    matches.extend(boolean_cuts(s, c));
    existing.extend(matches);
    // A projected output cone cannot certify unobserved high state bits.
    // Check full-word D and seed on this event boundary before stating a
    // smaller state capacity. The original operator buses remain available.
    let mut proved = BTreeMap::new();
    let mut certificates = Vec::new();
    let mut unresolved = Vec::new();
    for reg in c.storage.iter().filter(|r| {
        r.role == "internal"
            && r.retained_mask == u32::MAX
            && r.variable_mask == u32::MAX
            && c.nets[&r.d].variable_mask == u32::MAX
    }) {
        let mut ceilings: BTreeSet<u32> = (1..=16).map(|n| (1 << n) - 1).collect();
        for id in super::groups::cone(c, reg.d, &[])
            .iter()
            .flat_map(|id| c.nets[id].inputs.iter().copied())
        {
            if let Some(k) = c.nets[&id].value.filter(|_| c.nets[&id].op == "literal") {
                ceilings.extend(
                    [k, k.wrapping_sub(1), !k]
                        .into_iter()
                        .filter(|v| *v <= 65535),
                );
            }
        }
        unresolved.push((reg, ceilings));
    }
    // Certificates from earlier iterations are established invariants. Never
    // assume an as-yet-unproved companion bound to close a circular argument.
    loop {
        let previous = proved.len();
        for (reg, ceilings) in &unresolved {
            if proved.contains_key(&reg.word) {
                continue;
            }
            if let Some(hi) = s.inductive_ceiling(reg.word, ceilings, &proved) {
                certificates.push(json!({"word":reg.word,"maximum":hi,"initial":reg.initial,"assumes":proved,
                "proof":"Unsigned full-word initialized bound, ROBDD closure on one simultaneous sample with unconstrained sampled GPIO."}));
                proved.insert(reg.word, hi);
                for g in existing.iter_mut().filter(|g| {
                    g["root"] == reg.d
                        && g["width_bits"] == 32
                        && g["parameters"]["state_word"] == reg.word
                }) {
                    g["parameters"]["initialized_state_ceiling"] = hi.into();
                    g["parameters"]["state_range_proof"] = json!(
                        "Seed and full 32-bit unsigned D checked under Q <= ceiling for every allowed input at this transfer boundary."
                    );
                    g["width_bits"] = (32 - hi.leading_zeros()).max(1).into();
                }
            }
        }
        if proved.len() == previous {
            break;
        }
    }
    s.transfer["initialized_state_bounds"] = json!(certificates);
    select_cover(c, existing, true);
}

/// Enumerate small Boolean cuts independently of the operator name at their
/// roots. A pin can be a comparator on a wide word; expansion stops there.
/// Restricting the retained cuts bounds search, not the accepted truth table.
fn boolean_cuts(s: &mut Sample, c: &Circuits) -> Vec<Value> {
    const PINS: usize = 3;
    const CUTS_PER_NET: usize = 12;
    let is_bit = |id: &usize| {
        let n = &c.nets[id];
        (n.variable_mask | n.fixed_ones) <= 1
    };
    let mut cuts = BTreeMap::<usize, Vec<BTreeSet<usize>>>::new();
    let mut groups = Vec::new();
    for (&id, n) in &c.nets {
        if !is_bit(&id) {
            continue;
        }
        let terminal = if n.op == "literal" {
            BTreeSet::new()
        } else {
            BTreeSet::from([id])
        };
        let mut found = BTreeSet::new();
        if !n.inputs.is_empty() && n.inputs.iter().all(is_bit) {
            found.insert(BTreeSet::new());
            for pin in &n.inputs {
                let fallback = vec![BTreeSet::from([*pin])];
                let choices = cuts.get(pin).unwrap_or(&fallback);
                found = found
                    .iter()
                    .flat_map(|a| {
                        choices
                            .iter()
                            .map(move |b| a.union(b).copied().collect::<BTreeSet<_>>())
                    })
                    .filter(|pins| pins.len() <= PINS)
                    .collect();
            }
        }
        let mut found = found
            .into_iter()
            .filter(|pins| !pins.is_empty())
            .collect::<Vec<_>>();
        found.sort_by_key(|pins| (pins.len(), pins.iter().next().copied()));
        found.truncate(CUTS_PER_NET);
        for pins in &found {
            let ports = pins.iter().copied().collect::<Vec<_>>();
            let members = super::groups::cone(c, id, &ports);
            if members.len() < 2 {
                continue;
            }
            let mut truth = 0u32;
            for row in 0..1 << ports.len() {
                let mut values = ports
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| (p, (row >> i) & 1))
                    .collect::<BTreeMap<_, u32>>();
                for &k in &members {
                    let net = &c.nets[&k];
                    let args = net
                        .inputs
                        .iter()
                        .map(|x| {
                            values
                                .get(x)
                                .copied()
                                .or(c.nets[x].value)
                                .expect("topological Boolean cut")
                        })
                        .collect::<Vec<_>>();
                    let v = if net.op == "select" {
                        if args[0] == 0 { args[2] } else { args[1] }
                    } else {
                        binary(&mut s.bdd, net.op, bits(args[0]), bits(args[1]), 1)
                            .expect("word operator")[0] as u32
                    };
                    values.insert(k, (v & net.variable_mask) | net.fixed_ones);
                }
                truth |= values[&id] << row;
            }
            let names = (0..ports.len())
                .map(|i| format!("i{i}"))
                .collect::<Vec<_>>();
            fn shannon(pins: &[String], table: u32) -> Value {
                let Some((p, rest)) = pins.split_last() else {
                    return (table & 1).into();
                };
                let high = shannon(rest, table >> (1 << rest.len()));
                let low = shannon(rest, table);
                if high == low {
                    return high;
                }
                json!(["select", p, high, low])
            }
            let params = json!({"cell":"truth_table","equation":shannon(&names,truth),"truth_table":truth,
                "truth_ports_lsb_first":names,"bindings":names.iter().zip(&ports).collect::<BTreeMap<_,_>>(),
                "proof":"Enumerated every independent Boolean pin combination through the original cut, including output masks."});
            groups.push(super::groups::group(
                c,
                id,
                "logic_table",
                &ports,
                1,
                params,
            ));
        }
        found.push(terminal);
        cuts.insert(id, found);
    }
    groups
}

/// Start at every simultaneous next-state root. At each root prefer the
/// largest closed cut. No internal operation can disappear at another fanout.
pub(super) fn select_cover(c: &Circuits, groups: &mut [Value], functional_ports: bool) {
    let mut users = BTreeMap::<usize, BTreeSet<usize>>::new();
    for (&id, n) in &c.nets {
        for &pin in &n.inputs {
            users.entry(pin).or_default().insert(id);
        }
    }
    let roots = c.register_inputs(functional_ports);
    let mut offers = BTreeMap::<usize, Vec<usize>>::new();
    for (i, g) in groups.iter_mut().enumerate() {
        if !g["parameters"]["cell"].is_string() {
            continue;
        }
        g["parameters"]["selected"] = false.into();
        offers
            .entry(g["root"].as_u64().unwrap() as usize)
            .or_default()
            .push(i);
    }
    let mut pending = roots.iter().copied().collect::<Vec<_>>();
    let mut visited = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let best = offers
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|&i| {
                let members: BTreeSet<_> = groups[i]["member_nets"]
                    .as_array()?
                    .iter()
                    .map(|n| n.as_u64().unwrap() as usize)
                    .collect();
                // A stateful output may use a shared intermediate. Leave its
                // externally observable cone live and count only private work.
                let mut keep = BTreeSet::new();
                let mut stack: Vec<_> = members
                    .iter()
                    .copied()
                    .filter(|k| {
                        *k != id
                            && (roots.contains(k)
                                || users.get(k).is_some_and(|u| !u.is_subset(&members)))
                    })
                    .collect();
                while let Some(k) = stack.pop() {
                    if members.contains(&k) && keep.insert(k) {
                        stack.extend(&c.nets[&k].inputs);
                    }
                }
                (keep.is_empty() || groups[i]["parameters"]["state_word"].is_u64()).then_some((
                    members.len() - keep.len(),
                    keep.is_empty(),
                    std::cmp::Reverse(i),
                ))
            })
            .max();
        if let Some((_, _, std::cmp::Reverse(i))) = best {
            groups[i]["parameters"]["selected"] = true.into();
            pending.extend(
                groups[i]["boundary_nets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap() as usize),
            );
        } else {
            pending.extend(&c.nets[&id].inputs);
        }
    }
}
