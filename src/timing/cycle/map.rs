//! Map the reachable cycle relation to shared Shannon logic and flip-flops.
//! Unreachable binary state encodings are don't-cares.
use super::{Pins, machine::ClockState};
use crate::physical::{Cell, Circuit, Port};
use std::collections::HashMap;

struct Gates {
    cells: Vec<Cell>,
    muxes: HashMap<(String, String, String), String>,
}
impl Gates {
    fn cell(&mut self, kind: &str, pins: &[(&str, &str)], group: &str) {
        self.cells.push(Cell {
            name: format!("g{}", self.cells.len()),
            kind: kind.into(),
            component: Some(group.into()),
            ports: pins
                .iter()
                .map(|&(p, n)| (p.to_owned(), n.to_owned()))
                .collect(),
            extra: Default::default(),
        });
    }
    fn select(&mut self, s: &str, a: String, b: String) -> String {
        if a == b {
            return a;
        }
        let zero = "1'b0";
        let one = "1'b1";
        if a == zero && b == one {
            return s.to_owned();
        }
        let key = (s.to_owned(), a.clone(), b.clone());
        if let Some(n) = self.muxes.get(&key) {
            return n.clone();
        }
        let y = format!("n{}", self.cells.len());
        if a == one && b == zero {
            self.cell("INV_X1", &[("A", s), ("Y", &y)], "transition_logic");
        } else if a == zero {
            self.cell(
                "AND2_X1",
                &[("A", s), ("B", &b), ("Y", &y)],
                "transition_logic",
            );
        } else if b == one {
            self.cell("OR2", &[("A", s), ("B", &a), ("Y", &y)], "transition_logic");
        } else {
            self.cell(
                "MUX2",
                &[("S", s), ("A", &a), ("B", &b), ("Y", &y)],
                "transition_logic",
            );
        }
        self.muxes.insert(key, y.clone());
        y
    }
    fn function(&mut self, vars: &[String], truth: &[u8]) -> Option<String> {
        let (last, tail) = match vars.split_last() {
            Some((v, vs)) => (v, vs),
            None => {
                return match truth[0] {
                    0 => Some("1'b0".into()),
                    1 => Some("1'b1".into()),
                    _ => None,
                };
            }
        };
        let (left, right) = truth.split_at(truth.len() / 2);
        let a = self.function(tail, left);
        let b = self.function(tail, right);
        match (a, b) {
            (Some(a), Some(b)) => Some(self.select(last, a, b)),
            (a, b) => a.or(b),
        }
    }
    fn ff(&mut self, clk: &str, d: &str, q: &str, group: &str) {
        self.cell(
            "DFFR",
            &[
                ("CK", clk),
                ("D", d),
                ("Q", q),
                ("QB", &format!("cycle_n{q}")),
                ("RST", "reset"),
            ],
            group,
        );
    }
}
fn direct(states: &[ClockState], p: &Pins, order: &[usize]) -> Circuit {
    let bits = order.len() - 4;
    let q: Vec<_> = (0..bits).map(|i| format!("cycle_q{i}")).collect();
    let mut vars = vec![
        p.input.clone(),
        "bio_reset".into(),
        "cycle_fall_gpio".into(),
        "cycle_fall_reset".into(),
    ];
    vars.extend(q.clone());
    // Low indices are the innermost Shannon variables. Permute minterms
    // together with their variables; this does not alter state encoding.
    let vars: Vec<_> = order.iter().map(|&i| vars[i].clone()).collect();
    let positions: Vec<_> = (0..states.len() * 16)
        .map(|x| {
            order
                .iter()
                .enumerate()
                .fold(0, |index, (dst, &src)| index | (((x >> src) & 1) << dst))
        })
        .collect();
    let mut g = Gates {
        cells: vec![],
        muxes: HashMap::new(),
    };
    let width = 1usize << (bits + 4);
    let mut results = Vec::new();
    for bit in 0..bits + 2 {
        let mut truth = vec![2; width];
        for (s, row) in states.iter().enumerate() {
            for (x, &to) in row.next.iter().enumerate() {
                truth[positions[16 * s + x]] = if bit < bits {
                    ((to >> bit) & 1) as u8
                } else {
                    (states[to].out >> (bit - bits)) & 1
                };
            }
        }
        results.push(g.function(&vars, &truth).unwrap());
    }
    let sinks = [p.output.clone(), format!("{}_oe", p.output)];
    for (i, (name, d)) in q.iter().chain(&sinks).zip(&results).enumerate() {
        g.ff(
            &p.clock,
            d,
            name,
            if i < bits {
                "cycle_state_and_timing"
            } else {
                "gpio_output"
            },
        );
    }
    let needs = |n: &str| g.cells.iter().any(|c| c.ports.values().any(|p| p == n));
    let fall_gpio = needs("cycle_fall_gpio");
    let fall_reset = needs("cycle_fall_reset");
    if fall_gpio || fall_reset {
        g.cell(
            "INV_X1",
            &[("A", &p.clock), ("Y", "cycle_nclk")],
            "falling_sample",
        );
    }
    if fall_gpio {
        g.ff("cycle_nclk", &p.input, "cycle_fall_gpio", "falling_sample");
    }
    if fall_reset {
        g.ff(
            "cycle_nclk",
            "bio_reset",
            "cycle_fall_reset",
            "falling_sample",
        );
    }
    let ports = [
        ("reset", "input"),
        ("bio_reset", "input"),
        (&p.clock, "input"),
        (&p.input, "input"),
        (&p.output, "output"),
        (&sinks[1], "output"),
    ]
    .into_iter()
    .map(|(n, d)| Port {
        name: n.into(),
        direction: d.into(),
    })
    .collect();
    Circuit {
        module: p.module.clone(),
        version: "bio2rtl-physical-dhir-v1".into(),
        timescale: Some("`timescale 1ns/1ps".into()),
        ports,
        cells: g.cells,
        assignments: vec![],
    }
}

