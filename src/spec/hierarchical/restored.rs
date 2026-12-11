//! Drop one physical register only when its live bits can be recovered from a
//! complete low prefix of an owned word with a certified modular difference.
use super::*;
use crate::word_updates::gpio::cuts::Net;

pub(in crate::spec) fn candidate(
    c: &Circuits,
    pair: &Value,
    parts: &[Value],
    clock: &Value,
) -> Option<Value> {
    let a = usize::try_from(pair["left"].as_u64()?).ok()?;
    let b = usize::try_from(pair["right"].as_u64()?).ok()?;
    let delta = u32::try_from(pair["difference_mod_2_32"].as_u64()?).ok()?;
    for (left, right, k) in [(a, b, delta), (b, a, delta.wrapping_neg())] {
        if let Some(cfg) = place(c, left, right, k, parts, clock) {
            return Some(cfg);
        }
    }
    None
}
fn place(
    c: &Circuits,
    left: usize,
    right: usize,
    delta: u32,
    parts: &[Value],
    clock: &Value,
) -> Option<Value> {
    let removed = c
        .storage
        .iter()
        .find(|s| s.word == left && s.role == "internal")?;
    let kept = c
        .storage
        .iter()
        .find(|s| s.word == right && s.role == "internal")?;
    let mask = removed.variable_mask;
    if mask == 0 || kept.initial.wrapping_add(delta) != removed.initial {
        return None;
    }
    let prefix = u32::MAX >> (mask.leading_zeros());
    // The observable cone can project even genuinely variable high bits to
    // zero. Demand actual retained lanes for every bit feeding this carry.
    if kept.variable_mask & prefix != prefix {
        return None;
    }
    let old = |w| {
        c.nets
            .iter()
            .find(|(_, n)| n.op == "previous" && n.value == Some(w))
            .map(|(&id, _)| id)
    };
    let l = old(left as u32)?;
    let r = old(right as u32)?;
    if (c.nets[&l].variable_mask & !mask) != 0 {
        return None;
    }
    let mut g = c.clone();
    g.storage.retain(|s| s.word != left);
    g.groups.clear();
    let mut next = *g.nets.keys().next_back()? + 1;
    let mut add = |net: Net| {
        let i = next;
        next += 1;
        g.nets.insert(i, net);
        i
    };
    let node = |op, inputs, value, variable_mask, fixed_ones| Net {
        op,
        inputs,
        value,
        variable_mask,
        fixed_ones,
        operand_widths: vec![],
        kind: "state restoration",
    };
    let constant = |v| node("literal", vec![], Some(v), 0, v);
    let reset_xor = kept.initial & kept.variable_mask;
    let seed = add(constant(reset_xor));
    let raw = add(node(
        "previous",
        vec![],
        Some(right as u32),
        kept.variable_mask,
        kept.initial & !kept.variable_mask,
    ));
    let new_d = add(node(
        "xor",
        vec![kept.d, seed],
        None,
        kept.variable_mask,
        kept.initial & !kept.variable_mask,
    ));
    let offset = add(constant(delta));
    let s = g.storage.iter_mut().find(|s| s.word == right)?;
    s.initial &= !s.variable_mask;
    s.d = new_d;
    g.nets.insert(
        r,
        node(
            "xor",
            vec![raw, seed],
            None,
            kept.variable_mask,
            kept.initial & !kept.variable_mask,
        ),
    );
    let fixed = c.nets[&l].fixed_ones;
    g.nets
        .insert(l, node("add", vec![r, offset], None, mask, fixed));
    let mut stage = Value::Null;
    let mut cfg = whole::place(
        &g,
        parts,
        clock,
        None,
        BTreeMap::new(),
        &mut stage,
        whole::Mode::default(),
    )?;
    cfg["implementation"] = json!("Register bank with modulo-offset reconstruction");
    cfg["state_restoration"] = json!({"removed":left,"kept":right,"offset":delta,"variable_mask":mask,"kept_reset_xor":reset_xor,"source_register_bits_avoided":mask.count_ones(),"scope":"One initialized sample transfer. All pin and publication connections use the restored old word."});
    Some(cfg)
}
