//! Observe the machine-derived event IR. Product requirements and part profiles are not inputs.
use super::*;
use crate::event_sim::{Program, Simulator, i2c::Harness};
use std::collections::BTreeMap;

const EDGE_BUDGET: usize = 4096;

fn unknown(reason: &str) -> Value {
    json!({"family":null,"method":"uncharacterized","scope":reason,"properties":{}})
}

pub(super) fn analyze(ir: &Value, io: &[Value], sampled: bool) -> Value {
    let run = || -> Result<Value> {
        let pins = |kind| {
            io.iter()
                .filter(|p| p["electrical_kind"] == kind)
                .filter_map(|p| p["bio_gpio"].as_u64().filter(|b| *b < 32).map(|b| b as u32))
                .collect::<Vec<_>>()
        };
        let inputs = pins("direct_input");
        let [clock] = inputs.as_slice() else {
            return Ok(unknown("Requires a single external clock input"));
        };
        if !io
            .iter()
            .any(|p| p["bio_gpio"] == *clock && p["clock_source"] == true)
        {
            return Ok(unknown("No external clock binding"));
        }
        let program = Program::read(ir, false)?;
        if sampled && let [data] = pins("open_drain").as_slice() {
            return scan_bus(&program, *clock, *data);
        }
        if !sampled
            && io.len() == 2
            && let [output] = pins("push_pull_output").as_slice()
        {
            return edge_sequence(&program, *clock, *output);
        }
        Ok(unknown("No behavior probe covers this interface"))
    };
    run().unwrap_or_else(|e| unknown(&e.to_string()))
}

pub(crate) fn scan_bus(program: &Program<'_>, clock: u32, data: u32) -> Result<Value> {
    let mut acks = [Vec::new(), Vec::new()];
    for address in 0..128u8 {
        for (rw, hits) in acks.iter_mut().enumerate() {
            let mut bus = Harness::on_pins(program, None, clock, data, false)?;
            if bus.probe_address(address << 1 | rw as u8)? {
                hits.push(address);
            }
        }
    }
    let mut result = unknown("No unique address responded to an isolated write transaction");
    if let [address] = acks[0].as_slice() {
        result = json!({"family":"i2c-target","properties":{"address_7bit":address},
            "scope":"One reset per address and direction, other external pins high. ACK sampled on the ninth SCL high. Register semantics, bus timing and arbitrary transactions unverified."});
    }
    result["method"] = json!("finite IR I2C address scan");
    result["scl_gpio"] = json!(clock);
    result["sda_gpio"] = json!(data);
    result["write_ack"] = json!(acks[0]);
    result["read_ack"] = json!(acks[1]);
    Ok(result)
}

/// Exhaust both input levels from every reachable active state. Reset and
/// startup have separate observations; they need not obey the settled table.
pub(crate) fn unary_table(program: &Program<'_>, pin: u32, out: u32) -> Result<Option<Value>> {
    let reset = Simulator::new(program, None)?;
    let mut pending = vec![reset];
    let mut seen = std::collections::BTreeSet::new();
    let mut table = [None; 2];
    let mut startup = [0; 2];
    while let Some(state) = pending.pop() {
        if !seen.insert((state.regs.clone(), state.sched.clone(), state.active)) {
            continue;
        }
        if seen.len() > EDGE_BUDGET {
            return Ok(None);
        }
        for (level, row) in table.iter_mut().enumerate() {
            let mut next = state.clone();
            next.step((level as u32) << pin, false, false)?;
            if !next.active || next.oe() != 1 << out {
                return Ok(None);
            }
            let value = (next.output() >> out) & 1;
            if state.active {
                if row.is_some_and(|old| old != value) {
                    return Ok(None);
                }
                *row = Some(value);
            } else {
                startup[level] = value;
            }
            pending.push(next);
        }
    }
    if table[0] == table[1] {
        return Ok(None);
    }
    Ok(Some(
        json!({"truth_table":table,"startup_output_by_input":startup,
        "reachable_states":seen.len(),"scope":"Every active event step, both input levels. The initial startup step is recorded separately. Physical polling latency is unknown."}),
    ))
}

