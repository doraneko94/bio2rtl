//! Specialize a synchronous RV32 transfer to a physical bank which clears to zero.
//! The source representation is restored by XOR with the initial value.
use super::expressions::{Expr, Graph};
use super::gpio::cuts::{Circuits, Net, Storage};
use super::invariant::{ANY, Bits, evaluate};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Index = usize;

fn idx(v: &Value) -> Option<Index> {
    usize::try_from(v.as_u64()?).ok()
}
fn level(g: &mut Graph, n: usize, high: u64) -> Option<usize> {
    match high {
        1 => Some(n),
        0 => {
            let zero = g.constant(0);
            Some(g.op("eq", n, zero))
        }
        _ => None,
    }
}
fn input_bit(g: &mut Graph, input: usize, i: usize) -> Option<usize> {
    let shift = g.constant(u32::try_from(i).ok().filter(|i| *i < 32)?);
    let v = g.op("shr", input, shift);
    let one = g.constant(1);
    Some(g.op("and", v, one))
}

pub(crate) fn lower(f: &Value) -> Option<(Circuits, Value)> {
    let states = f["registers"].as_object()?;
    let scheduler = &f["scheduler_circuit"];
    let history = scheduler["bank"].as_object()?;
    let mut g = Graph::default();
    let names: Vec<_> = states.keys().chain(history.keys()).collect();
    let input = g.add(Expr::Register(u8::try_from(names.len()).ok()?));
    let mut q = BTreeMap::new();
    let mut seeds = vec![];
    for (i, &name) in names.iter().enumerate() {
        let state = states.get(name).or_else(|| history.get(name))?;
        let seed = crate::event_dependencies::constant(&state["reset"]).ok()??;
        let mask = if history.contains_key(name) {
            1
        } else {
            u32::try_from(state["mask"].as_u64()?).ok()?
        };
        if seed & !mask != 0 {
            return None;
        }
        seeds.push((seed, mask));
        let raw = g.add(Expr::Register(i as u8));
        let k = g.constant(seed);
        q.insert(name.as_str(), g.op("xor", raw, k));
    }
    let mut signals = BTreeMap::new();
    for (name, d) in scheduler["detect"].as_object()? {
        let h = *q.get(d["history"].as_str()?)?;
        let mut active = level(&mut g, h, d["before"].as_u64()?)?;
        let x = input_bit(&mut g, input, idx(&d["input_bit"])?)?;
        let a = level(&mut g, x, d["after"].as_u64()?)?;
        active = g.op("and", active, a);
        for qualifier in d["qualify"].as_array()? {
            let x = input_bit(&mut g, input, idx(&qualifier[0])?)?;
            let a = level(&mut g, x, qualifier[1].as_u64()?)?;
            active = g.op("and", active, a);
        }
        signals.insert(name.as_str(), active);
    }
    let mut words = Vec::new();
    for e in f["words"].as_array()? {
        let w = |k: &Value| words.get(idx(k)?).copied();
        let op = e[0].as_str()?;
        let value = match op {
            "REG" | "SCHED_REG" => *q.get(e[1].as_str()?)?,
            "CONST" => g.constant(crate::event_dependencies::word(&e[1]).ok()?),
            "GPIO_INPUT" => input,
            "BIT_VALUE" => input_bit(&mut g, w(&e[1])?, idx(&e[2])?)?,
            "EQ_CONST" => {
                let b = g.constant(crate::event_dependencies::word(&e[2]).ok()?);
                g.op("eq", w(&e[1])?, b)
            }
            _ => {
                let (tag, args) = if op == "OP" {
                    (e[1].as_str()?, e[2].as_array()?.as_slice())
                } else {
                    (op, &e.as_array()?[1..])
                };
                let [a, b] = args else { return None };
                let (a, b) = (w(a)?, w(b)?);
                let invert = matches!(tag, "UGE" | "NOT_SLT");
                let tag = match tag {
                    "AND" => "and",
                    "OR" => "or",
                    "XOR" => "xor",
                    "ADD" => "add",
                    "SUB" => "sub",
                    "SHL" => "shl",
                    "SHR" => "shr",
                    "EQ" => "eq",
                    "NE" => "ne",
                    "ULT" | "UGE" => "ltu",
                    "SLT" | "NOT_SLT" => "lts",
                    _ => return None,
                };
                let out = g.op(tag, a, b);
                if invert { level(&mut g, out, 0)? } else { out }
            }
        };
        words.push(value);
    }
    for (name, v) in f["predicates"].as_object()? {
        signals.insert(name.as_str(), *words.get(idx(v)?)?);
    }
    let mut bdd = BTreeMap::from([(0, g.constant(0)), (1, g.constant(1))]);
    let mut decisions = f["decisions"]
        .as_object()?
        .iter()
        .map(|(k, v)| Some((k.parse::<usize>().ok()?, v)))
        .collect::<Option<Vec<_>>>()?;
    decisions.sort_by_key(|x| x.0);
    for (i, v) in decisions {
        bdd.insert(
            i,
            g.select(
                *signals.get(v[0].as_str()?)?,
                *bdd.get(&idx(&v[2])?)?,
                *bdd.get(&idx(&v[1])?)?,
            ),
        );
    }
    let mut roots = Vec::new();
    for (i, &name) in names.iter().enumerate() {
        let mut data = q[name.as_str()];
        if let Some(st) = states.get(name) {
            for write in st["writes"].as_array()? {
                data = g.select(
                    *bdd.get(&idx(&write["enable"])?)?,
                    *words.get(idx(&write["data"])?)?,
                    data,
                );
            }
        } else {
            let u = &history[name]["update"];
            if let Some(bit) = idx(&u["capture_bit"]) {
                data = input_bit(&mut g, input, bit)?
            } else {
                for (det, v) in u["hold_unless"].as_object()? {
                    let value = g.constant(v.as_u64()?.try_into().ok()?);
                    data = g.select(*signals.get(det.as_str())?, value, data);
                }
            }
        }
        let mask = g.constant(seeds[i].1);
        let v = g.op("and", data, mask);
        let k = g.constant(seeds[i].0);
        roots.push(g.op("xor", v, k));
    }
    let mut state = vec![Bits::exact(0); names.len()];
    state.push(ANY);
    let values = loop {
        let vs = evaluate(&g, &state);
        let mut changed = false;
        for (i, &d) in roots.iter().enumerate() {
            let next = state[i].join(vs[d]);
            changed |= state[i] != next;
            state[i] = next;
        }
        if !changed {
            break vs;
        }
    };
    let mut nets = BTreeMap::new();
    for (i, e) in g.nodes.iter().enumerate() {
        let v = values[i];
        let (op, args, value) = if v.ones == v.possible {
            ("literal", vec![], Some(v.ones))
        } else {
            match *e {
                Expr::Constant(k) => ("literal", vec![], Some(k)),
                Expr::Register(_) if i == input => ("sample", vec![], None),
                Expr::Register(r) => ("previous", vec![], Some(r.into())),
                Expr::Binary(op, a, b) => (op, vec![a, b], None),
                Expr::Select(c, t, f) => ("select", vec![c, t, f], None),
            }
        };
        nets.insert(
            i,
            Net {
                op,
                inputs: args,
                value,
                variable_mask: v.possible ^ v.ones,
                fixed_ones: v.ones,
                kind: "event transfer",
                operand_widths: vec![],
            },
        );
    }
    let mut bindings = Vec::new();
    let mut storage = Vec::new();
    for (word, &name) in names.iter().enumerate() {
        let role = match name.as_str() {
            "G_DIR" => "pad_enable",
            "G_DATA" => "pad_data",
            _ => "state",
        };
        let variable_mask = state[word].possible;
        bindings.push(json!({"name":name,"word":word,"reset":seeds[word].0,"mask":seeds[word].1,"variable_mask":variable_mask,"role":role}));
        storage.push(Storage {
            word,
            d: roots[word],
            initial: 0,
            variable_mask,
            retained_mask: variable_mask,
            role,
            write_when: vec![],
            write_data: roots[word],
            preserve_write_bus: false,
            priority_clear: None,
            reload: None,
            feedback: None,
        });
    }
    Some((
        Circuits {
            groups: vec![],
            storage,
            nets,
            parallel_capture: None,
            pad_enable: None,
            negated_sample_edges: BTreeMap::new(),
            sample_edges: BTreeMap::new(),
        },
        json!(bindings),
    ))
}
