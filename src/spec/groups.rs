//! Interpret connected cuts of the shared word graph. A group is an alternate
//! implementation boundary. Its member nets still belong to the original DAG.
use super::*;
use crate::word_updates::gpio::{
    cuts::{Circuits, Storage},
    functions::{Sample, sample_variable},
};

pub(super) fn cone(c: &Circuits, root: usize, ports: &[usize]) -> BTreeSet<usize> {
    let mut nodes = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(i) = stack.pop() {
        if !ports.contains(&i) && c.nets[&i].kind != "wire" && nodes.insert(i) {
            stack.extend(&c.nets[&i].inputs);
        }
    }
    nodes
}
pub(super) fn group(
    c: &Circuits,
    root: usize,
    kind: &str,
    ports: &[usize],
    width: u32,
    parameters: Value,
) -> Value {
    json!({"kind":kind,"root":root,"width_bits":width,"boundary_nets":ports,
        "member_nets":cone(c,root,ports),"parameters":parameters})
}
fn qnet(c: &Circuits, reg: &Storage) -> Option<usize> {
    c.nets
        .iter()
        .find(|(_, n)| n.op == "previous" && n.value == Some(reg.word as u32))
        .map(|(&i, _)| i)
}
fn pin(s: &Sample, bit: usize) -> Option<usize> {
    (bit > 1)
        .then(|| s.input.iter().position(|&v| v == bit))
        .flatten()
}
fn shift(s: &Sample, c: &Circuits, r: &Storage) -> Option<Value> {
    let mask = r.variable_mask;
    if !mask.wrapping_add(1).is_power_of_two() && mask != u32::MAX {
        return None;
    }
    let width = mask.count_ones() as usize;
    if width < 2 || r.priority_clear.is_some() {
        return None;
    }
    let bits = &s.net_bits[r.write_data];
    let q = &s.current[r.word];
    for right in [true, false] {
        let (moved, insert) = if right {
            (bits[..width - 1] == q[1..width], width - 1)
        } else {
            (bits[1..width] == q[..width - 1], 0)
        };
        if moved && let Some(input) = pin(s, bits[insert]) {
            let mut ports = vec![
                qnet(c, r)?,
                *c.nets.iter().find(|(_, n)| n.op == "sample")?.0,
            ];
            ports.extend(r.write_when.iter().map(|g| g.0));
            return Some(group(
                c,
                r.d,
                "serial_shift",
                &ports,
                width as u32,
                json!({"word":r.word,
                "direction":if right{"right"}else{"left"},"serial_gpio":input,"write_when":r.write_when,
                "sampled_edge":r.write_when.first().and_then(|(id,high)|if *high{c.sample_edges.get(id)}else{c.negated_sample_edges.get(id)}),
                "initial":r.initial,"proof":"All shifted bit functions equal the corresponding previous-state bits and the inserted bit equals a sampled GPIO."}),
            ));
        }
    }
    None
}
// Infer command predicates at the two endpoints. Verify the entire next word
// for every value in the inductive interval, symbolically in all OTHER inputs.
fn saturation(s: &mut Sample, c: &Circuits, r: &Storage) -> Option<Value> {
    let q = qnet(c, r)?;
    let nodes = cone(c, r.d, &[]);
    let maxima: BTreeSet<_> = nodes
        .iter()
        .filter_map(|id| {
            let n = &c.nets[id];
            if n.kind != "comparator" {
                return None;
            }
            let other = *n.inputs.iter().find(|&&i| i != q)?;
            if !n.inputs.contains(&q) || c.nets[&other].op != "literal" {
                return None;
            }
            c.nets[&other].value.filter(|v| (2..=255).contains(v))
        })
        .collect();
    for max in maxima {
        if r.initial > max {
            continue;
        }
        let at = |s: &mut Sample, k: u32| {
            s.bdd.restrict_word(s.next[r.word], &|index| {
                let (word, bit, _) = sample_variable(index);
                (word == r.word).then(|| (k >> bit) & 1 != 0)
            })
        };
        let at_zero = at(s, 0);
        let up = at_zero[0];
        if up < 2 || at_zero[1..].iter().any(|&b| b != 0) {
            continue;
        }
        let at_max = at(s, max);
        let down = if max & 1 != 0 {
            s.bdd.not(at_max[0])
        } else {
            at_max[0]
        };
        let name = |f| {
            c.nets.iter().find_map(|(&id, n)| {
                (n.variable_mask == 1 && n.fixed_ones == 0 && s.net_bits[id][0] == f).then_some(id)
            })
        };
        let Some(inc) = name(up) else { continue };
        let dec = name(down);
        for clear_on_idle in [false, true] {
            if clear_on_idle && r.priority_clear.is_none() {
                continue;
            }
            let dec = if clear_on_idle || down == 0 {
                None
            } else if dec.is_some() && s.bdd.and(up, down) == 0 {
                dec
            } else {
                continue;
            };
            let valid = (0..=max).all(|k| {
                let next = at(s, k);
                next.iter().enumerate().all(|(bit, &actual)| {
                    let value = |v: u32| ((v >> bit) & 1) as usize;
                    let idle = if clear_on_idle { 0 } else { value(k) };
                    let other = if dec.is_some() {
                        s.bdd.mux(down, value(k.saturating_sub(1)), idle)
                    } else {
                        idle
                    };
                    s.bdd.mux(up, value((k + 1).min(max)), other) == actual
                })
            });
            if valid {
                let mut ports = vec![q, inc];
                ports.extend(dec);
                return Some(group(
                    c,
                    r.d,
                    "saturating_counter",
                    &ports,
                    32 - max.leading_zeros(),
                    json!({"word":r.word,"min":0,"max":max,"initial":r.initial,"increment_when":inc,"decrement_when":dec,
                    "idle":if clear_on_idle{"clear"}else{"hold"},"commands_mutually_exclusive":dec.is_some(),
                    "proof":"Initial value is in range. All 32 next-state bits agree for each count in the closed interval and arbitrary values of all other inputs."}),
                ));
            }
        }
    }
    None
}
fn hysteresis(s: &mut Sample, c: &Circuits, r: &Storage) -> Option<Value> {
    if r.variable_mask != 1 {
        return None;
    }
    let q = qnet(c, r)?;
    let nodes = cone(c, r.d, &[]);
    let comparators = nodes
        .iter()
        .filter(|i| c.nets[i].op == "ltu")
        .copied()
        .collect::<Vec<_>>();
    for &hi in &comparators {
        let [k, src] = c.nets[&hi].inputs[..] else {
            continue;
        };
        let Some(lower_on) = c.nets[&k].value.filter(|_| c.nets[&k].op == "literal") else {
            continue;
        };
        for &lo in &comparators {
            let [input, j] = c.nets[&lo].inputs[..] else {
                continue;
            };
            let Some(upper_off) = c.nets[&j].value.filter(|_| c.nets[&j].op == "literal") else {
                continue;
            };
            if src != input || upper_off == 0 || upper_off > lower_on || lower_on == u32::MAX {
                continue;
            }
            let hold = s.bdd.mux(s.net_bits[lo][0], 0, s.current[r.word][0]);
            if s.bdd.or(s.net_bits[hi][0], hold) == s.next[r.word][0] {
                return Some(group(
                    c,
                    r.d,
                    "hysteresis",
                    &[src, q],
                    1,
                    json!({"input_net":src,"set_at_or_above":lower_on+1,"clear_at_or_below":upper_off-1,"initial":r.initial}),
                ));
            }
        }
    }
    None
}
pub(super) fn recognize(s: &mut Sample, c: &Circuits) -> Vec<Value> {
    let mut out = Vec::new();
    for r in c
        .storage
        .iter()
        .filter(|r| r.role == "internal" && r.variable_mask != 0)
    {
        out.extend(shift(s, c, r));
        out.extend(hysteresis(s, c, r));
        out.extend(saturation(s, c, r));
        if r.feedback == Some("wrapping_up")
            && r.write_when.is_empty()
            && r.priority_clear.is_none()
        {
            for (&id, n) in &c.nets {
                if n.op == "ltu"
                    && n.inputs[0] == r.d
                    && let Some(q) = qnet(c, r)
                {
                    let threshold = n.inputs[1];
                    out.push(group(c,id,"phase_compare",&[q,threshold],r.variable_mask.count_ones(),
                        json!({"counter_root":r.d,"counter_word":r.word,"initial":r.initial,"period_samples":u64::from(r.variable_mask)+1,"threshold_net":threshold,"comparison":"updated_phase < threshold"})));
                }
            }
        }
    }
    for (&id, n) in &c.nets {
        if n.op == "select" {
            let [guard, t, f] = n.inputs[..] else {
                continue;
            };
            let a = &c.nets[&t];
            let b = &c.nets[&f];
            if a.op == "sub"
                && b.op == "sub"
                && a.inputs[0] == b.inputs[1]
                && a.inputs[1] == b.inputs[0]
                && c.nets.iter().any(|(k, cmp)| {
                    cmp.op == "ltu"
                        && cmp.inputs == b.inputs
                        && s.net_bits[*k][0] == s.guard_functions[&guard]
                })
            {
                out.push(group(
                    c,
                    id,
                    "unsigned_absolute_difference",
                    &a.inputs,
                    *a.operand_widths.iter().max().unwrap(),
                    json!({"larger_minus_smaller":true}),
                ));
            }
        }
        if n.op == "add" {
            let mut pending = vec![id];
            let mut pins = BTreeSet::new();
            let mut ports = vec![];
            let valid = loop {
                let Some(k) = pending.pop() else { break true };
                let op = &c.nets[&k];
                if op.op == "add" {
                    pending.extend(&op.inputs)
                } else if op.variable_mask == 1
                    && op.fixed_ones == 0
                    && let Some(p) = pin(s, s.net_bits[k][0])
                    && pins.insert(p)
                {
                    ports.push(k)
                } else {
                    break false;
                }
            };
            if valid && pins.len() > 1 {
                out.push(group(
                    c,
                    id,
                    "population_count",
                    &ports,
                    usize::BITS - pins.len().leading_zeros(),
                    json!({"gpio":pins,"max":pins.len()}),
                ));
            }
        }
    }
    super::functional::recognize(s, c, &mut out);
    out
}
