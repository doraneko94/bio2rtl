//! Bit functions at a shared Quantum transfer boundary. Register numbers are
//! leaves of the compiler's word DAG. No machine instructions are decoded here.
use super::{DATA, OE, SAMPLE, WORDS, cone::Cone, sampled};
use crate::{disassembly::Disassembly, structural_sv::bdd::Bdd, word_updates::expressions::Expr};

type Word = [usize; 32];
pub(crate) struct Sample {
    pub bdd: Bdd,
    pub net_bits: Vec<Word>,
    pub guard_functions: std::collections::BTreeMap<usize, usize>,
    pub word_kernel: Option<super::WordKernel>,
    pub live: std::collections::BTreeSet<usize>,
    pub transfer: serde_json::Value,
    pub current: Vec<Word>,
    pub next: Vec<Word>,
    pub input: Word,
    pub data: Word,
    pub oe: Word,
    pub initial: [u32; WORDS],
    pub initial_data: u32,
    pub initial_oe: u32,
    pub read_pc: u64,
    pub wait_pc: u64,
    pub instructions: usize,
}
impl Sample {
    /// All 32 bits of the word must be retained by the caller. The ROBDD
    /// ranges over the existing transfer invariant and arbitrary sampled input.
    pub(crate) fn inductive_ceiling(
        &mut self,
        word: usize,
        candidates: &std::collections::BTreeSet<u32>,
        proved_bounds: &std::collections::BTreeMap<usize, u32>,
    ) -> Option<u32> {
        let mut premise = 1;
        for (&r, &limit) in proved_bounds {
            let outside = binary(&mut self.bdd, "ltu", bits(limit), self.current[r], 1).ok()?[0];
            let inside = self.bdd.not(outside);
            premise = self.bdd.and(premise, inside);
        }
        for &hi in candidates {
            if self.bdd.len() > 160_000 {
                break;
            }
            if self.initial[word] > hi {
                continue;
            }
            let exceeds = |bdd: &mut Bdd, bits_of_word| {
                binary(bdd, "ltu", bits(hi), bits_of_word, 1)
                    .ok()
                    .map(|v| v[0])
            };
            let outside = exceeds(&mut self.bdd, self.current[word])?;
            let leaves = exceeds(&mut self.bdd, self.next[word])?;
            let inside = self.bdd.not(outside);
            let reachable_box = self.bdd.and(premise, inside);
            if reachable_box != 0 && self.bdd.and(reachable_box, leaves) == 0 {
                return Some(hi);
            }
        }
        None
    }
}
/// Inverse of the bit-interleaved BDD variable order used by inspect.
pub(crate) fn sample_variable(index: usize) -> (usize, usize, bool) {
    let stride = usize::from(SAMPLE) + 1;
    let word = index % stride;
    (word, index / stride, word == usize::from(SAMPLE))
}
pub(crate) fn bits(n: u32) -> Word {
    std::array::from_fn(|i| ((n >> i) & 1) as usize)
}
pub(crate) fn binary(b: &mut Bdd, op: &str, x: Word, y: Word, mask: u32) -> Result<Word, String> {
    binary_with_limit(b, op, x, y, mask, usize::MAX)
}
fn binary_with_limit(
    b: &mut Bdd,
    op: &str,
    x: Word,
    y: Word,
    mask: u32,
    limit: usize,
) -> Result<Word, String> {
    let check = |bdd: &Bdd| {
        if bdd.len() > limit {
            Err(format!(
                "Bit-function node budget exceeded after {} BDD nodes during {op}; retained word transfer",
                bdd.len()
            ))
        } else {
            Ok(())
        }
    };
    let mut carry = usize::from(op == "sub");
    let mut value = [0; 32];
    match op {
        "add" | "sub" => {
            for i in 0..(32 - mask.leading_zeros()) as usize {
                check(b)?;
                let k = if op == "sub" { b.not(y[i]) } else { y[i] };
                let xy = b.xor(x[i], k);
                value[i] = b.xor(xy, carry);
                if mask >> i > 1 {
                    carry = b.mux(xy, carry, x[i]);
                }
            }
        }
        "and" | "or" | "xor" => {
            for i in 0..32 {
                check(b)?;
                if mask >> i & 1 == 0 {
                    continue;
                }
                value[i] = match op {
                    "and" => b.and(x[i], y[i]),
                    "or" => b.or(x[i], y[i]),
                    _ => b.xor(x[i], y[i]),
                };
            }
        }
        "shr" | "sar" | "shl" => {
            value = x;
            for (i, &selector) in y.iter().take(5).enumerate() {
                check(b)?;
                let shift = 1 << i;
                let prev = value;
                for (j, v) in value.iter_mut().enumerate() {
                    check(b)?;
                    let k = if op == "shl" {
                        j.checked_sub(shift)
                    } else {
                        j.checked_add(shift)
                    };
                    let moved = k
                        .and_then(|k| prev.get(k))
                        .copied()
                        .unwrap_or(if op == "sar" { prev[31] } else { 0 });
                    *v = b.mux(selector, moved, prev[j]);
                }
            }
        }
        "either" | "both" => {
            let left = x.into_iter().fold(0, |v, k| b.or(v, k));
            let right = y.into_iter().fold(0, |v, k| b.or(v, k));
            value[0] = if op == "both" {
                b.and(left, right)
            } else {
                b.or(left, right)
            };
        }
        "eq" | "ne" | "lts" | "ltu" => {
            let mut result = 0;
            for i in 0..32 {
                check(b)?;
                let diff = b.xor(x[i], y[i]);
                result = if matches!(op, "eq" | "ne") {
                    b.or(result, diff)
                } else {
                    b.mux(
                        diff,
                        if op == "lts" && i == 31 { x[i] } else { y[i] },
                        result,
                    )
                };
            }
            value[0] = if op == "eq" { b.not(result) } else { result };
        }
        _ => return Err(format!("No bit function for word operator {op}")),
    }
    Ok(value)
}
fn serialized(t: &sampled::SampledTransfer) -> serde_json::Value {
    let mut record = serde_json::json!({"implicit_quantum_wait_sites_before_first_sample":t.boot_wait_sites,"proved_width_reductions":t.reductions, "modular_state_relations":super::super::relations::differences(&t.step.graph,&t.step.end.words,&t.seed,&t.live),"nodes": t.step.graph.nodes, "next_word_indices":t.step.end.words,"initial":t.seed,"invariant":t.bounds,"inputs":"x0..x15, pad_data, pad_oe, gpio_mask, sampled_gpio"});
    if let Some(epochs) = &t.epochs {
        record["snapshot_controller"] = epochs.record();
    }
    record
}
fn function_transfer(
    dis: &Disassembly,
    single_tick: bool,
    bounded_loops: bool,
) -> Result<sampled::SampledTransfer, String> {
    let mut t =
        sampled::transfer_at_reads(dis, single_tick, bounded_loops).map_err(|e| e.to_string())?;
    let mut timer = super::profile::Profile::start();
    let (graph, ids) = t.step.graph.normalized();
    t.step.graph = graph;
    for root in &mut t.step.end.words {
        *root = ids[*root];
    }
    t.step.end.changes = ids[t.step.end.changes];
    t.step.end.enable = ids[t.step.end.enable];
    t.step.next = ids[t.step.next];
    for (_, enable, data, oe) in &mut t.step.writes {
        *enable = ids[*enable];
        *data = ids[*data];
        *oe = ids[*oe];
    }
    for (count, history, max) in crate::word_updates::population::bounds(
        &t.step.graph,
        &t.step.end.words,
        &t.seed,
        &t.live,
        &t.bounds,
    ) {
        let mask = u32::MAX >> max.leading_zeros();
        let before = t.bounds[count].possible;
        if before & !mask != 0 {
            t.bounds[count].possible &= mask;
            t.reductions.push(serde_json::json!({"word":count,"history_word":history,"before_possible":before,
                "possible":t.bounds[count].possible,"maximum":max,"initial":t.seed[count],
                "proof":"Seed population equality and modular count delta equal to the incoming bit less the discarded bit on every paired original MUX arm"}));
        }
    }
    let (bounds, nodes) = crate::word_updates::interval::refine(
        &t.step.graph,
        &t.step.end.words,
        &t.seed,
        &t.live,
        &t.bounds,
    );
    for &word in &t.live {
        if bounds[word] != t.bounds[word] {
            t.reductions.push(serde_json::json!({"word":word,"before_possible":t.bounds[word].possible,
                "possible":bounds[word].possible,"minimum":bounds[word].ones,"maximum":bounds[word].possible,
                "initial":t.seed[word],"proof":"Simultaneous unsigned interval closure and seed inclusion on the original modular transfer"}));
            t.bounds[word] = bounds[word];
        }
    }
    timer.mark("normalize_and_refine", nodes.len());
    t.certified_nodes = Some(nodes);
    Ok(t)
}
pub(crate) type DeploymentCuts = (super::cuts::Circuits, u32, u32);

