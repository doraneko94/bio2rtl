//! Binary phase counter plus registered pad transitions. Storage is determined by
//! the output orbit, with no run-time instruction dispatch or instruction memory.
use super::orbit::Orbit;
use crate::timing::gates::Logic;
use crate::{
    physical::{Circuit, Port},
    project::Project,
};

pub(super) fn map(w: &Orbit, cfg: &Project) -> Circuit {
    let mut g = Logic::new("time_counter");
    // When both startup events occur in the first period, output enable
    // itself remembers initialization. A separate counter prefix is redundant.
    let period = w.values.len() - w.repeat;
    let oe_start = w.values.iter().position(|&v| v == 2).unwrap();
    let first_high = w.values.iter().position(|&v| v == 3).unwrap();
    let one_period = first_high <= period;
    let (last, restart) = if one_period {
        (period - 1, 0)
    } else {
        (w.values.len() - 1, w.repeat)
    };
    let clk = &cfg.clock_source;
    let width = g.phase_counter(clk, last, restart);
    g.group = "gpio_output";
    let out = &cfg.io[0].name;
    let oe = format!("{out}_oe");
    for (bit, name) in [(0, out.as_str()), (1, oe.as_str())] {
        let mut set = Vec::new();
        let mut clear = Vec::new();
        if one_period {
            if bit == 1 {
                set.push(g.eq(oe_start - 1, width));
            } else {
                let high = (0..period)
                    .take_while(|&i| w.at(first_high + i) == 3)
                    .count();
                set.push(g.eq(first_high - 1, width));
                clear.push(g.eq((first_high - 1 + high) % period, width));
            }
        } else {
            for (i, &old) in w.values.iter().enumerate() {
                let new = w.at(i + 1);
                if (old ^ new) & (1 << bit) != 0 {
                    let cond = g.eq(i, width);
                    if new & (1 << bit) != 0 {
                        set.push(cond)
                    } else {
                        clear.push(cond)
                    }
                }
            }
        }
        let hold = if clear.is_empty() {
            name.to_owned()
        } else {
            let reset = g.reduce("OR2", clear);
            let allow = g.gate("INV_X1", &reset, "");
            g.gate("AND2_X1", name, &allow)
        };
        let d = if set.is_empty() {
            hold
        } else {
            let s = g.reduce("OR2", set);
            g.gate("OR2", &hold, &s)
        };
        g.ff(clk, &d, name, &format!("{name}_n"));
    }
    Circuit {
        version: "bio2rtl-physical-dhir-v1".into(),
        module: cfg.name.clone(),
        timescale: Some("`timescale 1ns/1ps".into()),
        ports: [
            ("reset", "input"),
            (clk, "input"),
            (out, "output"),
            (&oe, "output"),
        ]
        .into_iter()
        .map(|(name, direction)| Port {
            name: name.into(),
            direction: direction.into(),
        })
        .collect(),
        cells: g.cells,
        assignments: Vec::new(),
    }
}
