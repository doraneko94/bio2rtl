//! Lower certified state-cell expressions to shared comparator, selector and register sites.
//! A trial is committed only after every D bit and every old-Q port has a binding.
use super::discrete_capture::{PackagePlan, Wires, bind_core, lanes, pins};
use super::*;
use crate::word_updates::gpio::cuts::Circuits;

type Bus = Vec<String>;

#[derive(Clone, Default)]
struct Placement {
    core: PackagePlan,
    comparisons: Vec<Wires>,
    less_than: BTreeMap<(Bus, Bus), String>,
    selected_bits: BTreeMap<(String, String, String), String>,
    serial: usize,
}

impl Placement {
    fn wire(&mut self) -> String {
        self.serial += 1;
        format!("expanded{}", self.serial)
    }

    fn select(&mut self, sel: &str, f: String, t: String) -> String {
        if f == t || sel == "3V3" {
            return t;
        }
        if sel == "GND" {
            return f;
        }
        let key = (sel.to_owned(), f.clone(), t.clone());
        if let Some(out) = self.selected_bits.get(&key) {
            return out.clone();
        }
        let out = self.wire();
        self.selected_bits.insert(key, out.clone());
        self.core.mux(sel, f, t, out.clone());
        out
    }

    fn lower(
        &mut self,
        e: &Value,
        ports: &BTreeMap<String, Bus>,
        cmp: Option<&Value>,
        depth: u8,
    ) -> Option<Bus> {
        if depth == 0 {
            return None;
        }
        if let Some(port) = e.as_str() {
            return ports.get(port).cloned();
        }
        if let Some(x) = e.as_u64() {
            let bits = u32::try_from(x).ok()?;
            return Some(
                (0..(32 - bits.leading_zeros()).max(1))
                    .map(|i| rail(bits >> i & 1))
                    .collect(),
            );
        }
        let a = e.as_array()?;
        let mut inputs = a[1..]
            .iter()
            .map(|v| self.lower(v, ports, cmp, depth - 1))
            .collect::<Option<Vec<_>>>()?
            .into_iter();
        let x = inputs.next()?;
        let y = inputs.next()?;
        match a[0].as_str()? {
            "select" if a.len() == 4 => {
                let z = inputs.next()?;
                let sel = if x.iter().any(|v| v == "3V3") {
                    "3V3"
                } else {
                    let mut active = x.iter().filter(|v| v.as_str() != "GND");
                    let pin = active.next().map_or("GND", String::as_str);
                    if active.next().is_some() {
                        return None;
                    }
                    pin
                };
                Some(
                    (0..y.len().max(z.len()))
                        .map(|i| {
                            let t = bit(&y, i);
                            let f = bit(&z, i);
                            self.select(sel, f, t)
                        })
                        .collect(),
                )
            }
            "ltu" if a.len() == 3 => {
                if x == y {
                    return Some(vec![rail(0)]);
                }
                let operands = (x, y);
                if let Some(lt) = self.less_than.get(&operands) {
                    return Some(vec![lt.clone()]);
                }
                let (x, y) = &operands;
                let cmp = cmp?;
                let width = usize::try_from(cmp["resource"]["lanes"].as_u64()?)
                    .ok()?
                    .max(1);
                let mut carry = vec![rail(0), rail(1), rail(0)];
                for base in (0..x.len().max(y.len())).step_by(width) {
                    let mut w = pins(cmp, &[("VCC", "3V3"), ("GND", "GND")])?;
                    lanes(cmp, &mut w, "A", x.get(base..).unwrap_or_default(), "GND")?;
                    lanes(cmp, &mut w, "B", y.get(base..).unwrap_or_default(), "GND")?;
                    lanes(cmp, &mut w, "cascade", &carry, "GND")?;
                    carry = (0..3).map(|_| self.wire()).collect();
                    lanes(cmp, &mut w, "result", &carry, "NC")?;
                    self.comparisons.push(w);
                }
                // The same cascade drives both magnitude outputs. Keep their
                // order explicit when another state cell reverses its operands.
                self.less_than
                    .insert((y.clone(), x.clone()), carry[2].clone());
                self.less_than.insert(operands, carry[0].clone());
                Some(vec![carry.remove(0)])
            }
            _ => None,
        }
    }
}

fn rail(bit: u32) -> String {
    if bit == 0 { "GND" } else { "3V3" }.into()
}
fn bit(bus: &Bus, i: usize) -> String {
    bus.get(i).cloned().unwrap_or_else(|| rail(0))
}