pub(super) fn area(c: &Circuit, library: &serde_json::Value) -> super::Result<u64> {
    c.cells
        .iter()
        .map(|s| {
            library["cell_area_um2"][&s.kind]
                .as_f64()
                .map(|area| (area * 100.).round() as u64)
                .ok_or_else(|| format!("missing area for {}", s.kind).into())
        })
        .sum()
}

/// Choose the input order of the shared decision diagram using the measured
/// area of all output cones together. Move GPIO/reset samples across state
/// bits so input-independent paths can share the same logic.
fn ordered(
    states: &[ClockState],
    p: &Pins,
    library: &serde_json::Value,
) -> super::Result<(Circuit, serde_json::Value)> {
    use std::collections::HashSet;
    let bits = (usize::BITS - (states.len() - 1).leading_zeros()).max(1) as usize;
    let identity: Vec<_> = (0..bits + 4).collect();
    let mut best_order = identity.clone();
    let mut best = direct(states, p, &identity);
    let mut cost = (area(&best, library)?, best.cells.len());
    let original = cost;
    let mut tried = HashSet::from([identity.clone()]);
    let mut consider = |order: Vec<usize>, best_order: &mut Vec<usize>| -> super::Result<()> {
        if tried.insert(order.clone()) {
            let circuit = direct(states, p, &order);
            let candidate = (area(&circuit, library)?, circuit.cells.len());
            if candidate < cost {
                *best_order = order;
                best = circuit;
                cost = candidate;
            }
        }
        Ok(())
    };
    // Compare both significance orders and groupings before the local moves.
    for reverse in [false, true] {
        let mut state = identity[4..].to_vec();
        if reverse {
            state.reverse();
        }
        consider(
            [identity[..4].to_vec(), state.clone()].concat(),
            &mut best_order,
        )?;
        consider([state, identity[..4].to_vec()].concat(), &mut best_order)?;
    }
    for selector in 0..4 {
        let mut rest = best_order.clone();
        rest.retain(|&var| var != selector);
        for place in 0..=rest.len() {
            let mut order = rest.clone();
            order.insert(place, selector);
            consider(order, &mut best_order)?;
        }
    }
    let info = serde_json::json!({"original_cells":original.1,"original_area_um2":original.0 as f64 / 100.,"candidates":tried.len(),"selected_order_inner_to_outer":best_order,"variable_indices":"0 rising GPIO, 1 rising reset, 2 falling GPIO, 3 falling reset, then encoded state bits low to high"});
    Ok((best, info))
}

