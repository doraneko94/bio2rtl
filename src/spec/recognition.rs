//! Recover counting chains by checking their bit functions for every input and
//! state satisfying the compiler's invariant. Allocation consumes only exposed taps.
use super::{Feature, FunctionGraph, Kind};
use crate::word_updates::gpio::functions::Sample;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Lane {
    register: usize,
    bit: usize,
    before: usize,
    after: usize,
    toggles: usize,
}

// Accept a pulse only when the same predicate both drives its pad and clears
// the counter. The equality check includes the no-edge and wrap paths.
pub(super) type Trigger<'a> = (usize, Option<(u8, u32)>, &'a str);

fn terminal_pulses(
    s: &mut Sample,
    g: &mut FunctionGraph,
    covered: &mut BTreeSet<u8>,
    triggers: &[Trigger<'static>],
) {
    for &r in &s.live {
        if !(1..16).contains(&r) || s.initial[r] != 0 {
            continue;
        }
        let bits = s.current[r].iter().take_while(|&&v| v > 1).count();
        if bits == 0 || s.current[r][bits..].iter().any(|&v| v != 0) {
            continue;
        }
        for &(edge, io, name) in triggers {
            let Some((pin, history)) = io else { continue };
            let mut carry = edge;
            let sum: Vec<_> = s.current[r][..bits]
                .iter()
                .map(|&b| {
                    let v = s.bdd.xor(b, carry);
                    carry = s.bdd.and(b, carry);
                    v
                })
                .collect();
            // A pad is already the terminal predicate. Check reset/update
            // first, before constructing comparison functions for constants.
            for out in 0..32 {
                let fire = s.data[out];
                if covered.contains(&(out as u8))
                    || s.oe[out] != 1
                    || s.initial_oe >> out & 1 == 0
                    || s.initial_data >> out & 1 != 0
                    || fire < 2
                {
                    continue;
                }
                let keep = s.bdd.not(fire);
                if !(0..bits).all(|i| s.bdd.and(keep, sum[i]) == s.next[r][i]) {
                    continue;
                }
                // One satisfying valuation gives a candidate terminal count
                // even if LLVM expresses equality as subtract-and-test-zero.
                // Accept it only if equality is identical on every valuation.
                let mut ones = BTreeSet::new();
                let mut path = fire;
                while let Some((var, lo, hi)) = s.bdd.decision(path) {
                    if lo != 0 {
                        path = lo;
                    } else {
                        ones.insert(var);
                        path = hi;
                    }
                }
                let mut eq = 1;
                let mut limit = 0u64;
                for (i, &bit) in sum.iter().enumerate() {
                    let mut path = bit;
                    while let Some((var, lo, hi)) = s.bdd.decision(path) {
                        path = if ones.contains(&var) { hi } else { lo };
                    }
                    limit |= (path as u64) << i;
                    let v = if path == 1 { bit } else { s.bdd.not(bit) };
                    eq = s.bdd.and(eq, v);
                }
                if (eq != fire && s.bdd.and(edge, eq) != fire) || limit < 2 {
                    continue;
                }
                covered.insert(out as u8);
                g.add(Feature{kind:Kind::CountTriggeredPulse,width:bits,input:Some(pin),edge:name.into(),initial:"0".into(),history:Some(history),outputs:BTreeMap::from([(out as u8,0)]),
                    evidence:json!({"threshold":limit,"reachable_count":[0,limit-1],"pulse_sample_ticks":1,"retrigger":"count clears on terminal edge, then counts the next edge","hierarchy":["sampled edge detector","counter","terminal equality","pulse and simultaneous clear"],"register":r})});
            }
        }
    }
}

/// Candidate endpoints come from the word transfer. Acceptance checks the
/// entire inductive interval, both input levels and both latch states.
fn hysteresis(s: &mut Sample, graph: &mut FunctionGraph, covered: &mut BTreeSet<u8>) {
    let limits: BTreeSet<u32> = s.transfer["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["op"] == "Constant")
        .filter_map(|n| n["args"].as_u64())
        .map(|v| v as u32)
        .filter(|&v| v >= 2)
        .collect();
    for &r in s.live.iter().filter(|&&r| (1..16).contains(&r)) {
        if s.initial[r] != 0 {
            continue;
        }
        let input_bits: BTreeSet<_> = s
            .bdd
            .support(s.next[r][0])
            .into_iter()
            .filter_map(|v| {
                let (_, bit, input) = crate::word_updates::gpio::functions::sample_variable(v);
                input.then_some(bit)
            })
            .collect();
        if input_bits.len() != 1 {
            continue;
        }
        let pin = *input_bits.first().unwrap();
        // A separate live one-bit latch must be published without alteration.
        let latches: Vec<_> = s
            .live
            .iter()
            .copied()
            .filter(|&h| {
                h != r
                    && (1..16).contains(&h)
                    && s.initial[h] == 0
                    && s.current[h][0] > 1
                    && s.current[h][1..].iter().all(|&b| b == 0)
            })
            .flat_map(|h| (0..32).map(move |o| (h, o)))
            .filter(|&(h, o)| {
                s.oe[o] == 1
                    && (s.initial_oe >> o) & 1 == 1
                    && (s.initial_data >> o) & 1 == 0
                    && s.data[o] == s.next[h][0]
                    && !covered.contains(&(o as u8))
            })
            .collect();
        if latches.is_empty() {
            continue;
        }
        for &limit in &limits {
            let mut at_top = 1;
            let mut at_zero = 1;
            let mut less = 0;
            for (i, &b) in s.current[r].iter().enumerate() {
                let low = s.bdd.not(b);
                let one = limit >> i & 1 != 0;
                at_top = s.bdd.and(at_top, if one { b } else { low });
                at_zero = s.bdd.and(at_zero, low);
                less = if one {
                    s.bdd.or(low, less)
                } else {
                    s.bdd.and(low, less)
                };
            }
            if at_top == 0 {
                continue;
            }
            let domain = s.bdd.or(less, at_top);
            let mut inc = s.bdd.not(at_top);
            let mut dec = s.bdd.not(at_zero);
            let mut valid = true;
            for (&b, &actual) in s.current[r].iter().zip(&s.next[r]) {
                let plus = s.bdd.xor(b, inc);
                let minus = s.bdd.xor(b, dec);
                let expected = s.bdd.mux(s.input[pin], plus, minus);
                let diff = s.bdd.xor(expected, actual);
                if s.bdd.and(domain, diff) != 0 {
                    valid = false;
                    break;
                }
                inc = s.bdd.and(inc, b);
                let low = s.bdd.not(b);
                dec = s.bdd.and(dec, low);
            }
            if !valid {
                continue;
            }
            let mut full = 1;
            let mut empty = 1;
            for (i, &b) in s.next[r].iter().enumerate() {
                let low = s.bdd.not(b);
                full = s.bdd.and(full, if limit >> i & 1 == 1 { b } else { low });
                empty = s.bdd.and(empty, low);
            }
            let nonempty = s.bdd.not(empty);
            for &(h, o) in &latches {
                let high = s.bdd.or(full, s.current[h][0]);
                let expected = s.bdd.and(nonempty, high);
                let diff = s.bdd.xor(s.data[o], expected);
                if s.bdd.and(domain, diff) != 0 || !covered.insert(o as u8) {
                    continue;
                }
                let outputs = latches
                    .iter()
                    .filter(|&&(other, p)| other == h && (p == o || !covered.contains(&(p as u8))))
                    .map(|&(_, p)| (p as u8, 0))
                    .collect::<BTreeMap<_, _>>();
                covered.extend(outputs.keys());
                graph.add(Feature{kind:Kind::HysteresisCounter,width:(32-limit.leading_zeros()) as usize,input:Some(pin as u8),edge:"quantum".into(),initial:"0".into(),history:None,
                    outputs,evidence:json!({"reachable_count":[0,limit],"max_count":limit,"update":"sample high: saturating increment; sample low: saturating decrement","latch":"set on next count == maximum, clear on next count == zero, otherwise hold","sample_ticks_per_update":1,"register":r,"latch_register":h,"hierarchy":["saturating up/down counter","endpoint comparators","one-bit output latch"]})});
            }
        }
    }
}

/// Half-quadrature decoding counts changes on A, with direction determined
/// by the sampled A/B relationship. Compare every carry into a visible bit.
fn quadrature(s: &mut Sample, g: &mut FunctionGraph, covered: &mut BTreeSet<u8>, lanes: &[Lane]) {
    for h in lanes {
        let Some(a) = s.input.iter().position(|v| *v == h.after) else {
            continue;
        };
        let change = s.bdd.xor(h.before, s.input[a]);
        for &r in s.live.iter().filter(|&&r| r > 0 && r < 16) {
            if s.bdd.xor(s.current[r][0], s.next[r][0]) != change {
                continue;
            }
            let input_bits = s.bdd.support(s.next[r][1]);
            for b in input_bits.iter().filter_map(|&v| {
                let (_, b, is_input) = crate::word_updates::gpio::functions::sample_variable(v);
                (is_input && b != a).then_some(b)
            }) {
                let different = s.bdd.xor(s.input[a], s.input[b]);
                for up_if_different in [true, false] {
                    let up = if up_if_different {
                        different
                    } else {
                        s.bdd.not(different)
                    };
                    let mut carry = change;
                    let mut width = 0;
                    for (&before, &after) in s.current[r].iter().zip(&s.next[r]) {
                        if before < 2 || s.bdd.xor(before, carry) != after {
                            break;
                        }
                        width += 1;
                        let neq = s.bdd.xor(before, up);
                        let pass = s.bdd.not(neq);
                        carry = s.bdd.and(carry, pass);
                    }
                    if width < 2 {
                        continue;
                    }
                    let outputs: BTreeMap<_, _> = (0..32)
                        .filter(|&p| {
                            s.oe[p] == 1
                                && s.initial_oe >> p & 1 == 1
                                && !covered.contains(&(p as u8))
                        })
                        .filter_map(|p| {
                            s.next[r][..width]
                                .iter()
                                .position(|v| *v == s.data[p])
                                .filter(|&bit| s.initial_data >> p & 1 == s.initial[r] >> bit & 1)
                                .map(|bit| (p as u8, bit))
                        })
                        .collect();
                    let Some(top) = outputs.values().max().copied() else {
                        continue;
                    };
                    if top == 0 {
                        continue;
                    } // A one-bit toggle has no visible direction.
                    covered.extend(outputs.keys());
                    let observable = top + 1;
                    let seed = u64::from(s.initial[r]) % (1u64 << observable);
                    let id=g.add(Feature{kind:Kind::QuadratureCounter,width:observable,input:Some(a as u8),edge:"both".into(),initial:format!("{seed:0observable$b}"),
                        history:Some(s.initial[h.register]>>h.bit&1),outputs,
                        evidence:json!({"decoded_counter_bits":width,"phase_b":b,"increment_if_A_xor_B":up_if_different,"update":"On a sampled change of A increment or decrement modulo the observable width; hold on B-only transitions.","hierarchy":["sampled A edge","A/B direction","up/down counter"]})});
                    g.connections
                        .push(json!({"from":format!("GPIO{b}"),"to":id,"role":"direction input"}));
                }
            }
        }
    }
}
fn state_lanes(chain: &[Lane]) -> Vec<String> {
    chain
        .iter()
        .map(|l| format!("x{}[{}]", l.register, l.bit))
        .collect()
}
fn configured_comparison(s: &mut Sample, chain: &[Lane], pin: usize) -> Option<Feature> {
    let support = s.bdd.support(s.data[pin]);
    let config: Vec<_> = support
        .iter()
        .map(|v| crate::word_updates::gpio::functions::sample_variable(*v))
        .filter_map(|(_, bit, input)| input.then_some(bit))
        .collect();
    if config.is_empty() || config.len() > chain.len() + 1 {
        return None;
    }
    for (when, after) in [("pre-increment", false), ("post-increment", true)] {
        let mut less = 0;
        let mut equal = 1;
        for i in 0..chain.len().max(config.len()) {
            let phase = chain
                .get(i)
                .map_or(0, |b| if after { b.after } else { b.before });
            let field = config.get(i).map_or(0, |&p| s.input[p]);
            let different = s.bdd.xor(phase, field);
            less = s.bdd.mux(different, field, less);
            let same = s.bdd.not(different);
            equal = s.bdd.and(equal, same);
        }
        if equal == s.data[pin] {
            return Some(Feature {
                kind: Kind::ConfiguredCompare,
                width: chain.len(),
                input: None,
                edge: "quantum".into(),
                initial: ((s.initial_data >> pin) & 1).to_string(),
                history: None,
                outputs: BTreeMap::from([(pin as u8, 0)]),
                evidence: json!({"period_ticks":1usize<<chain.len(),"setting_gpio_lsb_first":config,"setting_bits":config.len(),"setting_range":[0,(1usize<<config.len())-1],"comparison_phase":when,"relation":"phase == live unsigned threshold","update":"sample all setting bits on every Quantum; publish result at the following tick","hierarchy":["phase counter","variable equality comparator","pad publication"]}),
            });
        }
        if less == s.data[pin] {
            return Some(Feature {
                kind: Kind::ConfiguredPwm,
                width: chain.len(),
                input: None,
                edge: "quantum".into(),
                initial: ((s.initial_data >> pin) & 1).to_string(),
                history: None,
                outputs: BTreeMap::from([(pin as u8, 0)]),
                evidence: json!({"period_ticks":1usize<<chain.len(),"setting_gpio_lsb_first":config,"setting_bits":config.len(),
                    "setting_range":[0,(1usize<<config.len())-1],"comparison_phase":when,"phase_initial":chain.iter().enumerate().fold(0u32,|a,(i,l)|a|(((s.initial[l.register]>>l.bit)&1)<<i)),
                    "update":"Each sample compares phase < unsigned input field; next Quantum publishes that result.","constant_setting_high_ticks":"min(setting, period_ticks)","hierarchy":["phase counter","sampled setting","unsigned comparator","pad publication"]}),
            });
        }
    }
    None
}
fn changed_lanes(s: &mut Sample) -> Vec<Lane> {
    let mut lanes = Vec::new();
    for r in (1..16).filter(|r| s.live.contains(r)) {
        for bit in 0..32 {
            let before = s.current[r][bit];
            let after = s.next[r][bit];
            if before > 1 && before != after {
                lanes.push(Lane {
                    register: r,
                    bit,
                    before,
                    after,
                    toggles: s.bdd.xor(before, after),
                });
            }
        }
    }
    lanes
}
fn input_triggers(s: &mut Sample, lanes: &[Lane]) -> Vec<Trigger<'static>> {
    let mut triggers = vec![(1, None, "quantum")];
    for pin in 0..32 {
        let input = s.input[pin];
        for h in lanes.iter().filter(|l| l.after == input) {
            // The first sample compares against the program's initialized history.
            let old = s.initial[h.register] >> h.bit & 1;
            let low = s.bdd.not(h.before);
            let low_in = s.bdd.not(input);
            triggers.push((s.bdd.and(low, input), Some((pin as u8, old)), "rising"));
            triggers.push((
                s.bdd.and(h.before, low_in),
                Some((pin as u8, old)),
                "falling",
            ));
        }
    }
    triggers
}
fn mark_edges(
    s: &mut Sample,
    cuts: &mut crate::word_updates::gpio::cuts::Circuits,
    triggers: &[Trigger<'static>],
) {
    for (&id, &guard) in &s.guard_functions {
        if guard < 2 {
            continue;
        }
        if let Some((_, Some((pin, _)), edge)) = triggers
            .iter()
            .find(|(f, input, _)| *f == guard && input.is_some())
        {
            cuts.sample_edges.insert(id, (*pin, edge));
        } else {
            let inverse = s.bdd.not(guard);
            if let Some((_, Some((pin, _)), edge)) = triggers
                .iter()
                .find(|(f, input, _)| *f == inverse && input.is_some())
            {
                cuts.negated_sample_edges.insert(id, (*pin, edge));
            }
        }
    }
}
pub(super) fn retired_edges(s: &mut Sample, cuts: &mut crate::word_updates::gpio::cuts::Circuits) {
    let lanes = changed_lanes(s);
    let triggers = input_triggers(s, &lanes);
    mark_edges(s, cuts, &triggers);
}
pub(super) fn sampled(
    mut s: Sample,
    mut cuts: crate::word_updates::gpio::cuts::Circuits,
) -> FunctionGraph {
    let lanes = changed_lanes(&mut s);
    let mut graph = FunctionGraph::new("Quantum sample transfer");
    graph.kernel = super::cpu::Kernel::extract(&mut s);
    graph.evidence = json!({"method":"Reduced ordered BDD identity on the decoded word transfer and inductive constant-bit bounds",
        "word_transfer":&s.transfer,"read_pc":s.read_pc,"wait_pc":s.wait_pc,"max_retired_instructions_per_iteration":s.instructions,
        "observation":"Initialized loop; inputs sampled once per Quantum; final pad data and enables per iteration. Snapped outputs publish the preceding iteration at the next Quantum. Configure snapped I/O and allow each iteration to retire before the next tick.",
        "retirement_time_proof":"NOT_TESTED","official_rtl_equivalence":"NOT_TESTED"});
    let triggers = input_triggers(&mut s, &lanes);
    let mut phase_chains = Vec::new();
    let mut covered = BTreeSet::<u8>::new();
    super::capture::edge_register(&mut s, &mut graph, &mut covered, &cuts, &triggers);
    super::capture::inspect(&mut s, &mut graph, &mut covered);
    super::capture::window(&mut s, &mut graph, &mut covered);
    quadrature(&mut s, &mut graph, &mut covered, &lanes);
    hysteresis(&mut s, &mut graph, &mut covered);
    terminal_pulses(&mut s, &mut graph, &mut covered, &triggers);
    let active_mask = s.initial_oe;
    let oe = s.oe;
    let enabled = |pin: usize| oe[pin] == 1 && active_mask >> pin & 1 == 1;
    countdowns(&mut s, &mut cuts);
    mark_edges(&mut s, &mut cuts, &triggers);
    super::sample_bank::recognize(&mut s, &mut cuts, &triggers);
    let events = super::factored_events::regenerate(&mut s, &mut cuts, &triggers);
    cuts.groups = super::groups::recognize(&mut s, &cuts);
    graph.evidence["word_transfer"]["initialized_state_bounds"] =
        s.transfer["initialized_state_bounds"].take();
    if !events.is_empty() {
        let mut groups = std::mem::take(&mut cuts.groups);
        groups.extend(events);
        super::functional::select_cover(&cuts, &mut groups, true);
        cuts.groups = groups;
    }
    if let Some(datapath) = super::connected::recognize(&mut s, &cuts, &triggers) {
        datapath.record(&mut graph, &mut covered);
        if let Some(aliases) = s.transfer.get("publication_aliases") {
            graph.evidence["publication_aliases"] = json!({
                "bits": aliases,
                "proof": "Equal initialized bits; the original next-state functions agree for every input whenever the corresponding old bits agree."
            });
        }
    }
    super::shift_ports::annotate(&mut s, &mut cuts, &triggers);
    super::counter_ports::annotate(&mut s, &mut cuts, &triggers);
    graph.circuits = Some(cuts);
    for (trigger, input, edge) in triggers {
        for first in lanes.iter().filter(|l| l.toggles == trigger) {
            let mut chain = vec![*first];
            let mut carry = trigger;
            while let Some(last) = chain.last() {
                carry = s.bdd.and(carry, last.before);
                if carry < 2 {
                    break;
                }
                let next = lanes
                    .iter()
                    .filter(|l| l.toggles == carry && !chain.iter().any(|x| x.before == l.before))
                    .min_by_key(|l| {
                        (
                            l.register != last.register,
                            l.bit != last.bit + 1,
                            l.register,
                            l.bit,
                        )
                    });
                let Some(next) = next else { break };
                chain.push(*next);
            }
            if input.is_none() && chain.len() <= 8 {
                phase_chains.push(chain.clone());
            }
            let mut taps = BTreeMap::new();
            for pin in 0..32 {
                if !enabled(pin) || covered.contains(&(pin as u8)) {
                    continue;
                }
                if let Some(i) = chain.iter().position(|l| {
                    s.data[pin] == l.after
                        && (s.initial_data >> pin) & 1 == (s.initial[l.register] >> l.bit) & 1
                }) {
                    taps.insert(pin as u8, i);
                }
            }
            let Some(&last) = taps.values().max() else {
                continue;
            };
            let internal_width = chain.len();
            chain.truncate(last + 1);
            covered.extend(taps.keys());
            let kind = match (input, taps.len()) {
                (None, 1) => Kind::Periodic,
                (Some(_), 1) if last > 0 => Kind::Divider,
                _ => Kind::Counter,
            };
            let seed = chain
                .iter()
                .rev()
                .map(|l| {
                    if s.initial[l.register] & (1 << l.bit) != 0 {
                        '1'
                    } else {
                        '0'
                    }
                })
                .collect();
            graph.add(Feature{kind,width:chain.len(),input:input.map(|v|v.0),edge:edge.into(),
                initial:seed,history:input.map(|v|v.1),outputs:taps,
                evidence:json!({"internal_carry_chain_bits":internal_width,"state_bits_lsb_first":state_lanes(&chain),
                    "update":"increment modulo 2^width on trigger; hold otherwise","quantum_period_ticks":(kind==Kind::Periodic).then(||format!("{}",num_bigint::BigUint::from(1u32)<<chain.len()))})});
        }
    }
    for chain in phase_chains {
        let period = 1usize << chain.len();
        let initial = chain
            .iter()
            .enumerate()
            .map(|(i, l)| (((s.initial[l.register] >> l.bit) & 1) as usize) << i)
            .sum::<usize>();
        let mut cubes = vec![1; period];
        for (offset, cube) in cubes.iter_mut().enumerate() {
            let value = (initial + offset) % period;
            for (i, l) in chain.iter().enumerate() {
                let term = if (value >> i) & 1 != 0 {
                    l.before
                } else {
                    s.bdd.not(l.before)
                };
                *cube = s.bdd.and(*cube, term);
            }
        }
        for pin in 0..32 {
            if !enabled(pin) || covered.contains(&(pin as u8)) {
                continue;
            }
            if let Some(mut f) = configured_comparison(&mut s, &chain, pin) {
                f.evidence["state_bits_lsb_first"] = json!(state_lanes(&chain));
                let inputs = f.evidence["setting_gpio_lsb_first"].clone();
                let role = if f.kind == Kind::ConfiguredPwm {
                    "sampled duty setting"
                } else {
                    "sampled threshold setting"
                };
                let id = graph.add(f);
                for (bit, p) in inputs.as_array().unwrap().iter().enumerate() {
                    graph
                        .connections
                        .push(json!({"from":format!("GPIO{p}"),"to":id,"role":role,"bit":bit}));
                }
                covered.insert(pin as u8);
                continue;
            }
            let mut waveform = Vec::new();
            for &cube in &cubes {
                let on = s.bdd.and(cube, s.data[pin]);
                if on == 0 {
                    waveform.push(0u8)
                } else if on == cube {
                    waveform.push(1)
                } else {
                    break;
                }
            }
            if waveform.len() != period {
                continue;
            }
            let shortest = (1..=period)
                .find(|n| {
                    period.is_multiple_of(*n)
                        && waveform
                            .iter()
                            .enumerate()
                            .all(|(i, v)| *v == waveform[i % n])
                })
                .unwrap();
            waveform.truncate(shortest);
            let transitions = (0..shortest)
                .filter(|&i| waveform[i] != waveform[(i + 1) % shortest])
                .count();
            if transitions != 2 {
                continue;
            }
            let state = chain
                .iter()
                .map(|l| format!("x{}[{}]", l.register, l.bit))
                .collect::<Vec<_>>();
            let high = waveform.iter().map(|&v| usize::from(v)).sum::<usize>();
            covered.insert(pin as u8);
            graph.add(Feature{kind:Kind::Pwm,width:chain.len(),input:None,edge:"quantum".into(),initial:((s.initial_data>>pin)&1).to_string(),
                history:None,outputs:BTreeMap::from([(pin as u8,0)]),
                evidence:json!({"period_ticks":shortest,"high_ticks":high,"phase_state":state,"sampled_output_after_each_tick":waveform,
                "alternative_decomposition":"common phase counter plus Boolean output comparison; channels with identical phase_state share this counter"})});
        }
    }
    // A shift lane takes its neighbour's old value, including when packed
    // into part of a register. Require the entire published chain at the pins.
    for serial in 0..32 {
        let visible = |lane: &Lane| {
            (0..32).any(|pin| {
                enabled(pin) && !covered.contains(&(pin as u8)) && s.data[pin] == lane.after
            })
        };
        let chain = lanes
            .iter()
            .filter(|l| l.after == s.input[serial] && visible(l))
            .map(|&first| {
                let mut chain = vec![first];
                while let Some(last) = chain.last() {
                    let Some(&next) = lanes
                        .iter()
                        .filter(|l| {
                            visible(l)
                                && l.after == last.before
                                && !chain.iter().any(|c| c.before == l.before)
                        })
                        .min_by_key(|l| {
                            (
                                l.register != last.register,
                                l.bit != last.bit + 1,
                                l.register,
                                l.bit,
                            )
                        })
                    else {
                        break;
                    };
                    chain.push(next);
                }
                chain
            })
            .max_by_key(Vec::len)
            .unwrap_or_default();
        if chain.len() < 2 {
            continue;
        }
        let mut outputs = BTreeMap::new();
        for pin in 0..32 {
            if !enabled(pin) || covered.contains(&(pin as u8)) {
                continue;
            }
            if let Some(i) = chain.iter().position(|l| {
                l.after == s.data[pin]
                    && (s.initial_data >> pin) & 1 == (s.initial[l.register] >> l.bit) & 1
            }) {
                outputs.insert(pin as u8, i);
            }
        }
        if outputs.values().copied().collect::<BTreeSet<_>>().len() != chain.len() {
            continue;
        }
        covered.extend(outputs.keys());
        let initial = chain
            .iter()
            .rev()
            .map(|l| {
                if s.initial[l.register] & (1 << l.bit) != 0 {
                    '1'
                } else {
                    '0'
                }
            })
            .collect();
        graph.add(Feature {
            kind: Kind::ShiftRegister,
            width: chain.len(),
            input: Some(serial as u8),
            edge: "quantum".into(),
            initial,
            history: None,
            outputs,
            evidence: json!({"operation":"shift toward increasing tap index; input enters tap 0",
            "state_bits_input_first":state_lanes(&chain)}),
        });
    }
    // A sampled Boolean network can be one observable part of a larger
    // machine. State variables in its support preclude a combinational label.
    for pad in 0..32 {
        if !enabled(pad) || covered.contains(&(pad as u8)) {
            continue;
        }
        let root = s.data[pad];
        let vars = s.bdd.support(root);
        if !(1..=4).contains(&vars.len()) {
            continue;
        }
        let pins: Option<Vec<_>> = vars
            .iter()
            .map(|&v| {
                let (_, p, input) = crate::word_updates::gpio::functions::sample_variable(v);
                input.then_some(p)
            })
            .collect();
        let Some(pins) = pins else { continue };
        let table: Vec<_> = (0..1usize << pins.len())
            .map(|v| {
                let mut node = root;
                while let Some((var, lo, hi)) = s.bdd.decision(node) {
                    let (_, p, _) = crate::word_updates::gpio::functions::sample_variable(var);
                    node = if v >> pins.binary_search(&p).unwrap() & 1 != 0 {
                        hi
                    } else {
                        lo
                    };
                }
                node
            })
            .collect();
        let id=graph.add(Feature{kind:Kind::LogicGate,width:1,input:None,edge:"quantum".into(),
            initial:((s.initial_data>>pad)&1).to_string(),history:None,outputs:BTreeMap::from([(pad as u8,0)]),
            evidence:json!({"truth_table":table,"input_gpio_lsb_first":pins,"input_count":pins.len(),"result_bits":1,"publish_delay_samples":1})});
        for p in pins {
            graph
                .connections
                .push(json!({"from":format!("GPIO{p}"),"to":id,"role":"sampled operand"}));
        }
        covered.insert(pad as u8);
    }
    for pin in 0..32 {
        if covered.contains(&(pin as u8)) || (s.oe[pin] == 0 && s.initial_oe & (1 << pin) == 0) {
            continue;
        }
        graph.residual.push(format!(
            "GPIO{pin} data, initialization or output enable has no assigned model"
        ));
    }
    if graph.features.is_empty() && graph.residual.is_empty() {
        graph
            .residual
            .push("No observable function recovered".into());
    }
    graph
}

/// Prove a saturating countdown with a reload branch from the two child
/// functions. A bounded reload and a non-increasing run branch give an
/// inductive upper bound even if the word invariant kept all 32 bits.
fn countdowns(s: &mut Sample, c: &mut crate::word_updates::gpio::cuts::Circuits) {
    for reg in &mut c.storage {
        if reg.role != "internal" {
            continue;
        }
        let Some(n) = c.nets.get(&reg.d) else {
            continue;
        };
        let [guard, a, b] = *n.inputs.as_slice() else {
            continue;
        };
        let q = s.current[reg.word];
        let nz = q.iter().fold(0, |v, &x| s.bdd.or(v, x));
        let mut borrow = 1;
        let decrement = q.map(|bit| {
            let difference = s.bdd.xor(bit, borrow);
            let low = s.bdd.not(bit);
            borrow = s.bdd.and(borrow, low);
            s.bdd.and(nz, difference)
        });
        for (run, load, reload_on_true) in [(a, b, false), (b, a, true)] {
            if s.net_bits[run] != decrement {
                continue;
            }
            let max = c.nets[&load].variable_mask | c.nets[&load].fixed_ones | reg.initial;
            let bits = 32 - max.leading_zeros();
            if bits == 0 {
                continue;
            }
            reg.feedback = Some("saturating_down_with_reload");
            reg.reload = Some((guard, reload_on_true, load, bits));
            break;
        }
    }
}
