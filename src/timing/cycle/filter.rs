//! Prove the consecutive-sample contract against the complete official pad
//! machine. The checker counts consecutive disagreements with the pending output.
use super::{Pins, Result, machine::Row};
use crate::{
    physical::{Circuit, Port},
    timing::{SampleFilter, gates::Logic},
};
use serde_json::json;
use std::{collections::HashSet, fs, path::Path};

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
struct Monitor {
    high_clock: bool,
    until_sample: usize,
    synchronizer: u8,
    deviation: u8,
    pending: bool,
    pad: u8,
}
impl Monitor {
    fn step(mut self, input: bool, period: usize, threshold: u8) -> Self {
        self.high_clock = !self.high_clock;
        if self.high_clock {
            if self.until_sample == 1 {
                self.until_sample = period;
                self.pad = 2 | u8::from(self.pending);
                let sample = self.synchronizer & 2 != 0;
                if sample == self.pending {
                    self.deviation = 0;
                } else {
                    self.deviation += 1;
                    if self.deviation == threshold {
                        self.pending = sample;
                        self.deviation = 0;
                    }
                }
            } else {
                self.until_sample -= 1;
            }
            self.synchronizer = ((self.synchronizer << 1) | u8::from(input)) & 3;
        }
        self
    }
}

pub(super) fn prove(
    rows: &[Row],
    period: usize,
    quantum_enable: &[u8],
    req: &SampleFilter,
    dir: &Path,
) -> Result<(usize, usize, Vec<usize>)> {
    let deadline = req.first_drive_by_cycles.get() as usize;
    let mut zero = 0;
    if rows[zero].out != 0 {
        return Err("FAIL: drive enabled at start".into());
    }
    let mut seen = HashSet::new();
    let mut startup_boundaries = Vec::new();
    let mut first_drive = None;
    for cycle in 1..=deadline {
        if !seen.insert(zero) {
            break;
        }
        if quantum_enable[zero] == 1 {
            startup_boundaries.push(cycle);
        }
        zero = rows[rows[zero].next[0]].next[0];
        if rows[zero].out != 0 {
            if rows[zero].out == 2 && startup_boundaries.last() == Some(&cycle) {
                first_drive = Some(cycle);
            }
            break;
        }
    }
    let first_drive =
        first_drive.ok_or("FAIL: no initial Low drive on a Quantum boundary within deadline")?;
    let start = Monitor {
        high_clock: false,
        until_sample: first_drive,
        synchronizer: 0,
        deviation: 0,
        pending: false,
        pad: 0,
    };
    let mut todo = vec![(0, start, 0usize, 0usize)];
    let mut visited = HashSet::from([(0, start)]);
    let mut i = 0;
    while i < todo.len() {
        let (reference, monitor, _, _) = todo[i];
        if !monitor.high_clock {
            let tick = if monitor.pad == 0 {
                startup_boundaries
                    .binary_search(&(first_drive - monitor.until_sample + 1))
                    .is_ok()
            } else {
                monitor.until_sample == 1
            };
            if quantum_enable[reference] != u8::from(tick) {
                return Err(
                    "FAIL: input/output snapshot differs from the startup or sampling cadence"
                        .into(),
                );
            }
        }
        for bit in 0..2 {
            let next = rows[reference].next[bit];
            let expected = monitor.step(bit != 0, period, req.consecutive_samples.get());
            if rows[next].out != expected.pad {
                let mut inputs = vec![bit];
                let mut j = i;
                while j != 0 {
                    inputs.push(todo[j].3);
                    j = todo[j].2;
                }
                inputs.reverse();
                let fail = json!({"status":"FAIL","contract":"consecutive_samples","first_drive_cycle":first_drive,
                    "period_cycles":period,"consecutive_samples":req.consecutive_samples,
                    "half_clock":inputs.len(),"expected_pad":expected.pad,"official_pad":rows[next].out,
                    "input_before_each_half_edge":inputs});
                fs::write(
                    dir.join("clocked_reference_failure.json"),
                    serde_json::to_string_pretty(&fail)?,
                )?;
                return Err(format!(
                    "FAIL: sample filter contract at half-clock {}",
                    inputs.len()
                )
                .into());
            }
            if visited.insert((next, expected)) {
                todo.push((next, expected, i, bit));
            }
        }
        i += 1;
    }
    Ok((first_drive, visited.len(), startup_boundaries))
}