pub(crate) fn edge_sequence(program: &Program<'_>, clock: u32, output: u32) -> Result<Value> {
    let mut sim = Simulator::new(program, None)?;
    let input = 1 << clock;
    let out = 1 << output;
    let reset_value = u8::from(sim.output() & out != 0);
    if sim.oe() != out {
        return Ok(unknown("Output is not continuously driven from reset"));
    }
    sim.step(0, false, false)?;
    if !sim.active || sim.oe() != out || u8::from(sim.output() & out != 0) != reset_value {
        return Ok(unknown(
            "Startup with the clock low changes the output or is incomplete",
        ));
    }
    let startup = (sim.regs.clone(), sim.sched.clone());
    let mut varying = BTreeMap::<String, u32>::new();
    sim.step(0, false, false)?;
    if startup != (sim.regs.clone(), sim.sched.clone()) || !sim.active {
        return Ok(unknown(
            "Initial state advances while the clock is held low",
        ));
    }
    let mut previous = reset_value;
    let mut seen = BTreeMap::new();
    let mut bits = Vec::new();
    let mut rise = false;
    let mut fall = false;
    loop {
        let state = (sim.regs.clone(), sim.sched.clone(), sim.active);
        if let Some(start) = seen.get(&state).copied() {
            if rise == fall {
                return Ok(unknown("No unique output-changing edge"));
            }
            let edge = if rise { "rising" } else { "falling" };
            let repeat = &bits[start..];
            let period = (1..=repeat.len())
                .find(|&n| {
                    repeat.len().is_multiple_of(n)
                        && repeat.iter().enumerate().all(|(i, b)| *b == repeat[i % n])
                })
                .unwrap();
            let mut prefix = start;
            while prefix > 0 && bits[prefix - 1] == bits[prefix - 1 + period] {
                prefix -= 1;
            }
            let string = |v: &[u8]| v.iter().map(|b| char::from(b'0' + b)).collect::<String>();
            let cycle = &bits[prefix..prefix + period];
            let mut props = json!({"active_edge":edge,"reset_output":reset_value,"prefix":string(&bits[..prefix]),"cycle":string(cycle)});
            let toggles = (0..period)
                .filter(|&i| cycle[i] != cycle[(i + 1) % period])
                .count();
            if prefix == 0 && toggles == 2 {
                props["divide_by"] = json!(period);
                let high = cycle.iter().filter(|&&v| v == 1).count();
                let mut gcd = period;
                let mut remainder = high;
                while remainder != 0 {
                    (gcd, remainder) = (remainder, gcd % remainder);
                }
                props["high_fraction"] = json!(format!("{}/{}", high / gcd, period / gcd));
            }
            return Ok(
                json!({"family":"edge-sequence","method":"event IR state recurrence",
                "scope":"Reset with clock low. One digital input, one continuously driven output. Full IR state repeats at the same clock phase; holding either input level is a fixed point.",
                "variable_masks":varying,"clock_gpio":clock,"output_gpio":output,"visited_states":seen.len(),"period_edges":period,
                "high_edges_per_period":cycle.iter().filter(|&&v| v == 1).count(), "properties":props}),
            );
        }
        if seen.len() == EDGE_BUDGET {
            return Ok(unknown(
                "Edge observation budget reached before state recurrence",
            ));
        }
        seen.insert(state, bits.len());
        for (level, rising) in [(input, true), (0, false)] {
            sim.step(level, false, false)?;
            for (name, value) in sim.regs.iter().chain(&sim.sched) {
                let initial = startup
                    .0
                    .get(name)
                    .or_else(|| startup.1.get(name))
                    .ok_or("missing initialized register")?;
                *varying.entry(name.clone()).or_default() |= (value ^ initial) as u32;
            }
            let next = u8::from(sim.output() & out != 0);
            if sim.oe() != out {
                return Ok(unknown(
                    "Output enable varies or additional pins are driven",
                ));
            }
            if next != previous {
                if rising { rise = true } else { fall = true }
            }
            previous = next;
            let held = (sim.regs.clone(), sim.sched.clone(), sim.active);
            sim.step(level, false, false)?;
            if held != (sim.regs.clone(), sim.sched.clone(), sim.active) {
                return Ok(unknown("State also advances while the input is held"));
            }
        }
        bits.push(previous);
    }
}
