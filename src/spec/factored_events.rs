//! Quantify only the updated word. A proposed event is materialized on existing
//! operand ports, then requalified at the original guard for every consumer.
use super::*;
use crate::word_updates::gpio::{
    cuts::{Circuits, Net},
    functions::{Sample, sample_variable},
};

pub(super) fn regenerate(
    s: &mut Sample,
    c: &mut Circuits,
    triggers: &[super::recognition::Trigger<'static>],
) -> Vec<Value> {
    let mut offers = Vec::new();
    let words: Vec<_> = c
        .storage
        .iter()
        .filter(|r| r.role == "internal")
        .map(|r| (r.word, r.d, r.initial))
        .collect();
    for (word, d, initial) in words {
        let cone = super::groups::cone(c, d, &[]);
        for &avail in &cone {
            let condition = &c.nets[&avail];
            if condition.variable_mask != 1 || condition.fixed_ones != 0 {
                continue;
            }
            let a = s.net_bits[avail][0];
            let in_word = |v| sample_variable(v).0 == word;
            let support = s.bdd.support(a);
            if support.is_empty() || !support.iter().copied().all(in_word) {
                continue;
            }
            for &guard in cone.range(avail + 1..) {
                let n = &c.nets[&guard];
                if n.variable_mask != 1 || n.fixed_ones != 0 || !matches!(n.op, "both" | "and") {
                    continue;
                }
                let g = s.net_bits[guard][0];
                if g < 2 || g == a || s.bdd.and(a, g) != g {
                    continue;
                }
                let e = s.bdd.exists(g, &in_word);
                if e < 2 || s.bdd.and(a, e) != g || s.bdd.support(e).iter().copied().any(in_word) {
                    continue;
                }
                let Some(event) = realize(s, c, guard, e, word) else {
                    continue;
                };
                let edge = triggers.iter().find(|t| t.0 == e && t.1.is_some());
                if let Some((_, Some((pin, _)), name)) = edge {
                    c.sample_edges.insert(event, (*pin, name));
                }
                let p = json!({"cell":"qualified_event","bindings":{"available":avail,"event":event},"equation":["both","available","event"],
                    "state_word":null,"factored_word":word,"proof":"Existential abstraction over old state; reconstructed guard equals original for all states in the certified domain","sample_edge":c.sample_edges.get(&event)});
                offers.push(super::groups::group(
                    c,
                    guard,
                    "qualified_event",
                    &[avail, event],
                    1,
                    p,
                ));
                // Recognize the complete increment, including outer synchronous clear.
                let r = c.storage.iter().find(|r| r.word == word).unwrap();
                let add = &c.nets[&r.write_data];
                let limit = &c.nets[&avail];
                if add.op != "add"
                    || limit.op != "ltu"
                    || !add.inputs.contains(&guard)
                    || !r.write_when.is_empty()
                {
                    continue;
                }
                let q = limit.inputs[0];
                let Some(max) = c.nets[&limit.inputs[1]]
                    .value
                    .filter(|_| c.nets[&limit.inputs[1]].op == "literal")
                else {
                    continue;
                };
                if c.nets[&q].op != "previous"
                    || c.nets[&q].value != Some(word as u32)
                    || !add.inputs.contains(&q)
                    || initial > max
                {
                    continue;
                }
                let mut pins = BTreeMap::from([("q".to_owned(), q), ("event".into(), event)]);
                let mut equation = json!([
                    "select",
                    ["both", ["ltu", "q", max], "event"],
                    ["add", "q", 1],
                    "q"
                ]);
                if let Some((reset, high)) = r.priority_clear {
                    pins.insert("clear".into(), reset);
                    equation = if high {
                        json!(["select", "clear", 0, equation])
                    } else {
                        json!(["select", "clear", equation, 0])
                    };
                }
                if super::functional::equivalent(s, c, d, &pins, &equation) {
                    let ports = pins.values().copied().collect::<Vec<_>>();
                    offers.push(super::groups::group(c,d,"saturating_counter",&ports,32-max.leading_zeros(),
                        json!({"cell":"event_saturating_up","state_word":word,"min":0,"max":max,"initial":initial,"bindings":pins,"equation":equation,"sample_edge":c.sample_edges.get(&event),"proof":"Endpoint-gated unit increment, zero clear and initial in range; exact retained next word checked by ROBDD."})));
                }
            }
        }
    }
    offers
}

fn realize(s: &mut Sample, c: &mut Circuits, root: usize, e: usize, word: usize) -> Option<usize> {
    let mut frontier = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut stack = c.nets[&root].inputs.clone();
    while let Some(k) = stack.pop() {
        if !seen.insert(k) {
            continue;
        }
        let n = &c.nets[&k];
        if n.variable_mask == 1
            && n.fixed_ones == 0
            && !s
                .bdd
                .support(s.net_bits[k][0])
                .iter()
                .any(|&v| sample_variable(v).0 == word)
        {
            frontier.insert(k);
        }
        stack.extend(&n.inputs);
    }
    if let Some(k) = frontier.iter().find(|&&k| s.net_bits[k][0] == e) {
        return Some(*k);
    }
    let pins: Vec<_> = frontier.into_iter().take(32).collect();
    for (i, &l) in pins.iter().enumerate() {
        for &r in &pins[i + 1..] {
            if s.bdd.and(s.net_bits[l][0], s.net_bits[r][0]) != e {
                continue;
            }
            if let Some((&k, _)) = c
                .nets
                .iter()
                .find(|(_, n)| n.op == "and" && n.inputs == [l, r])
            {
                return Some(k);
            }
            let id = s.net_bits.len();
            let mut bits = [0; 32];
            bits[0] = e;
            s.net_bits.push(bits);
            c.nets.insert(
                id,
                Net {
                    op: "and",
                    inputs: vec![l, r],
                    value: None,
                    variable_mask: 1,
                    fixed_ones: 0,
                    kind: "logic",
                    operand_widths: vec![1, 1],
                },
            );
            return Some(id);
        }
    }
    None
}
