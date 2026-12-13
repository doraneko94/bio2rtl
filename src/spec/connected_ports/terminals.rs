use super::*;
use crate::spec::discrete_capture::Wires;

type Gate = (Vec<String>, String);

fn gates(
    design: &mut allocation::Design,
    parts: &[Value],
    truth: u64,
    gates: &[Gate],
) -> Option<()> {
    if gates.is_empty() {
        return Some(());
    }
    let part = parts.iter().find(|p| {
        allocation::supply(p)
            && p["logic_sites"]["fixed_truth"] == truth
            && p["logic_sites"]["sites"][0]["inputs"]
                .as_array()
                .is_some_and(|v| v.len() == gates[0].0.len())
    })?;
    let lib = &part["logic_sites"];
    let sites = lib["sites"].as_array()?;
    for group in gates.chunks(sites.len()) {
        let mut w = Wires::from([
            (lib["supply_pins"]["VCC"].as_u64()?, "3V3".into()),
            (lib["supply_pins"]["GND"].as_u64()?, "GND".into()),
        ]);
        for (i, site) in sites.iter().enumerate() {
            for (k, p) in site["inputs"].as_array()?.iter().enumerate() {
                w.insert(
                    p.as_u64()?,
                    group
                        .get(i)
                        .and_then(|v| v.0.get(k))
                        .cloned()
                        .unwrap_or_else(|| "GND".into()),
                );
            }
            w.insert(
                site["output"].as_u64()?,
                group
                    .get(i)
                    .map(|v| v.1.clone())
                    .unwrap_or_else(|| "NC".into()),
            );
        }
        place(design, part, "terminal and control polarity", w);
    }
    Some(())
}

// These candidates promise separately driven control edges and settled
// data. A BIO can alias those functions onto a single sampled bit; that
// assignment cannot satisfy this physical contract.
fn separated(controls: &[usize], data: &[usize], outputs: &[usize]) -> bool {
    let unique =
        |pins: &[usize]| pins.iter().collect::<std::collections::BTreeSet<_>>().len() == pins.len();
    unique(controls)
        && unique(outputs)
        && !controls.iter().any(|v| data.contains(v))
        && !outputs
            .iter()
            .any(|v| controls.contains(v) || data.contains(v))
}