/// Consecutive quiescent states at power-on can share a single one-shot timer.
/// Retain the full transducer when the body can return to any prefix state.
pub(super) fn map(
    states: &[ClockState],
    p: &Pins,
    library: &serde_json::Value,
) -> super::Result<(Circuit, serde_json::Value)> {
    let (baseline, full_order) = ordered(states, p, library)?;
    let baseline_area = area(&baseline, library)?;
    let mut choices = serde_json::json!({"direct":{"cells":baseline.cells.len(),"area_um2":baseline_area as f64 / 100.},"selected":"direct","full_variable_order":full_order});
    let delay = states
        .windows(2)
        .enumerate()
        .take_while(|(i, pair)| pair[0].out == 0 && pair[1].out == 0 && pair[0].next == [i + 1; 16])
        .count();
    if delay == 0
        || states[delay..]
            .iter()
            .any(|r| r.next.iter().any(|&n| n < delay))
    {
        return Ok((baseline, choices));
    }
    let body: Vec<_> = states[delay..]
        .iter()
        .map(|row| ClockState {
            out: row.out,
            next: row.next.map(|n| n - delay),
        })
        .collect();
    let (mut timed, body_order) = ordered(&body, p, library)?;
    choices["body_variable_order"] = body_order;
    let ready = "cycle_booted";
    let waiting = "cycle_ncycle_booted";
    for cell in timed.cells.iter_mut().filter(|c| c.kind == "DFFR") {
        *cell.ports.get_mut("RST").unwrap() = waiting.into();
    }
    let mut g = Gates {
        cells: timed.cells,
        muxes: HashMap::new(),
    };
    let group = "cold_boot_timer";
    let width = (usize::BITS - (delay - 1).leading_zeros()).max(1);
    let offset = (1usize << width) - delay;
    let mut carry = waiting.to_owned();
    for bit in 0..width {
        let q = format!("cycle_boot_q{bit}");
        let qb = format!("cycle_n{q}");
        let next = format!("n{}", g.cells.len());
        g.cell("XOR2", &[("A", &q), ("B", &carry), ("Y", &next)], group);
        g.ff(&p.clock, &next, &q, group);
        // Complementing selected Qs encodes the constant power-on offset
        // using existing QB pins. The first overflow is exactly delay clocks away.
        let logical_q = if offset & (1 << bit) == 0 { &q } else { &qb };
        let next_carry = format!("n{}", g.cells.len());
        g.cell(
            "AND2_X1",
            &[("A", logical_q), ("B", &carry), ("Y", &next_carry)],
            group,
        );
        carry = next_carry;
    }
    let done = format!("n{}", g.cells.len());
    g.cell("OR2", &[("A", ready), ("B", &carry), ("Y", &done)], group);
    g.ff(&p.clock, &done, ready, group);
    timed.cells = g.cells;
    let timed_area = area(&timed, library)?;
    choices["separate_timer"] = serde_json::json!({"delay_rising_edges":delay,"body_states":body.len(),"cells":timed.cells.len(),"area_um2":timed_area as f64 / 100.});
    if timed_area < baseline_area
        || (timed_area == baseline_area && timed.cells.len() < baseline.cells.len())
    {
        choices["selected"] = "separate_timer".into();
        return Ok((timed, choices));
    }
    Ok((baseline, choices))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_paths_back_into_a_quiet_prefix_keep_the_direct_machine() {
        let p = Pins {
            module: "toggle".into(),
            clock: "clk".into(),
            input: "in_pin".into(),
            output: "out_pin".into(),
        };
        let rows = [
            ClockState {
                out: 0,
                next: [1; 16],
            },
            ClockState {
                out: 0,
                next: [2; 16],
            },
            ClockState {
                out: 3,
                next: [0; 16],
            },
        ];
        let library =
            serde_json::from_str(include_str!("../../../technology/tr1um_cell_area.json")).unwrap();
        let (_, options) = map(&rows, &p, &library).unwrap();
        assert_eq!(options["selected"], "direct");
        assert!(options.get("separate_timer").is_none());
    }
}
