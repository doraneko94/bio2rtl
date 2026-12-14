//! Recognize connected word transfers at the initialized sample boundary. Pin
//! binding consumes only complete, bitwise-checked externally observable cones.
mod terminals;
use super::{recognition::Trigger, *};
use crate::word_updates::gpio::{cuts::Circuits, functions::Sample};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug)]
pub(super) struct SerialSource {
    pub width: usize,
    pub serial: usize,
    pub shift: usize,
    pub store: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Operand {
    Parallel(Vec<usize>),
    Stored(SerialSource),
}

impl Operand {
    pub fn len(&self) -> usize {
        match self {
            Self::Parallel(pins) => pins.len(),
            Self::Stored(source) => source.width,
        }
    }

    fn input_pins(&self) -> Vec<usize> {
        match self {
            Self::Parallel(pins) => pins.clone(),
            Self::Stored(s) => vec![s.serial, s.shift, s.store],
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) enum Transfer {
    Compare {
        left: Operand,
        right: Operand,
        clk: usize,
        reset: usize,
        active_high: bool,
        outputs: Vec<(String, usize)>,
    },
    Reload {
        preset: Vec<usize>,
        clk: usize,
        reset: usize,
        active_high: bool,
        outputs: Vec<usize>,
    },
    Carry {
        operand: Operand,
        tick: usize,
        clear_n: usize,
        output: usize,
    },
    Clamp {
        operand: Operand,
        tick: usize,
        clear_n: usize,
        outputs: Vec<usize>,
    },
    Serial {
        width: usize,
        serial: usize,
        shift: usize,
        store: usize,
        load_n: usize,
        read: usize,
        output: usize,
    },
}

fn rising<'a>(triggers: &'a [Trigger<'a>]) -> impl Iterator<Item = (usize, usize)> + 'a {
    triggers.iter().filter_map(|&(edge, pin, sense)| {
        let (gpio, _) = pin?;
        (sense == "rising").then_some((edge, usize::from(gpio)))
    })
}

fn state_words(s: &Sample) -> Vec<(usize, usize)> {
    s.live
        .iter()
        .copied()
        .filter_map(|r| {
            if !(1..crate::word_updates::gpio::DATA).contains(&r) || s.initial[r] != 0 {
                return None;
            }
            let word = s.current[r];
            let width = word.iter().take_while(|&&v| v > 1).count();
            (width > 0 && word[width..].iter().all(|&v| v == 0)).then_some((r, width))
        })
        .collect()
}

fn pads(s: &Sample, values: &[usize]) -> Option<Vec<usize>> {
    if s.initial_data & s.initial_oe != 0 || s.initial_oe.count_ones() as usize != values.len() {
        return None;
    }
    let mut pins = Vec::new();
    for bit in values {
        let p = (0..32).find(|&i| s.oe[i] == 1 && s.data[i] == *bit && !pins.contains(&i))?;
        pins.push(p);
    }
    Some(pins)
}

/// The compiler may hold a separately packed copy of the result for GPIO.
/// Prove the bit correspondence at reset and after every update.
fn result_pads(s: &mut Sample, word: usize, width: usize) -> Option<Vec<usize>> {
    if let Some(pins) = pads(s, &s.next[word][..width]) {
        return Some(pins);
    }
    if s.initial_oe.count_ones() as usize != width || s.initial_data & s.initial_oe != 0 {
        return None;
    }
    let mut pins = Vec::new();
    let mut relations = Vec::new();
    for bit in 0..width {
        let actual = s.next[word][bit];
        let mut alias = None;
        let p = (0..32).find(|&p| {
            if s.oe[p] != 1 || pins.contains(&p) {
                return false;
            }
            let mismatch = s.bdd.xor(actual, s.data[p]);
            if mismatch == 0 {
                return true;
            }
            // Induct separately on each duplicate bit. Both old bits start
            // equal and their next functions agree under this single premise.
            s.live.iter().any(|&r| {
                (0..32).any(|b| {
                    if s.next[r][b] != s.data[p]
                        || s.current[r][b] <= 1
                        || (s.initial[r] >> b ^ s.initial[word] >> bit) & 1 != 0
                    {
                        return false;
                    }
                    let unequal = s.bdd.xor(s.current[r][b], s.current[word][bit]);
                    let equal = s.bdd.not(unequal);
                    if s.bdd.and(equal, mismatch) == 0 {
                        alias = Some((r, b));
                        return true;
                    }
                    false
                })
            })
        })?;
        if let Some((copy, index)) = alias {
            relations.push(json!({"state":[word,bit],"copy":[copy,index],"gpio":p}));
        }
        pins.push(p);
    }
    s.transfer["publication_aliases"] = json!(relations);
    Some(pins)
}

fn arithmetic(s: &mut Sample, c: &Circuits, triggers: &[Trigger<'_>]) -> Option<Transfer> {
    let states: Vec<_> = c.low_state_words().collect();
    let outputs = s.initial_oe.count_ones() as usize;
    for &(r, w) in &states {
        if w >= 32 || (outputs != 1 && outputs != w) {
            continue;
        }
        let controls = super::capture::input_support(s, s.next[r][0]);
        for (edge, tick) in rising(triggers).filter(|(_, p)| controls.contains(&(*p as u8))) {
            // An input edge is a cube of current and previous sampled levels.
            // Evaluate one active update from zero only to propose an operand.
            let mut levels = BTreeMap::new();
            let mut guard = edge;
            while let Some((var, low, high)) = s.bdd.decision(guard) {
                if low != 0 && high != 0 {
                    break;
                }
                levels.insert(var, low == 0);
                guard = if low == 0 { high } else { low };
            }
            if guard != 1 {
                continue;
            }
            for &reset in &controls {
                let clear_n = usize::from(reset);
                if clear_n == tick {
                    continue;
                }
                let run = s.input[clear_n];
                // Active-low clear has to force the low sum bit low for all states.
                let clear = s.bdd.not(run);
                if s.bdd.and(clear, s.next[r][0]) != 0 {
                    continue;
                }
                let mut next = s.next[r];
                next[w..].fill(0);
                let bus = s.bdd.restrict_word(next, &|v| {
                    let (word, bit, input) =
                        crate::word_updates::gpio::functions::sample_variable(v);
                    if word == r {
                        Some(false)
                    } else if input && bit == clear_n {
                        Some(true)
                    } else {
                        levels.get(&v).copied()
                    }
                });
                let Some(operand) = terminals::operand(s, triggers, &states, &bus, w) else {
                    continue;
                };
                let pins = operand.input_pins();
                let used: BTreeSet<_> = [tick, clear_n]
                    .into_iter()
                    .chain(pins.iter().copied())
                    .collect();
                if used.len() != pins.len() + 2 || used.iter().any(|p| s.initial_oe >> p & 1 != 0) {
                    continue;
                }
                // Validate the proposed physical adder against the unrestricted
                // next-state functions, including the carry, hold and publication.
                let mut old = s.current[r];
                old[w..].fill(0);
                let sum = crate::word_updates::gpio::functions::binary(
                    &mut s.bdd,
                    "add",
                    old,
                    bus,
                    u32::MAX >> (31 - w),
                )
                .ok()?;
                let carry = sum[w];
                let mut matches = |clamp| {
                    (0..w).all(|i| {
                        let value = if clamp {
                            s.bdd.or(sum[i], carry)
                        } else {
                            sum[i]
                        };
                        let update = s.bdd.mux(edge, value, old[i]);
                        s.bdd.and(run, update) == s.next[r][i]
                    })
                };
                if matches(true) {
                    if let Some(outputs) = result_pads(s, r, w) {
                        return Some(Transfer::Clamp {
                            operand,
                            tick,
                            clear_n,
                            outputs,
                        });
                    }
                } else if matches(false) {
                    for flag in &c.storage {
                        if flag.word >= crate::word_updates::gpio::DATA
                            || flag.initial != 0
                            || flag.variable_mask.count_ones() != 1
                        {
                            continue;
                        }
                        let bit = flag.variable_mask.trailing_zeros() as usize;
                        let update = s.bdd.mux(edge, carry, s.current[flag.word][bit]);
                        if s.bdd.and(run, update) == s.next[flag.word][bit]
                            && let Some(p) = pads(s, &[s.next[flag.word][bit]])
                        {
                            return Some(Transfer::Carry {
                                operand,
                                tick,
                                clear_n,
                                output: p[0],
                            });
                        }
                    }
                }
            }
        }
    }
    None
}

fn serial_source(
    s: &mut Sample,
    triggers: &[Trigger<'_>],
    states: &[(usize, usize)],
    hold: usize,
    w: usize,
) -> Option<SerialSource> {
    for &(rx, rw) in states {
        if rw != w || rx == hold {
            continue;
        }
        for (commit, store) in rising(triggers) {
            if !(0..w)
                .all(|i| s.bdd.mux(commit, s.current[rx][i], s.current[hold][i]) == s.next[hold][i])
            {
                continue;
            }
            for (receive, shift) in rising(triggers) {
                if !(1..w).all(|i| {
                    s.bdd.mux(receive, s.current[rx][i - 1], s.current[rx][i]) == s.next[rx][i]
                }) {
                    continue;
                }
                let Some(serial) = (0..32)
                    .find(|&i| s.bdd.mux(receive, s.input[i], s.current[rx][0]) == s.next[rx][0])
                else {
                    continue;
                };
                if [serial, shift, store]
                    .into_iter()
                    .collect::<BTreeSet<_>>()
                    .len()
                    == 3
                {
                    return Some(SerialSource {
                        width: w,
                        serial,
                        shift,
                        store,
                    });
                }
            }
        }
    }
    None
}

fn serial(s: &mut Sample, c: &Circuits, triggers: &[Trigger<'_>]) -> Option<Transfer> {
    let states: Vec<_> = c.low_state_words().collect();
    for &(hold, w) in &states {
        if w < 2 {
            continue;
        }
        for &(tx, tw) in &states {
            // Sign extension can retain extra bits in the transmit register.
            // Prove every shifted bit, the serial pad and its initial value.
            if tw < w || hold == tx {
                continue;
            }
            let Some(p) = pads(s, &[s.next[tx][w - 1]]) else {
                continue;
            };
            if let Some(SerialSource {
                shift,
                store,
                serial,
                ..
            }) = serial_source(s, triggers, &states, hold, w)
            {
                let ctrl = super::capture::input_support(s, s.next[tx][0]);
                for (send, read) in rising(triggers) {
                    for &pin in &ctrl {
                        let load_n = usize::from(pin);
                        if [shift, store, serial, read, load_n, p[0]]
                            .into_iter()
                            .collect::<BTreeSet<_>>()
                            .len()
                            != 6
                        {
                            continue;
                        }
                        if (0..w).all(|i| {
                            let val = if i == 0 { 0 } else { s.current[tx][i - 1] };
                            let shift = s.bdd.mux(send, val, s.current[tx][i]);
                            s.bdd.mux(s.input[load_n], shift, s.current[hold][i]) == s.next[tx][i]
                        }) {
                            return Some(Transfer::Serial {
                                width: w,
                                serial,
                                shift,
                                store,
                                load_n,
                                read,
                                output: p[0],
                            });
                        }
                    }
                }
            }
        }
    }
    None
}

pub(super) fn recognize(s: &mut Sample, c: &Circuits, t: &[Trigger<'_>]) -> Option<Transfer> {
    if !(0..32).all(|i| s.oe[i] == ((s.initial_oe >> i) & 1) as usize) {
        return None;
    }
    arithmetic(s, c, t)
        .or_else(|| serial(s, c, t))
        .or_else(|| terminals::reload(s, c, t))
        .or_else(|| terminals::compare(s, c, t))
}

impl Transfer {
    /// Netlist of the checked stage equations. Port names refer to old-state
    /// outputs and next-state inputs at a single sample boundary.
    fn network(&self) -> Value {
        let mut nodes = BTreeMap::new();
        let mut links = Vec::new();
        let mut node = |id: &str, kind: &str, width: usize, control: String| {
            nodes.insert(
                id.to_owned(),
                json!({"kind":kind,"width":width,"spec":control}),
            );
        };
        let mut connect = |from: &str,
                           output: &str,
                           to: &str,
                           input: &str,
                           width: usize,
                           role: &str| {
            links.push(json!({"from":from,"output":output,"to":to,"input":input,"width":width,"role":role}));
        };
        let gpio = |pins: &[usize]| {
            pins.iter()
                .map(|p| format!("GPIO{p}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Self::Compare {
                left,
                right,
                clk,
                outputs,
                ..
            } => {
                for (label, op) in [("A", left), ("B", right)] {
                    match op {
                        Operand::Stored(src) => {
                            node(
                                "Receive",
                                "serial shift",
                                src.width,
                                format!("GPIO{} rising", src.shift),
                            );
                            node(
                                label,
                                "retained threshold",
                                src.width,
                                format!("GPIO{} rising", src.store),
                            );
                            connect("Receive", "Q", label, "D", src.width, "old_state");
                        }
                        Operand::Parallel(pins) => {
                            node(label, "sampled inputs", pins.len(), gpio(pins))
                        }
                    }
                    connect(label, "Q", "Compare", label, op.len(), "data");
                }
                node(
                    "Compare",
                    "unsigned magnitude comparison",
                    left.len(),
                    String::new(),
                );
                node(
                    "Hold",
                    "held flags",
                    outputs.len(),
                    format!("GPIO{clk} rising"),
                );
                for (kind, pad) in outputs {
                    connect("Compare", kind, "Hold", &format!("GPIO{pad}"), 1, "data");
                }
            }
            Self::Reload {
                preset,
                clk,
                outputs,
                ..
            } => {
                node("Preset", "parallel input", preset.len(), gpio(preset));
                node(
                    "Count",
                    "synchronous load counter",
                    preset.len(),
                    format!("GPIO{clk} rising"),
                );
                node(
                    "Terminal",
                    "all bits set",
                    1,
                    gpio(&outputs[preset.len()..]),
                );
                connect("Preset", "Q", "Count", "D", preset.len(), "data");
                connect("Count", "Q", "Terminal", "count", preset.len(), "old_state");
                connect("Terminal", "full", "Count", "load", 1, "control");
            }
            Self::Carry {
                operand,
                tick,
                clear_n,
                ..
            }
            | Self::Clamp {
                operand,
                tick,
                clear_n,
                ..
            } => {
                let w = operand.len();
                let clock = format!("GPIO{tick} rising, GPIO{clear_n} clear low");
                match operand {
                    Operand::Parallel(pins) => node("Operand", "parallel input", w, gpio(pins)),
                    Operand::Stored(source) => {
                        node("Input", "serial data", 1, gpio(&[source.serial]));
                        node(
                            "Receive",
                            "receive shift register",
                            w,
                            format!("GPIO{} rising", source.shift),
                        );
                        node(
                            "Operand",
                            "parallel storage",
                            w,
                            format!("GPIO{} rising", source.store),
                        );
                        connect("Input", "bit", "Receive", "serial", 1, "data");
                        connect("Receive", "Q", "Operand", "D", w, "old_state");
                    }
                }
                node(
                    "Sum",
                    "unsigned addition",
                    w + 1,
                    "carry and low result".into(),
                );
                node("State", "feedback register", w, clock.clone());
                connect("Operand", "value", "Sum", "B", w, "data");
                connect("State", "Q", "Sum", "A", w, "old_state");
                if let Self::Carry { output, .. } = self {
                    node("Carry", "carry register", 1, clock);
                    node("Output", "GPIO output", 1, gpio(&[*output]));
                    connect("Sum", "low", "State", "D", w, "data");
                    connect("Sum", "carry", "Carry", "D", 1, "data");
                    connect("Carry", "Q", "Output", "DATA", 1, "output");
                } else if let Self::Clamp { outputs, .. } = self {
                    node(
                        "Limit",
                        "saturation selector",
                        w,
                        "carry selects all ones".into(),
                    );
                    node("Output", "GPIO output", w, gpio(outputs));
                    connect("Sum", "low", "Limit", "sum", w, "data");
                    connect("Sum", "carry", "Limit", "select", 1, "control");
                    connect("Limit", "result", "State", "D", w, "data");
                    connect("State", "Q", "Output", "DATA", w, "output");
                }
            }
            Self::Serial {
                width,
                serial,
                shift,
                store,
                load_n,
                read,
                output,
            } => {
                node("Input", "serial data", 1, gpio(&[*serial]));
                node(
                    "Receive",
                    "receive shift register",
                    *width,
                    format!("GPIO{shift} rising"),
                );
                node(
                    "Store",
                    "parallel storage",
                    *width,
                    format!("GPIO{store} rising"),
                );
                node(
                    "Transmit",
                    "parallel load and shift",
                    *width,
                    format!("GPIO{load_n} load low, GPIO{read} rising"),
                );
                node("Output", "serial output", 1, gpio(&[*output]));
                connect("Input", "bit", "Receive", "serial", 1, "data");
                connect("Receive", "Q", "Store", "D", *width, "old_state");
                connect("Store", "Q", "Transmit", "parallel", *width, "old_state");
                connect("Transmit", "MSB", "Output", "DATA", 1, "output");
            }
        }
        json!({"nodes":nodes,"connections":links})
    }
    pub(super) fn record(&self, graph: &mut FunctionGraph, covered: &mut BTreeSet<u8>) {
        let (kind, width, clk, pins, stages) = match self {
            Self::Compare {
                left, clk, outputs, ..
            } => (
                Kind::ConfiguredCompare,
                left.len(),
                *clk,
                outputs.iter().map(|p| p.1).collect(),
                vec![
                    "Unsigned comparison of both old operands",
                    "Clock the comparison flags into independent storage",
                ],
            ),
            Self::Reload {
                preset,
                clk,
                outputs,
                ..
            } => (
                Kind::Counter,
                preset.len(),
                *clk,
                outputs.clone(),
                vec![
                    "Synchronous preset on terminal count",
                    "Increment or hold and publish count and terminal",
                ],
            ),
            Self::Carry {
                operand,
                tick,
                output,
                ..
            } => (
                Kind::FeedbackAccumulator,
                operand.len(),
                *tick,
                vec![*output],
                vec![
                    "Add old residue and sampled operand",
                    "Retain low sum bits as feedback",
                    "Latch carry on the same edge",
                ],
            ),
            Self::Clamp {
                operand,
                tick,
                outputs,
                ..
            } => (
                Kind::FeedbackAccumulator,
                operand.len(),
                *tick,
                outputs.clone(),
                vec![
                    "Add previous total and sampled operand",
                    "Select all ones on carry",
                    "Retain and publish selected sum",
                ],
            ),
            Self::Serial {
                width,
                shift,
                output,
                ..
            } => (
                Kind::BufferedSerialTransfer,
                *width,
                *shift,
                vec![*output],
                vec![
                    "Shift serial input into receive state",
                    "Capture previous receive word on commit",
                    "Load previous committed word independently and shift zero into transmit state",
                ],
            ),
        };
        let outputs: BTreeMap<u8, usize> = pins
            .into_iter()
            .enumerate()
            .map(|(i, p)| (p as u8, i))
            .collect();
        covered.extend(outputs.keys());
        graph.add(Feature{kind,width,input:Some(clk as u8),edge:"rising".into(),initial:"initialized sample boundary".into(),history:None,outputs,
            evidence:json!({"connected_word_transfer":self,"stages":stages,"proof":"BDD identity for all modeled old words and sampled inputs, constant OE and zero seed; physical sampling and initial training are conditional"})});
        graph.evidence["connected_word_transfer"] = json!(self);
        graph.evidence["connected_stages"] = self.network();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::word_updates::gpio::functions::inspect_or_words;

    #[test]
    fn saturation_and_mailbox_variants_preserve_independent_registers() {
        for (listing, expected) in [
            (
                include_str!("../../examples/performance/saturating_integrator_8bit/program.dis"),
                "Clamp",
            ),
            (
                include_str!(
                    "../../examples/performance/saturating_integrator_8bit/alternative.dis"
                ),
                "Clamp",
            ),
            (
                include_str!("../../examples/performance/serial_mailbox_8bit/program.dis"),
                "Serial",
            ),
            (
                include_str!("../../examples/performance/serial_mailbox_8bit/alternative.dis"),
                "Serial",
            ),
        ] {
            let dis = disassembly::parse(listing).unwrap();
            let g = inspect_or_words(&dis, true, recognition::sampled, |reason, _, _| {
                panic!("{reason}")
            })
            .unwrap();
            let matched = &g.evidence["connected_word_transfer"][expected];
            if expected == "Clamp" {
                assert_eq!(matched["operand"].as_array().unwrap().len(), 8);
            } else {
                assert_eq!(matched["width"], 8);
                assert_ne!(matched["store"], matched["shift"]);
            }
        }
    }

    #[test]
    fn serial_adder_requires_old_committed_word_and_held_carry() {
        let code = include_str!("../../examples/serial_pdm_8bit/program.dis");
        let dis = disassembly::parse(code).unwrap();
        for mutation in 0..7 {
            let graph = inspect_or_words(
                &dis,
                true,
                |mut s, cuts| {
                    // Register numbers here describe the frozen fixture, not a recognition rule.
                    match mutation {
                        1 => s.next[9] = s.next[8], // publish receive before latch
                        2 => s.next[8].swap(2, 3),
                        3 => s.data[16] = s.current[11][0], // stale output
                        4 => s.next[10][0] = s.input[1],    // break residue feedback
                        5 => {
                            for bit in &mut s.next[9] {
                                *bit = s.bdd.and(s.input[11], *bit);
                            }
                        }
                        6 => {
                            // A coincident store and shift would capture the new bit.
                            let prev = s.current[6][3];
                            let not_prev = s.bdd.not(prev);
                            let commit = s.bdd.and(not_prev, s.input[3]);
                            s.next[9][0] = s.bdd.mux(commit, s.next[8][0], s.current[9][0]);
                        }
                        _ => (),
                    }
                    recognition::sampled(s, cuts)
                },
                |reason, _, _| panic!("{reason}"),
            )
            .unwrap();
            assert_eq!(
                graph.evidence["connected_word_transfer"]["Carry"]["operand"]["width"] == 8,
                mutation == 0
            );
        }
    }

    #[test]
    fn clamp_must_match_beyond_the_zero_state_used_to_discover_its_operand() {
        let dis = disassembly::parse(include_str!(
            "../../examples/performance/saturating_integrator_8bit/program.dis"
        ))
        .unwrap();
        let graph = inspect_or_words(
            &dis,
            true,
            |mut s, cuts| {
                // From a reachable total of 1, a rising tick with delta=0 must
                // still publish 1. Toggle result bit 1 only when old bit 0 is set.
                let old = s.current[8][0];
                let changed = s.bdd.xor(old, s.next[8][1]);
                assert_ne!(changed, s.next[8][1]);
                s.data[4] = changed;
                s.next[8][1] = changed;
                recognition::sampled(s, cuts)
            },
            |reason, _, _| panic!("{reason}"),
        )
        .unwrap();
        assert!(graph.evidence["connected_word_transfer"].is_null());
    }
}