pub(super) fn bind(
    transfer: &Transfer,
    design: &mut allocation::Design,
    parts: &[Value],
) -> Option<()> {
    let part = |model: &str| {
        parts
            .iter()
            .find(|p| allocation::supply(p) && p["resource"]["model"] == model)
    };
    let mut inverted = Vec::new();
    let mut reset_net = |reset: usize, high: bool| {
        if high {
            inverted.push((vec![gpio(reset)], "clear_n".into()));
            "clear_n".into()
        } else {
            gpio(reset)
        }
    };
    match transfer {
        Transfer::Reload {
            preset,
            outputs,
            clk,
            reset,
            active_high,
        } => {
            let p = parts.iter().find(|p| {
                allocation::supply(p)
                    && p["resource"]["model"] == "binary_counter"
                    && p["resource"]["sync_load"] == "active low"
                    && p["resource"]["reset"] == "asynchronous active low"
                    && p["resource"]["edge"] == "rising"
            })?;
            let width = p["resource"]["width"].as_u64()? as usize;
            if !separated(&[*clk, *reset], preset, outputs)
                || width != 4
                || preset.is_empty()
                || outputs.len() != preset.len() + 1
            {
                return None;
            }
            let clear = reset_net(*reset, *active_high);
            let full = gpio(*outputs.last()?);
            inverted.push((vec![full.clone()], "load_n".into()));
            let mut enable = "3V3".to_owned();
            for (i, d) in preset.chunks(width).enumerate() {
                let q: Vec<_> = outputs[i * width..i * width + d.len()]
                    .iter()
                    .copied()
                    .map(gpio)
                    .collect();
                let next = if d.len() != width {
                    let mut factors = q.clone();
                    if i > 0 {
                        factors.push(enable.clone());
                    }
                    let mut v = factors.remove(0);
                    let mut terms = vec![];
                    for (j, bit) in factors.iter().enumerate() {
                        let y = if j + 1 == factors.len() {
                            full.clone()
                        } else {
                            format!("partial_terminal{j}")
                        };
                        terms.push((vec![v, bit.clone()], y.clone()));
                        v = y;
                    }
                    if factors.is_empty() {
                        return None;
                    }
                    gates(design, parts, 8, &terms)?;
                    "NC".into()
                } else if (i + 1) * width == preset.len() {
                    full.clone()
                } else {
                    format!("carry{i}")
                };
                let mut w = pins(
                    p,
                    &[
                        ("CLR_n", &clear),
                        ("CLK", &gpio(*clk)),
                        ("LOAD_n", "load_n"),
                        ("ENP", "3V3"),
                        ("ENT", &enable),
                        ("RCO", &next),
                        ("VCC", "3V3"),
                        ("GND", "GND"),
                    ],
                )?;
                lanes(
                    p,
                    &mut w,
                    "D",
                    &d.iter().copied().map(gpio).collect::<Vec<_>>(),
                    "GND",
                )?;
                lanes(p, &mut w, "Q", &q, "NC")?;
                place(design, p, "synchronous preset counter", w);
                enable = next;
            }
        }
        Transfer::Compare {
            left,
            right,
            clk,
            reset,
            active_high,
            outputs,
        } => {
            let mut controls = vec![*clk, *reset];
            let mut operands = Vec::new();
            for input in [left, right] {
                match input {
                    Operand::Parallel(pins) => operands.extend(pins),
                    Operand::Stored(s) => {
                        controls.extend([s.shift, s.store]);
                        operands.push(s.serial);
                    }
                }
            }
            if !separated(
                &controls,
                &operands,
                &outputs.iter().map(|v| v.1).collect::<Vec<_>>(),
            ) {
                return None;
            }
            let p = part("cascaded_unsigned_compare")?;
            let f = parts.iter().find(|p| {
                allocation::supply(p)
                    && p["resource"]["model"] == "complementary_d_register"
                    && p["resource"]["pins"]["CLK"].is_number()
                    && p["resource"]["edge"] == "rising"
                    && p["resource"]["lanes"]
                        .as_u64()
                        .is_some_and(|n| n >= outputs.len() as u64)
            })?;
            let width = p["resource"]["lanes"].as_u64()? as usize;
            if width != 4
                || f["resource"]["edge"] != "rising"
                || outputs.len() > f["resource"]["lanes"].as_u64()? as usize
            {
                return None;
            }
            let clear = reset_net(*reset, *active_high);
            let mut bus = |op: &Operand| match op {
                Operand::Parallel(v) => Some(v.iter().copied().map(gpio).collect::<Vec<_>>()),
                Operand::Stored(s) => receive(
                    design,
                    part("shift_with_storage")?,
                    s.width,
                    s.serial,
                    s.shift,
                    s.store,
                ),
            };
            let a = bus(left)?;
            let b = bus(right)?;
            if a.len() != b.len() {
                return None;
            }
            let mut cascade = vec!["GND".into(), "3V3".into(), "GND".into()];
            for (i, (a, b)) in a.chunks(width).zip(b.chunks(width)).enumerate() {
                let result: Vec<_> = ["lt", "eq", "gt"]
                    .iter()
                    .map(|k| format!("{k}_{i}"))
                    .collect();
                let mut w = pins(p, &[("VCC", "3V3"), ("GND", "GND")])?;
                for (role, nets) in [
                    ("A", a),
                    ("B", b),
                    ("cascade", &cascade),
                    ("result", &result),
                ] {
                    lanes(p, &mut w, role, nets, "GND")?;
                }
                place(
                    design,
                    p,
                    "unsigned magnitude comparator, lower digit first",
                    w,
                );
                cascade = result;
            }
            let mut d = Vec::new();
            for (kind, pad) in outputs {
                let signal = match kind.as_str() {
                    "lt" => cascade[0].clone(),
                    "eq" => cascade[1].clone(),
                    "gt" => cascade[2].clone(),
                    "le" | "ge" => {
                        let n = format!("compare_{pad}");
                        inverted.push((
                            vec![cascade[if kind == "le" { 2 } else { 0 }].clone()],
                            n.clone(),
                        ));
                        n
                    }
                    _ => return None,
                };
                d.push(signal);
            }
            let mut w = pins(
                f,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("CLK", &gpio(*clk)),
                    ("CLR_n", &clear),
                ],
            )?;
            lanes(f, &mut w, "D", &d, "GND")?;
            lanes(
                f,
                &mut w,
                "Q",
                &outputs.iter().map(|v| gpio(v.1)).collect::<Vec<_>>(),
                "NC",
            )?;
            lanes(f, &mut w, "Q_n", &[], "NC")?;
            place(design, f, "sampled comparison flags", w);
        }
        _ => return None,
    }
    gates(design, parts, 1, &inverted)
}

#[cfg(test)]
mod tests {
    use super::separated;
    #[test]
    fn physical_setup_requires_independent_clocks_and_data() {
        assert!(separated(&[0, 1], &[2, 3, 2], &[4]));
        assert!(!separated(&[0, 0], &[2], &[4]));
        assert!(!separated(&[0, 1], &[1], &[4]));
        assert!(!separated(&[0, 1], &[2], &[2]));
    }
}
