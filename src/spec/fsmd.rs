//! Symbolic enabled transfers at a qualified event. All data leaves read Q.
use super::*;
use crate::semantic_json::{array, name};
use crate::structural_sv::bdd::Bdd;
use std::collections::{BTreeSet, HashMap};

#[derive(Default)]
struct Words {
    ids: HashMap<Value, usize>,
    nodes: Vec<Value>,
}

impl Words {
    fn intern(&mut self, expr: &Value) -> Result<usize> {
        if let Some(id) = self.ids.get(expr) {
            return Ok(*id);
        }
        let op = name(&expr[0])?;
        let node = match op {
            "REG" | "SCHED_REG" | "CONST" | "GPIO_INPUT" => expr.clone(),
            "OP" => {
                let args = array(&expr[2])?
                    .iter()
                    .map(|a| self.intern(a))
                    .collect::<Result<Vec<_>>>()?;
                json!([op, expr[1], args])
            }
            "BIT_VALUE" | "EQ_CONST" => json!([op, self.intern(&expr[1])?, expr[2]]),
            "EQ" | "NE" | "ULT" | "UGE" | "SLT" | "NOT_SLT" => {
                json!([op, self.intern(&expr[1])?, self.intern(&expr[2])?])
            }
            _ => return Err(format!("unsupported event expression {op}").into()),
        };
        let id = self.nodes.len();
        self.nodes.push(node);
        self.ids.insert(expr.clone(), id);
        Ok(id)
    }
}

fn literal(bdd: &mut Bdd, name: &str, polarity: bool) -> Result<usize> {
    let id = *bdd.vars.get(name).ok_or("undefined control signal")?;
    Ok(if polarity { id } else { bdd.not(id) })
}

/// Group by destination and identical RHS. Distinct enabled writes must agree
/// under the original relation's conflict check; no new priority is introduced.
pub(super) fn extract(rel: &Value) -> Result<Value> {
    let mut words = Words::default();
    let mut predicates = BTreeMap::new();
    let mut observed = BTreeSet::new();
    for row in array(&rel["predicates"])? {
        crate::semantic_json::refs(&row["expression"], &mut observed);
        predicates.insert(name(&row["id"])?, words.intern(&row["expression"])?);
    }
    let variables = array(&rel["detectors"])?
        .iter()
        .map(|d| name(&d["event_id"]))
        .chain(predicates.keys().map(|s| Ok(*s)))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut bdd = Bdd::new(variables.iter().map(|s| (*s).to_owned()));
    let mut classes = BTreeMap::new();
    for c in array(&rel["classes"])? {
        let mut guard = 1;
        for (key, polarity) in [("required_detectors", true), ("forbidden_detectors", false)] {
            for v in array(&c[key])? {
                let lit = literal(&mut bdd, name(v)?, polarity)?;
                guard = bdd.and(guard, lit);
            }
        }
        classes.insert(name(&c["event_class"])?, guard);
    }
    let mut transfers: BTreeMap<&str, BTreeMap<usize, usize>> = BTreeMap::new();
    for row in array(&rel["updates"])? {
        let mut guard = *classes
            .get(name(&row["event"])?)
            .ok_or("missing event class")?;
        for v in array(&row["guard"])? {
            let lit = literal(
                &mut bdd,
                name(&v["basis"])?,
                v["polarity"].as_bool().ok_or("missing guard polarity")?,
            )?;
            guard = bdd.and(guard, lit);
        }
        let value = words.intern(&row["next"])?;
        let prior = transfers
            .entry(name(&row["target"])?)
            .or_default()
            .entry(value)
            .or_default();
        *prior = bdd.or(*prior, guard);
    }
    let mut registers = BTreeMap::new();
    let mut live = BTreeSet::new();
    let mut todo: Vec<_> = classes.values().copied().collect();
    for state in array(&rel["state"])? {
        let id = name(&state["id"])?;
        let writes = transfers.remove(id).unwrap_or_default();
        let control = !writes.is_empty()
            && observed.contains(id)
            && writes.keys().all(|i| words.nodes[*i][0] == "CONST");
        todo.extend(writes.values().copied());
        let writes = writes
            .into_iter()
            .map(|(data, enable)| json!({"enable":enable,"data":data}))
            .collect::<Vec<_>>();
        let mask = if state["kind"] == "GPIO" {
            rel["initialization"]["gpio_mask_constant"]
                .as_u64()
                .ok_or("missing pad mask")?
        } else {
            u32::MAX.checked_shr(32_u32.saturating_sub(state["width"].as_u64().ok_or("missing word width")? as u32)).unwrap_or(0) as u64
        };
        registers.insert(id,json!({"width":state["width"],"mask":mask,"reset":state["reset"],"constant_control_candidate":control,"default":"old Q","writes":writes}));
    }
    if !transfers.is_empty() {
        return Err("unbound event write destination".into());
    }
    let mut decisions = BTreeMap::new();
    while let Some(id) = todo.pop() {
        if live.insert(id)
            && let Some((v, lo, hi)) = bdd.decision(id)
        {
            decisions.insert(id, json!([variables[v], lo, hi]));
            todo.extend([lo, hi]);
        }
    }
    Ok(
        json!({"scope":"One qualified event after activation. Scheduler and architectural banks read old state. All enabled D inputs commit together. Startup progress, pin skew and external bus resolution are separate.",
        "clock":"qualified scheduler step","activation":"source startup_run_predicates","scheduler_circuit":rel["scheduler_circuit"],
        "classes":classes,"predicates":predicates,"decisions":decisions,"false":0,"true":1,"words":words.nodes,
        "registers":registers,"publication":{"sense":"GPIO_INPUT","data":"G_DATA.Q","enable":"G_DIR.Q","drive":"enable ? data : Z","order":"settled after the parallel commit"},
        "source_checks":rel["relation_verification"],"cycle_equivalence":"UNKNOWN","hardware":"NOT_TESTED"}),
    )
}