fn history(g: &mut Logic, p: &Pins, tick: &str, samples: u8) -> String {
    let clk = &p.clock;
    let mut ones = Vec::new();
    let mut zeros = Vec::new();
    let mut previous = "filter_sync1".to_owned();
    for i in 0..samples {
        let q = format!("filter_s{i}");
        let qb = format!("filter_ns{i}");
        let d = g.mux(tick, &q, &previous);
        g.ff(clk, &d, &q, &qb);
        previous = q.clone();
        ones.push(q);
        zeros.push(qb);
    }
    let all_one = g.all(&ones);
    let all_zero = g.all(&zeros);
    let set = g.gate("AND2_X1", tick, &all_one);
    let clear = g.gate("AND2_X1", tick, &all_zero);
    let keep = g.gate("INV_X1", &clear, "");
    let held = g.gate("AND2_X1", &keep, &p.output);
    g.gate("OR2", &set, &held)
}

fn count(g: &mut Logic, p: &Pins, tick: &str, samples: u8) -> String {
    let limit = samples - 1;
    let width = u8::BITS - limit.leading_zeros();
    let bits: Vec<_> = (0..width).map(|i| format!("filter_count{i}")).collect();
    let inverses: Vec<_> = (0..width).map(|i| format!("filter_ncount{i}")).collect();
    let pattern: Vec<_> = (0..width as usize)
        .map(|i| {
            if limit & (1 << i) != 0 {
                bits[i].clone()
            } else {
                inverses[i].clone()
            }
        })
        .collect();
    let last = g.all(&pattern);
    let diff = g.gate("XOR2", "filter_sync1", "filter_pending");
    let changed = g.gate("AND2_X1", &diff, &last);
    let change = g.gate("AND2_X1", tick, &changed);
    let d = g.mux(&change, "filter_pending", "filter_sync1");
    g.ff(&p.clock, &d, "filter_pending", "filter_npending");
    let more = g.gate("INV_X1", &last, "");
    let advance = g.gate("AND2_X1", &diff, &more);
    for (i, q) in bits.iter().enumerate() {
        let sum = if i == 0 {
            inverses[0].clone()
        } else {
            let carry = g.all(&bits[..i]);
            g.gate("XOR2", q, &carry)
        };
        let increment = g.gate("AND2_X1", &advance, &sum);
        let d = g.mux(tick, q, &increment);
        g.ff(&p.clock, &d, q, &inverses[i]);
    }
    g.mux(tick, &p.output, "filter_pending")
}

pub(super) fn map(
    p: &Pins,
    period: usize,
    first: usize,
    samples: u8,
    library: &serde_json::Value,
) -> Result<(Circuit, serde_json::Value)> {
    let history = circuit(p, period, first, samples, false);
    let cost = super::map::area(&history, library)?;
    let mut info = json!({"selected":"sample_history","sample_history":{"cells":history.cells.len(),"area_um2":cost as f64/100.}});
    if samples > 1 {
        let counted = circuit(p, period, first, samples, true);
        let other = super::map::area(&counted, library)?;
        info["consecutive_count"] =
            json!({"cells":counted.cells.len(),"area_um2":other as f64/100.});
        if (other, counted.cells.len()) < (cost, history.cells.len()) {
            info["selected"] = json!("consecutive_count");
            return Ok((counted, info));
        }
    }
    Ok((history, info))
}
fn circuit(p: &Pins, period: usize, first: usize, samples: u8, counted: bool) -> Circuit {
    let clk = &p.clock;
    let mut g = Logic::new("time_counter");
    let tick = if first <= 2 * period {
        let width = g.phase_counter(clk, period - 1, 0);
        let due = g.eq((first - 1) % period, width);
        if first <= period {
            due
        } else {
            let ready = g.gate("OR2", "filter_armed", &due);
            g.ff(clk, &ready, "filter_armed", "filter_narmed");
            g.gate("AND2_X1", "filter_armed", &due)
        }
    } else {
        let last = first + period - 1;
        let width = g.phase_counter(clk, last, first);
        let start = g.eq(first - 1, width);
        let end = g.eq(last, width);
        g.gate("OR2", &start, &end)
    };
    g.group = "input_synchronizer";
    g.ff(clk, &p.input, "filter_sync0", "filter_nsync0");
    g.ff(clk, "filter_sync0", "filter_sync1", "filter_nsync1");
    g.group = "sample_filter";
    let d = if counted {
        count(&mut g, p, &tick, samples)
    } else {
        history(&mut g, p, &tick, samples)
    };
    g.ff(clk, &d, &p.output, "filter_nout");
    let oe = format!("{}_oe", p.output);
    let enabled = g.gate("OR2", &tick, &oe);
    g.ff(clk, &enabled, &oe, "filter_noe");
    Circuit {
        version: "bio2rtl-physical-dhir-v1".into(),
        module: p.module.clone(),
        timescale: Some("`timescale 1ns/1ps".into()),
        ports: [
            ("reset", "input"),
            (clk, "input"),
            (&p.input, "input"),
            (&p.output, "output"),
            (&oe, "output"),
        ]
        .into_iter()
        .map(|(n, d)| Port {
            name: n.into(),
            direction: d.into(),
        })
        .collect(),
        cells: g.cells,
        assignments: Vec::new(),
    }
}