pub(crate) fn listing_cuts(path: &std::path::Path) -> Result<DeploymentCuts, String> {
    let (dis, linked) = crate::disassembly::report_image::read(path)?;
    if linked.is_some() {
        return Err("UNSUPPORTED: the linked code and data can be inventoried by spec; synthesis requires a verified data-memory transfer model".into());
    }
    deployment_cuts(&dis, false)
}

/// Portable deployment uses the same normalized, observable transfer as the
/// selection report, without spending a BDD budget on product recognition.
pub(crate) fn deployment_cuts(
    dis: &Disassembly,
    full_live_words: bool,
) -> Result<(super::cuts::Circuits, u32, u32), String> {
    let t = function_transfer(dis, true, !full_live_words)?;
    if !t.boot_wait_sites.is_empty() {
        return Err("UNSUPPORTED: initial implicit Quantum wait; sample entry is unproved".into());
    }
    Ok((
        if full_live_words {
            super::cuts::Circuits::timing_words(&t)
        } else {
            super::cuts::Circuits::extract(&t)
        },
        t.bounds[OE].possible,
        t.bounds[OE].ones,
    ))
}

/// Keep the already decoded word-level result when bit-function construction
/// reaches its budget. Both reports are built from the very same transfer.
pub(crate) fn inspect_or_words<T>(
    dis: &Disassembly,
    single_tick: bool,
    full: impl FnOnce(Sample, super::cuts::Circuits) -> T,
    partial: impl FnOnce(String, serde_json::Value, super::cuts::Circuits) -> T,
) -> Result<T, String> {
    let mut t = function_transfer(dis, single_tick, true)?;
    let mut timer = super::profile::Profile::start();
    let cone = Cone::new(&t);
    let cuts = super::cuts::Circuits::extract(&t);
    timer.mark("live_word_cuts", cuts.nets.len());
    let functions = bit_functions(&t, &cone, &cuts);
    timer.mark(
        "bit_functions",
        functions.as_ref().map_or(0, |s| s.bdd.len()),
    );
    let result = match functions {
        Ok(mut sample) => {
            if prove_feedback_widths(&mut sample, &mut t, &cuts) {
                let narrowed = super::cuts::Circuits::extract(&t);
                if let Ok(sample) = bit_functions(&t, &Cone::new(&t), &narrowed) {
                    return Ok(full(sample, narrowed));
                }
            }
            full(sample, cuts)
        }
        Err(reason) => partial(
            reason,
            serde_json::json!({"word_resources":cone.inventory(&t),"word_transfer":serialized(&t),"live_words":t.live,"wait_pc":t.wait,"read_pc":t.read,"max_retired_instructions_per_iteration":t.step.end.longest,"initial_output_enable":t.seed[OE],"initial_output_data":t.seed[DATA]}),
            cuts,
        ),
    };
    timer.mark("functional_matching", 1);
    Ok(result)
}