/// One-bit inductive invariant. Unknown sources stay free; a masked write
/// can preserve a bit independently of its event guard.
fn fixed_bit(expr: &Value, state: &str, bit: u32, seed: bool) -> Option<bool> {
    match expr[0].as_str()? {
        "REG" if expr[1] == state => Some(seed),
        "CONST" => Some(crate::event_dependencies::word(&expr[1]).ok()? >> bit & 1 != 0),
        "OP" if expr[2].as_array()?.len() == 2 => {
            let a = fixed_bit(&expr[2][0], state, bit, seed);
            let b = fixed_bit(&expr[2][1], state, bit, seed);
            match expr[1].as_str()? {
                "AND" if a == Some(false) || b == Some(false) => Some(false),
                "OR" if a == Some(true) || b == Some(true) => Some(true),
                "AND" => Some(a? & b?),
                "OR" => Some(a? | b?),
                "XOR" => Some(a? ^ b?),
                _ => None,
            }
        }
        _ => None,
    }
}

pub(super) fn pads(rel: &Value, parts: &[Value]) -> Option<Value> {
    let mask = rel["initialization"]["gpio_mask_constant"].as_u64()? as u32;
    let rows = rel["updates"].as_array()?;
    let invariant = |word: &str, bit: u32| {
        let state = rel["state"].as_array()?.iter().find(|s| s["id"] == word)?;
        let seed = crate::event_dependencies::constant(&state["reset"]).ok()?? >> bit & 1 != 0;
        rows.iter()
            .filter(|r| r["target"] == word)
            .all(|r| fixed_bit(&r["next"], word, bit, seed) == Some(seed))
            .then_some(seed)
    };
    let mut pins = Vec::new();
    for i in (0..32).filter(|i| mask >> i & 1 != 0) {
        let (data, enable) = (invariant("G_DATA", i), invariant("G_DIR", i));
        let sense = format!("GPIO{i}");
        let mut packages = Vec::new();
        let mut package = |model: &str, roles: &[(&str, &str)]| {
            let ic = parts
                .iter()
                .find(|d| allocation::supply(d) && d["resource"]["model"] == model)?;
            let p = discrete_capture::pins(ic, roles)?;
            packages.push(json!({"part":ic["part"],"package":ic["resource"]["package"],"pins":p,"unit":format!("pad{i}_{}",packages.len())}));
            Some(())
        };
        if enable != Some(false) {
            let en = format!("G_DIR.Q[{i}]");
            let inv = format!("pad{i}_disable");
            let disable = if enable == Some(true) {
                "GND"
            } else {
                package(
                    "inverter",
                    &[
                        ("A", &en),
                        ("Y", &inv),
                        ("NC", "NC"),
                        ("VCC", "3V3"),
                        ("GND", "GND"),
                    ],
                )?;
                &inv
            };
            if data == Some(false) {
                package(
                    "open_drain_buffer",
                    &[
                        ("A", disable),
                        ("Y", &sense),
                        ("NC", "NC"),
                        ("VCC", "3V3"),
                        ("GND", "GND"),
                    ],
                )?;
            } else {
                let value = format!("G_DATA.Q[{i}]");
                let value = if data == Some(true) { "3V3" } else { &value };
                package(
                    "tristate_buffer",
                    &[
                        ("OE_n", disable),
                        ("A", value),
                        ("Y", &sense),
                        ("VCC", "3V3"),
                        ("GND", "GND"),
                    ],
                )?;
            }
        }
        pins.push(json!({"bit":i,"sense":sense,"fixed_data":data,"fixed_enable":enable,"driver":if enable==Some(false){"input only"}else if data==Some(false){"open drain"}else{"three state"},"packages":packages}));
    }
    Some(
        json!({"pads":pins,"scope":"Settled pad interface only. Source Q banks and scheduler control remain external to this placement.","pullup":"Open-drain buses require an external pull-up for a passive high. Size it for the bus load and sink current.","timing":"UNKNOWN","hardware":"NOT_TESTED"}),
    )
}
