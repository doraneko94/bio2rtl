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
    serial: usize,
}

impl Placement {
    fn wire(&mut self) -> String {
        self.serial += 1;
        format!("expanded{}", self.serial)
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
                            if f == t || sel == "3V3" {
                                return t;
                            }
                            if sel == "GND" {
                                return f;
                            }
                            let out = self.wire();
                            self.core.mux(sel, f, t, out.clone());
                            out
                        })
                        .collect(),
                )
            }
            "ltu" if a.len() == 3 => {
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

pub(super) fn configuration(c: &Circuits, parts: &[Value]) -> Option<Value> {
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
        if !p["expansion"].is_array() || owners.contains(&word) {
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
        let mut trial = plan.clone();
        let Some(d) = trial.lower(&p["expansion"], &ports, cmp, 12) else {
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
        bindings.push(json!({"root":st.d,"cell":p["cell"],"state_word":word,"ports":ports,"next_bits":next,
            "expansion":p["expansion"],"width_bits":q.len(),"initial":st.initial,"clock":"sample","clear_n":"reset_n",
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