/// A carry inferred by comparison can keep an unmasked software register
/// inside a hardware word. Only consume a candidate width after proving the
/// seed and the full 32-bit D function on the original, unnarrowed transfer.
fn prove_feedback_widths(
    sample: &mut Sample,
    t: &mut sampled::SampledTransfer,
    cuts: &super::cuts::Circuits,
) -> bool {
    if !cuts.nets.values().any(|n| n.op == "ltu") {
        return false;
    }
    // This second bit-function pass serves variable-step feedback. Ordinary
    // constant-step counters already have a range and terminal proof path.
    let feedback: std::collections::BTreeSet<_> = cuts
        .nets
        .values()
        .filter(|n| n.op == "add" && n.inputs.iter().all(|id| cuts.nets[id].variable_mask != 0))
        .flat_map(|n| &n.inputs)
        .map(|id| &cuts.nets[id])
        .filter(|n| n.op == "previous")
        .filter_map(|n| n.value)
        .collect();
    let masks: std::collections::BTreeSet<_> = cuts
        .nets
        .values()
        .filter(|n| n.op == "literal")
        .filter_map(|n| n.value)
        .flat_map(|v| [v, !v])
        .filter(|&v| v != 0 && v != u32::MAX && v & v.wrapping_add(1) == 0)
        .collect();
    let mut changed = false;
    for state in &cuts.storage {
        let possible = t.bounds[state.word].possible;
        if state.word >= DATA
            || !feedback.contains(&(state.word as u32))
            || possible & possible.wrapping_add(1) != 0
            || state.retained_mask & possible != possible
        {
            continue;
        }
        let narrower = masks.range(..possible).copied().collect();
        if let Some(limit) = sample.inductive_ceiling(state.word, &narrower, &Default::default()) {
            t.reductions.push(serde_json::json!({"word":state.word,"initial":state.initial,
                "before_possible":t.bounds[state.word].possible,"maximum":limit,
                "proof":"Initialized full-width D <= mask for every old Q <= mask and every sampled input (ROBDD); other old words have only their previously proved bounds."}));
            t.bounds[state.word].possible &= limit;
            changed = true;
        }
    }
    if changed {
        let (bounds, nodes) = crate::word_updates::interval::refine(
            &t.step.graph,
            &t.step.end.words,
            &t.seed,
            &t.live,
            &t.bounds,
        );
        t.bounds.copy_from_slice(&bounds);
        t.certified_nodes = Some(nodes);
    }
    changed
}