pub(super) fn configurations(c: &Circuits, parts: &[Value]) -> Vec<Value> {
    let aggregate = bind_states(c, parts, None);
    let covered: BTreeSet<_> = aggregate
        .iter()
        .flat_map(|plan| plan["cell_bindings"].as_array().into_iter().flatten())
        .filter_map(|row| row["state_word"].as_u64())
        .collect();
    let omitted: BTreeSet<_> = c
        .groups
        .iter()
        .map(|g| &g["parameters"])
        .filter(|p| p["expansion"].is_array())
        .filter_map(|p| p["state_word"].as_u64())
        .filter(|w| !covered.contains(w))
        .collect();
    // A second state can fit on its own even if the joint assembly exceeded
    // the package budget. Its sample/reset and publication remain open ports.
    aggregate
        .into_iter()
        .chain(
            omitted
                .into_iter()
                .filter_map(|word| bind_states(c, parts, Some(word))),
        )
        .collect()
}

fn bind_states(c: &Circuits, parts: &[Value], only: Option<u64>) -> Option<Value> {
    let device = |model: &str| {
        parts
            .iter()
            .find(|p| allocation::supply(p) && p["resource"]["model"] == model)
    };
    let bank = device("positive_d_register")?;
    let mux = device("common_select_mux")?;
    let cmp = device("cascaded_unsigned_compare");
    let mut plan = Placement::default();
    let mut bindings = Vec::new();
    let mut owners = BTreeSet::new();
    for g in &c.groups {
        let p = &g["parameters"];
        let Some(word) = p["state_word"].as_u64().map(|i| i as usize) else {
            continue;
        };
        if only.is_some_and(|w| w != word as u64)
            || !p["expansion"].is_array()
            || owners.contains(&word)
        {
            continue;
        }
        let Some(st) = c.storage.iter().find(|r| {
            r.word == word
                && r.initial == 0
                && r.role == "internal"
                && Some(r.d as u64) == g["root"].as_u64()
        }) else {
            continue;
        };
        let mut ports = BTreeMap::new();
        for (key, id) in p["bindings"].as_object()? {
            let id = id.as_u64()? as usize;
            let n = &c.nets[&id];
            let width = (32 - (n.variable_mask | n.fixed_ones).leading_zeros()).max(1);
            let bus = (0..width)
                .map(|b| {
                    if n.variable_mask >> b & 1 == 1 {
                        format!("n{id}b{b}")
                    } else {
                        rail(n.fixed_ones >> b & 1)
                    }
                })
                .collect::<Bus>();
            ports.insert(key.clone(), bus);
        }
        let q = ports.get("q")?;
        // This provider owns contiguous, zero-initialized registers only.
        let mask = u32::MAX >> (32 - q.len());
        if mask != st.variable_mask || mask != st.retained_mask || c.nets[&st.d].fixed_ones != 0 {
            continue;
        }
        // Try the certified factored form and the original cell equation at
        // this state boundary. Reuse earlier outputs and count actual packages.
        // A failed alternative never consumes resources from the incumbent.
        let mut alternatives = vec![&p["expansion"]];
        if p["equation"] != p["expansion"] {
            alternatives.push(&p["equation"]);
        }
        let mut best_cost = (usize::MAX, usize::MAX);
        let mut best = None;
        for expr in alternatives {
            let mut trial = plan.clone();
            let Some(d) = trial.lower(expr, &ports, cmp, 12) else {
                continue;
            };
            if d.iter().skip(q.len()).any(|wire| wire != "GND") {
                continue;
            }
            let next: Bus = (0..q.len()).map(|i| bit(&d, i)).collect();
            trial
                .core
                .storage
                .extend(next.iter().cloned().zip(q.iter().cloned()));
            let mut packages = trial.comparisons.len();
            bind_core(&trial.core, bank, mux, &mut |_, _, _| packages += 1)?;
            let cost = (packages, trial.selected_bits.len());
            if packages as u64 <= allocation::MAX_DISCRETE_PACKAGES && cost < best_cost {
                best_cost = cost;
                best = Some((trial, next, expr));
            }
        }
        let Some((trial, next, expr)) = best else {
            continue;
        };
        bindings.push(json!({"root":st.d,"cell":p["cell"],"state_word":word,"ports":ports,"next_bits":next,
            "expansion":expr,"width_bits":q.len(),"initial":st.initial,"clock":"sample","clear_n":"reset_n",
            "role":"Verified state update; old Q remains available to all residual consumers"}));
        owners.insert(word);
        plan = trial;
    }
    if bindings.is_empty() {
        return None;
    }
    let mut quantities = BTreeMap::<String, usize>::new();
    let mut rows = vec![];
    let mut place = |d: &Value, role: &str, pins: Wires| {
        let part = d["part"].as_str().unwrap();
        let index = quantities.entry(part.into()).or_default();
        *index += 1;
        rows.push(json!({"part":part,"role":role,"unit":format!("{part}#{index}"),"pins":pins}));
    };
    for w in plan.comparisons {
        place(cmp?, "unsigned comparison, low-to-high cascade", w);
    }
    bind_core(&plan.core, bank, mux, &mut place)?;
    // Cut ownership rows associate a D root with the packages that drive its lanes.
    rows.extend(bindings.iter().cloned());
    Some(
        json!({"implementation":"Hierarchical state cell pin mapping","devices":quantities,
        "assignments":rows,"cell_bindings":bindings,"status":"PARTIAL MATCH",
        "timing":{"guaranteed_sample_hz":null,"requirements":"Rising sample edge, common active-low clear to zero; close the clock-to-Q, cascade, select and setup path, hold and reset recovery on the carrier."},
        "unassigned":["Supply the listed boundary nets, reset/sample generation, residual word operations and previous-value GPIO data/OE publication."],
        "external_components":[{"part":"bypass capacitor","capacitance_nf":100,"quantity":quantities.values().sum::<usize>()}],"qualification":"NOT_TESTED"}),
    )
}

