//! Bind external buses and old-state operands to exact decision functions.
use super::*;

pub(super) fn operand(
    s: &mut Sample,
    t: &[Trigger<'_>],
    words: &[(usize, usize)],
    bus: &[usize; 32],
    width: usize,
) -> Option<Operand> {
    if bus[width..].iter().any(|&v| v != 0) {
        return None;
    }
    if let Some(pins) = bus[..width]
        .iter()
        .map(|v| s.input.iter().position(|x| x == v && *x > 1))
        .collect::<Option<Vec<_>>>()
    {
        return Some(Operand::Parallel(pins));
    }
    let &(hold, _) = words
        .iter()
        .find(|&&(r, w)| w == width && s.current[r][..width] == bus[..width])?;
    serial_source(s, t, words, hold, width).map(Operand::Stored)
}

pub(super) fn compare(s: &mut Sample, c: &Circuits, t: &[Trigger<'_>]) -> Option<Transfer> {
    let words = state_words(s);
    let n = s.initial_oe.count_ones() as usize;
    if !(1..=3).contains(&n) || s.initial_data & s.initial_oe != 0 {
        return None;
    }
    let mut flags = Vec::new();
    for pin in (0..32).filter(|i| s.initial_oe >> i & 1 != 0) {
        let (r, bit) = words.iter().find_map(|&(r, w)| {
            (0..w)
                .find(|&b| s.next[r][b] == s.data[pin])
                .map(|b| (r, b))
        })?;
        flags.push((pin, r, bit));
    }
    for net in c.nets.values().filter(|n| n.op == "ltu") {
        let [a, b] = net.inputs[..] else { continue };
        let (a, b) = (s.net_bits[a], s.net_bits[b]);
        let w = a.iter().rposition(|v| *v != 0).map_or(0, |i| i + 1);
        if w == 0 || w > 16 || b.iter().rposition(|v| *v != 0) != Some(w - 1) {
            continue;
        }
        let Some(left) = operand(s, t, &words, &a, w) else {
            continue;
        };
        let Some(right) = operand(s, t, &words, &b, w) else {
            continue;
        };
        let mut lt = 0;
        let mut eq = 1;
        for i in 0..w {
            let dif = s.bdd.xor(a[i], b[i]);
            lt = s.bdd.mux(dif, b[i], lt);
            let same = s.bdd.not(dif);
            eq = s.bdd.and(eq, same);
        }
        let le = s.bdd.or(lt, eq);
        let gt = s.bdd.not(le);
        let ge = s.bdd.not(lt);
        for (edge, clk) in rising(t) {
            let (_, r, b) = flags[0];
            for reset in super::super::capture::input_support(s, s.next[r][b]) {
                let reset = usize::from(reset);
                for active_high in [false, true] {
                    let run = if active_high {
                        s.bdd.not(s.input[reset])
                    } else {
                        s.input[reset]
                    };
                    let bindings = flags
                        .iter()
                        .map(|&(pin, r, b)| {
                            [("lt", lt), ("eq", eq), ("gt", gt), ("ge", ge), ("le", le)]
                                .into_iter()
                                .find_map(|(kind, v)| {
                                    let val = s.bdd.mux(edge, v, s.current[r][b]);
                                    (s.bdd.and(run, val) == s.next[r][b])
                                        .then_some((kind.to_owned(), pin))
                                })
                        })
                        .collect::<Option<Vec<_>>>();
                    if let Some(outputs) = bindings {
                        return Some(Transfer::Compare {
                            left,
                            right,
                            clk,
                            reset,
                            active_high,
                            outputs,
                        });
                    }
                }
            }
        }
    }
    None
}

pub(super) fn reload(s: &mut Sample, c: &Circuits, t: &[Trigger<'_>]) -> Option<Transfer> {
    let states = state_words(s);
    for &(r, w) in &states {
        if w > 24 || s.initial_oe.count_ones() as usize != w + 1 {
            continue;
        }
        let old = s.current[r];
        let term = old[..w].iter().fold(1, |v, &b| s.bdd.and(v, b));
        let mut observed = s.next[r][..w].to_vec();
        let flag = observed.iter().fold(1, |v, &b| s.bdd.and(v, b));
        observed.push(flag);
        let Some(outputs) = pads(s, &observed) else {
            continue;
        };
        let mut sum = Vec::new();
        let mut carry = 1;
        for &bit in &old[..w] {
            sum.push(s.bdd.xor(bit, carry));
            carry = s.bdd.and(bit, carry);
        }
        for &id in c.nets.keys() {
            let bus = s.net_bits[id];
            let Some(Operand::Parallel(preset)) = operand(s, t, &states, &bus, w) else {
                continue;
            };
            for (edge, clk) in rising(t) {
                for reset in super::super::capture::input_support(s, s.next[r][0]) {
                    let reset = usize::from(reset);
                    for active_high in [false, true] {
                        let run = if active_high {
                            s.bdd.not(s.input[reset])
                        } else {
                            s.input[reset]
                        };
                        if (0..w).all(|i| {
                            let advance = s.bdd.mux(term, bus[i], sum[i]);
                            let updated = s.bdd.mux(edge, advance, old[i]);
                            s.bdd.and(run, updated) == s.next[r][i]
                        }) {
                            return Some(Transfer::Reload {
                                preset,
                                clk,
                                reset,
                                active_high,
                                outputs,
                            });
                        }
                    }
                }
            }
        }
    }
    None
}
