//! Recognize enabled accumulators that clear while inactive, with a separate
//! result register capturing the previous nonzero count. Compare whole bit
//! functions including reset priority before describing a pulse measurement.
use super::{Feature, FunctionGraph, Kind};
use crate::word_updates::gpio::functions::Sample;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn input_support(s: &Sample, root: usize) -> BTreeSet<u8> {
    let vars = s.bdd.support(root);
    (0..32)
        .filter(|&i| s.bdd.support(s.input[i]).iter().any(|v| vars.contains(v)))
        .map(|i| i as u8)
        .collect()
}

/// Match independent count and capture edges on the full next-state BDDs.
pub(super) fn edge_register(
    s: &mut Sample,
    g: &mut FunctionGraph,
    covered: &mut BTreeSet<u8>,
    triggers: &[super::recognition::Trigger<'static>],
) {
    let words: Vec<_> = s
        .live
        .iter()
        .copied()
        .filter(|r| (1..16).contains(r))
        .collect();
    for &count in &words {
        let word = s.current[count];
        let width = word.iter().take_while(|&&v| v > 1).count();
        if width == 0 || word[width..].iter().any(|&v| v != 0) || s.initial[count] != 0 {
            continue;
        }
        let control = input_support(s, s.next[count][0]);
        if control.len() != 2 {
            continue;
        }
        for &(edge, pin, sense) in triggers {
            let Some((clock, history)) = pin else {
                continue;
            };
            if !control.contains(&clock) {
                continue;
            }
            let reset = *control.iter().find(|&&p| p != clock).unwrap();
            let run_high = s.bdd.not(s.input[reset as usize]);
            let Some((positive_clear, run)) = [(true, run_high), (false, s.input[reset as usize])]
                .into_iter()
                .find(|&(_, run)| {
                    let mut carry = edge;
                    (0..width).all(|i| {
                        let sum = s.bdd.xor(word[i], carry);
                        carry = s.bdd.and(word[i], carry);
                        s.bdd.and(run, sum) == s.next[count][i]
                    }) && s.next[count][width..].iter().all(|&v| v == 0)
                })
            else {
                continue;
            };
            for &hold in &words {
                if count == hold
                    || s.initial[hold] != 0
                    || s.next[hold][width..].iter().any(|&v| v != 0)
                {
                    continue;
                }
                for &(gate, pin, capture_sense) in triggers {
                    let Some((capture, capture_history)) = pin else {
                        continue;
                    };
                    if capture == reset || capture == clock {
                        continue;
                    }
                    for (order, source) in [
                        ("count then capture", s.next[count]),
                        ("capture then count", word),
                    ] {
                        let Some(reset_effect) =
                            ["clear", "hold", "capture"].into_iter().find(|&effect| {
                                (0..width).all(|i| {
                                    let old = s.current[hold][i];
                                    let update = s.bdd.mux(gate, source[i], old);
                                    let next = match effect {
                                        "clear" => s.bdd.and(run, update),
                                        "hold" => s.bdd.mux(run, update, old),
                                        _ => update,
                                    };
                                    next == s.next[hold][i]
                                })
                            })
                        else {
                            continue;
                        };
                        let mut outputs = BTreeMap::new();
                        for (pin, &v) in s.data.iter().enumerate() {
                            if s.oe[pin] == 1
                                && s.initial_oe >> pin & 1 == 1
                                && s.initial_data >> pin & 1 == 0
                                && !covered.contains(&(pin as u8))
                                && let Some(bit) =
                                    s.next[hold][..width].iter().position(|&b| b == v && b > 1)
                            {
                                outputs.insert(pin as u8, bit);
                            }
                        }
                        if outputs.values().copied().collect::<BTreeSet<_>>().len() != width {
                            continue;
                        }
                        let counter = g.add(Feature {
                            kind: Kind::Counter,
                            width,
                            input: Some(clock),
                            edge: sense.into(),
                            initial: "0".into(),
                            history: Some(history),
                            outputs: BTreeMap::new(),
                            evidence: json!({
                                "word": count, "clear_gpio_active_high": positive_clear.then_some(reset), "clear_gpio":reset,"clear_active_high":positive_clear,
                                "overflow": "wrap", "operation": "increment on sampled edge"
                            }),
                        });
                        covered.extend(outputs.keys());
                        let complete_pads = (0..32).all(|p| {
                            let oe = (s.initial_oe >> p & 1) as usize;
                            s.oe[p] == oe && (oe == 0 || outputs.contains_key(&(p as u8)))
                        }) && outputs.len() == width;
                        let held = g.add(Feature {
                            kind: Kind::DataHold,
                            width,
                            input: Some(capture),
                            edge: capture_sense.into(),
                            initial: "0".into(),
                            history: Some(capture_history),
                            outputs,
                            evidence: json!({
                                "word": hold, "count_source": counter,
                                "clear_gpio_active_high": (reset_effect=="clear" && positive_clear).then_some(reset), "during_count_reset":reset_effect,"complete_pads":complete_pads,"simultaneous_order": order
                            }),
                        });
                        g.connections.push(json!({
                            "from": counter, "to": held, "role": "count bus",
                            "width": width, "simultaneous_order": order
                        }));
                        let clear_role = if positive_clear {
                            "priority clear active high"
                        } else {
                            "priority clear active low"
                        };
                        g.connections.push(
                            json!({"from":format!("GPIO{reset}"),"to":counter,"role":clear_role}),
                        );
                        // A storage bank which continues to capture has no clear
                        // input. Its data already arrives on the counter bus.
                        if reset_effect != "capture" {
                            let role = if reset_effect == "clear" {
                                clear_role
                            } else {
                                "inhibit capture while count reset is asserted"
                            };
                            g.connections.push(json!({"from":format!("GPIO{reset}"),"to":held,"role":role,"active_high":positive_clear}));
                        }
                        break;
                    }
                }
            }
        }
    }
}

pub(super) fn inspect(s: &mut Sample, g: &mut FunctionGraph, covered: &mut BTreeSet<u8>) {
    let live: Vec<_> = s
        .live
        .iter()
        .copied()
        .filter(|i| (1..16).contains(i))
        .collect();
    for &count in &live {
        let word = s.current[count];
        let width = word.iter().take_while(|&&v| v > 1).count();
        if width < 2 || word[width..].iter().any(|&x| x != 0) || s.initial[count] != 0 {
            continue;
        }
        let control = input_support(s, s.next[count][0]);
        if control.is_empty() || control.len() > 2 {
            continue;
        }
        let nonzero = word.iter().take(width).fold(0, |a, &b| s.bdd.or(a, b));
        let full = word.iter().take(width).fold(1, |a, &b| s.bdd.and(a, b));
        let mut carry = 1;
        let increment: Vec<_> = word[..width]
            .iter()
            .map(|&v| {
                let out = s.bdd.xor(v, carry);
                carry = s.bdd.and(carry, v);
                out
            })
            .collect();
        for &pin in &control {
            let clear = control.iter().find(|&&v| v != pin).copied();
            let active = clear.map_or(1, |c| s.bdd.not(s.input[c as usize]));
            let run = s.bdd.and(active, s.input[pin as usize]);
            let sat = [true, false].into_iter().find(|&saturates| {
                increment.iter().enumerate().all(|(i, &v)| {
                    let v = if saturates { s.bdd.or(full, v) } else { v };
                    s.bdd.and(run, v) == s.next[count][i]
                })
            });
            let Some(saturates) = sat else { continue };
            let low = s.bdd.not(s.input[pin as usize]);
            let finish = s.bdd.and(low, nonzero);
            for &last in &live {
                if last == count
                    || s.initial[last] != 0
                    || s.current[last][..width].iter().any(|&v| v < 2)
                {
                    continue;
                }
                if !(0..width).all(|i| {
                    let v = s.bdd.mux(finish, word[i], s.current[last][i]);
                    s.bdd.and(active, v) == s.next[last][i]
                }) {
                    continue;
                }
                let mut taps = BTreeMap::new();
                let mut selectors = Vec::new();
                let result = &s.next[last];
                for pad in 0..32 {
                    if covered.contains(&(pad as u8))
                        || s.oe[pad] != 1
                        || s.initial_oe & (1 << pad) == 0
                        || s.initial_data & (1 << pad) != 0
                    {
                        continue;
                    }
                    if let Some(i) = result[..width].iter().position(|&v| v == s.data[pad]) {
                        taps.insert(pad as u8, i);
                        continue;
                    }
                    if width != 32 {
                        continue;
                    }
                    let possible: Vec<_> = input_support(s, s.data[pad])
                        .difference(&control)
                        .copied()
                        .collect();
                    if possible.len() != 2 {
                        continue;
                    }
                    for k in 0..2 {
                        let (lo, hi) = (possible[k], possible[1 - k]);
                        if !selectors.is_empty() && selectors != [lo, hi] {
                            continue;
                        }
                        for i in 0..8 {
                            let a = s.bdd.mux(s.input[lo as usize], result[i + 8], result[i]);
                            let b = s
                                .bdd
                                .mux(s.input[lo as usize], result[i + 24], result[i + 16]);
                            if s.bdd.mux(s.input[hi as usize], b, a) == s.data[pad] {
                                selectors = vec![lo, hi];
                                taps.insert(pad as u8, i);
                                break;
                            }
                        }
                    }
                }
                if taps.is_empty() {
                    continue;
                }
                covered.extend(taps.keys());
                g.add(Feature{kind:Kind::PulseWidth,width,input:Some(pin),edge:"sampled high level".into(),initial:"0".into(),history:None,outputs:taps,
                    evidence:json!({"current_register":count,"last_register":last,"last_width_bits":width,"clear_gpio_active_high":clear,"byte_select_gpio_lsb_first":selectors,
                    "result_bit":"output tap plus eight times byte select, or output tap for parallel readout","count_high_ticks":true,"saturating":saturates,"resolution_quantum_ticks":1,
                    "max_count":(1u64<<width)-1,"priority":"clear both; else count while high and preserve last; else capture nonzero old count and reset current",
                    "read_during_measurement":true})});
                let id = format!("F{}", g.features.len());
                if let Some(c) = clear {
                    g.connections.push(json!({"from":format!("GPIO{c}"),"to":id,"role":"synchronous_active_high_clear"}))
                }
                for (i, c) in selectors.iter().enumerate() {
                    g.connections.push(json!({"from":format!("GPIO{c}"),"to":id,"role":"result_byte_address","bit":i}))
                }
            }
        }
    }
}

/// Look for a free-running binary phase, edge counter with terminal clear and
/// a latched result. Check whether the terminal edge is included in the result.
pub(super) fn window(s: &mut Sample, g: &mut FunctionGraph, covered: &mut BTreeSet<u8>) {
    let live: Vec<_> = s
        .live
        .iter()
        .copied()
        .filter(|i| (1..16).contains(i))
        .collect();
    let width = |w: &[usize; 32]| {
        let n = w.iter().take_while(|&&b| b > 1).count();
        if w[n..].iter().all(|&v| v == 0) { n } else { 0 }
    };
    for &phase in &live {
        let p = width(&s.current[phase]);
        if p == 0 || s.initial[phase] != 0 {
            continue;
        }
        let mut terminal = 1;
        if !(0..p).all(|i| {
            let x = s.current[phase][i];
            let bit = s.bdd.xor(x, terminal);
            terminal = s.bdd.and(terminal, x);
            bit == s.next[phase][i]
        }) {
            continue;
        }
        let counting = s.bdd.not(terminal);
        for &reg in live.iter().filter(|&&r| r != phase) {
            let n = width(&s.current[reg]);
            if n == 0 || s.initial[reg] != 0 {
                continue;
            }
            let support = input_support(s, s.next[reg][0]);
            let Some(&pin) = support.first().filter(|_| support.len() == 1) else {
                continue;
            };
            let input = s.input[pin as usize];
            for &history in &live {
                for j in 0..32 {
                    let old = s.current[history][j];
                    if old < 2 || s.next[history][j] != input {
                        continue;
                    }
                    let old_low = s.bdd.not(old);
                    let in_low = s.bdd.not(input);
                    for (edge, trigger) in [
                        ("rising", s.bdd.and(old_low, input)),
                        ("falling", s.bdd.and(old, in_low)),
                    ] {
                        let mut carry = trigger;
                        let sum: Vec<_> = s.current[reg][..n]
                            .iter()
                            .map(|&v| {
                                let t = s.bdd.xor(v, carry);
                                carry = s.bdd.and(v, carry);
                                t
                            })
                            .collect();
                        if !(0..n).all(|i| s.next[reg][i] == s.bdd.and(counting, sum[i])) {
                            continue;
                        }
                        for &latch in &live {
                            if width(&s.current[latch]) != n || s.initial[latch] != 0 {
                                continue;
                            }
                            let includes = [true, false].into_iter().find(|&inclusive| {
                                (0..n).all(|i| {
                                    let data = if inclusive { sum[i] } else { s.current[reg][i] };
                                    s.bdd.mux(terminal, data, s.current[latch][i])
                                        == s.next[latch][i]
                                })
                            });
                            let Some(includes) = includes else { continue };
                            let taps: BTreeMap<_, _> = (0u8..32)
                                .filter(|pin| {
                                    !covered.contains(pin)
                                        && s.oe[*pin as usize] == 1
                                        && s.initial_oe & (1 << pin) != 0
                                        && s.initial_data & (1 << pin) == 0
                                })
                                .filter_map(|pin| {
                                    s.next[latch][..n]
                                        .iter()
                                        .position(|&v| v == s.data[pin as usize])
                                        .map(|i| (pin, i))
                                })
                                .collect();
                            if taps.is_empty() {
                                continue;
                            }
                            covered.extend(taps.keys());
                            let timer=g.add(Feature{kind:Kind::Timer,width:p,input:None,edge:"quantum".into(),initial:"0".into(),history:None,outputs:BTreeMap::new(),
                                evidence:json!({"phase_register":phase,"period_ticks":1u64<<p,"terminal":"all phase bits set before increment"})});
                            let counter=g.add(Feature{kind:Kind::Counter,width:n,input:Some(pin),edge:edge.into(),initial:"0".repeat(n),history:Some((s.initial[history]>>j)&1),outputs:BTreeMap::new(),
                                evidence:json!({"register":reg,"terminal_clear_from":timer,"working_sum":"old count plus sampled input edge"})});
                            let result=g.add(Feature{kind:Kind::DataHold,width:n,input:None,edge:"window expiry".into(),initial:"0".repeat(n),history:None,outputs:taps,
                                evidence:json!({"register":latch,"include_terminal_input_edge":includes,"hold":"until next window expires"})});
                            g.connections.extend([json!({"from":timer,"to":result,"role":"capture_enable"}),json!({"from":counter,"to":result,"role": if includes {"capture sum before clear"}else{"capture old count before clear"}}),json!({"from":timer,"to":counter,"role":"clear on capture"})]);
                        }
                    }
                }
            }
        }
    }
}