#[cfg(test)]
pub(crate) fn inspect(dis: &Disassembly) -> Result<Sample, String> {
    let t = function_transfer(dis, true, true)?;
    let cone = Cone::new(&t);
    bit_functions(&t, &cone, &super::cuts::Circuits::extract(&t))
}

fn bit_functions(
    t: &sampled::SampledTransfer,
    cone: &Cone,
    cuts: &super::cuts::Circuits,
) -> Result<Sample, String> {
    let mut lanes = Vec::new();
    match ordered_functions(t, cone, cuts, &[], &mut lanes) {
        Err(first) if !lanes.is_empty() => {
            let mut s = ordered_functions(t, cone, cuts, &lanes, &mut Vec::new())?;
            s.transfer["bdd_order_retry"] = serde_json::json!({"first_attempt":first,
                "operand_variable_ids_in_bit_order":lanes,"node_budget_per_order":160_000});
            Ok(s)
        }
        result => result,
    }
}

fn ordered_functions(
    t: &sampled::SampledTransfer,
    cone: &Cone,
    cuts: &super::cuts::Circuits,
    order: &[usize],
    alternative: &mut Vec<usize>,
) -> Result<Sample, String> {
    let mut bdd = Bdd::with_operand_order(
        (0..32).flat_map(|i| (0..=SAMPLE).map(move |r| format!("{r}.{i}"))),
        order,
    );
    let current: Vec<Word> = t
        .bounds
        .iter()
        .enumerate()
        .map(|(r, v)| {
            std::array::from_fn(|i| {
                if (v.possible ^ v.ones) >> i & 1 == 0 {
                    ((v.ones >> i) & 1) as usize
                } else {
                    bdd.vars[&format!("{r}.{i}")]
                }
            })
        })
        .collect();
    let mut nodes = vec![[0; 32]; t.step.graph.nodes.len()];
    for (index, n) in t.step.graph.nodes.iter().enumerate() {
        let mask = cone.variable(index);
        let fixed = cone.constant(index);
        if mask == 0 {
            nodes[index] = bits(fixed);
            continue;
        }
        if bdd.len() > 160_000 {
            return Err(format!(
                "Bit-function node budget exceeded after {} BDD nodes at word {index}; retained word transfer",
                bdd.len()
            ));
        }
        nodes[index] = match *n {
            Expr::Constant(x) => bits(x),
            Expr::Register(r) => current[r as usize],
            Expr::Binary(op, l, r) => {
                binary_with_limit(&mut bdd, op, nodes[l], nodes[r], mask, 160_000).inspect_err(
                    |_| {
                        // GPIO and state may use unrelated physical bit offsets.
                        // When a carry or comparison exhausts its budget, try one
                        // fresh order pairing its actual single-variable operands.
                        if order.is_empty()
                            && matches!(op, "add" | "sub" | "ltu" | "lts" | "eq" | "ne")
                        {
                            for (left, right) in nodes[l].into_iter().zip(nodes[r]) {
                                if let (Some((a, 0, 1)), Some((b, 0, 1))) =
                                    (bdd.decision(left), bdd.decision(right))
                                {
                                    for v in [a, b] {
                                        if !alternative.contains(&v) {
                                            alternative.push(v);
                                        }
                                    }
                                }
                            }
                        }
                    },
                )?
            }
            Expr::Select(c, t, f) => {
                let cond = nodes[c].into_iter().fold(0, |a, x| bdd.or(a, x));
                std::array::from_fn(|i| bdd.mux(cond, nodes[t][i], nodes[f][i]))
            }
        };
        for (bit, v) in nodes[index].iter_mut().enumerate() {
            if mask >> bit & 1 == 0 {
                *v = ((fixed >> bit) & 1) as usize;
            }
        }
    }
    let next: Vec<_> = t.step.end.words.iter().map(|&n| nodes[n]).collect();
    let mut transfer = serialized(t);
    transfer["resources"] = cone.inventory(t);
    transfer["bit_function_nodes"] = bdd.len().into();
    Ok(Sample {
        guard_functions: cuts
            .nets
            .iter()
            .filter_map(|(id, n)| (n.op == "select").then_some((*id, n)))
            .map(|(_, n)| n.inputs[0])
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|id| (id, nodes[id].iter().fold(0, |g, &b| bdd.or(g, b))))
            .collect(),
        net_bits: nodes,
        word_kernel: cuts.kernel(&Default::default()),
        live: t.live.clone(),
        transfer,
        bdd,
        input: current[SAMPLE as usize],
        data: next[DATA],
        oe: next[OE],
        current,
        next,
        initial: t.seed,
        initial_data: t.seed[DATA],
        initial_oe: t.seed[OE],
        read_pc: t.read,
        wait_pc: t.wait,
        instructions: t.step.end.longest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn full_word_feedback_certificate_checks_seed_and_a_reachable_escape() {
        let dis = crate::disassembly::parse(include_str!(
            "../../../examples/serial_pdm_8bit/program.dis"
        ))
        .unwrap();
        let mut s = inspect(&dis).unwrap();
        let word = 1;
        s.current[word] = std::array::from_fn(|i| s.bdd.vars[&format!("{word}.{i}")]);
        s.next[word] = s.current[word];
        let hi = BTreeSet::from([15]);
        let companions = BTreeMap::new();
        s.initial[word] = 0;
        assert_eq!(s.inductive_ceiling(word, &hi, &companions), Some(15));
        s.initial[word] = 16;
        assert_eq!(s.inductive_ceiling(word, &hi, &companions), None);
        s.initial[word] = 0;
        // Every 4-bit state is reachable through the operand. A separate input
        // permits 15 -> 16 even if no short trace happens to exercise it.
        s.next[word] = s.input;
        s.next[word][4..].fill(0);
        let terminal = binary(&mut s.bdd, "eq", s.current[word], bits(15), 1).unwrap()[0];
        s.next[word][4] = s.bdd.and(terminal, s.input[7]);
        assert_eq!(s.inductive_ceiling(word, &hi, &companions), None);
    }
}