/// A qualified-event guard may use old register words which already have a
/// width in the verified event relation. Expose these physical boundary
/// ports even when there is no single-sample program model.
pub(super) fn event_predicates(rel: &Value, cmp: &Value) -> Option<Value> {
    let states = rel["state"].as_array()?;
    let comparator = |operand: &Value| -> Option<Bus> {
        match operand[0].as_str()? {
            "CONST" => {
                let value = crate::event_dependencies::constant(operand).ok()??;
                Some(
                    (0..(32 - value.leading_zeros()).max(1))
                        .map(|i| rail(value >> i & 1))
                        .collect(),
                )
            }
            "REG" => {
                let id = operand[1].as_str()?;
                let width = states.iter().find(|s| s["id"] == id)?["width"].as_u64()?;
                (1..=32)
                    .contains(&width)
                    .then(|| (0..width).map(|i| format!("old_{id}_{i}")).collect())
            }
            _ => None,
        }
    };
    let mut plan = Placement::default();
    let mut outputs = Vec::new();
    for guard in rel["predicates"].as_array()? {
        let expr = &guard["expression"];
        if expr[0] != "ULT" {
            continue;
        }
        let (Some(a), Some(b)) = (comparator(&expr[1]), comparator(&expr[2])) else {
            continue;
        };
        let ports = BTreeMap::from([("a".to_owned(), a), ("b".to_owned(), b)]);
        let result = plan.lower(&json!(["ltu", "a", "b"]), &ports, Some(cmp), 3)?;
        outputs.push(
            json!({"predicate":guard["id"],"expression":expr,"operands":ports,"result":result[0]}),
        );
    }
    if plan.comparisons.is_empty() {
        return None;
    }
    let part = cmp["part"].as_str()?;
    let count = plan.comparisons.len();
    let rows: Vec<_> = plan.comparisons.into_iter().enumerate().map(|(i,pins)|
        json!({"part":part,"unit":format!("{part}#{}", i+1),"role":"unsigned event predicate","pins":pins})
    ).collect();
    Some(
        json!({"implementation":"Qualified event guard comparators","status":"PARTIAL MATCH",
        "devices":{part:count},"assignments":rows,"event_predicate_ports":outputs,
        "external_components":[{"part":"bypass capacitor","capacitance_nf":100,"quantity":count}],
        "unassigned":["Old-state bus drivers, other guard expressions, event control, storage and pad data/OE publication."],
        "qualification":"NOT_TESTED"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_cascade_feeds_opposite_comparisons_and_multiple_consumers() {
        let (parts, _) = crate::deploy::selection::catalog(None).unwrap();
        let cmp = parts
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["resource"]["model"] == "cascaded_unsigned_compare")
            .unwrap();
        let ports: BTreeMap<_, _> = ["x", "y"]
            .into_iter()
            .map(|p| (p.to_string(), (0..6).map(|i| format!("{p}{i}")).collect()))
            .collect();
        let mut plan = Placement::default();
        let less = json!(["ltu", "x", "y"]);
        let greater = json!(["ltu", "y", "x"]);
        let lt = plan.lower(&less, &ports, Some(cmp), 12).unwrap();
        let gt = plan.lower(&greater, &ports, Some(cmp), 12).unwrap();
        assert_eq!(plan.comparisons.len(), 2);
        let result_pins = cmp["resource"]["pins"]["result"].as_array().unwrap();
        let last = plan.comparisons.last().unwrap();
        assert_eq!(last[&result_pins[0].as_u64().unwrap()], lt[0]);
        assert_eq!(last[&result_pins[2].as_u64().unwrap()], gt[0]);
        assert_ne!(lt, gt);
        let mux = json!(["select", less, "x", "y"]);
        let first = plan.lower(&mux, &ports, Some(cmp), 12).unwrap();
        let again = plan.lower(&mux, &ports, Some(cmp), 12).unwrap();
        assert_eq!(first, again);
        assert_eq!(plan.selected_bits.len(), 6);
    }
}
