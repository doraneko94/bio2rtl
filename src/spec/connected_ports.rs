//! Numbered package pins for connected, BDD-certified transfer functions.
mod terminals;
use super::connected::{Operand, Transfer};
use super::discrete_capture::{lanes, pins, place, settled};
use super::*;
fn gpio(n: usize) -> String {
    format!("GPIO{n}")
}
fn nets(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{i}")).collect()
}
fn receive(
    design: &mut allocation::Design,
    rx: &Value,
    width: usize,
    serial: usize,
    shift: usize,
    store: usize,
) -> Option<Vec<String>> {
    let capacity = rx["resource"]["pins"]["Q"].as_array()?.len();
    if width == 0
        || width > capacity
        || rx["resource"]["width"].as_u64() != Some(capacity as u64)
        || rx["resource"]["edge"] != "rising"
    {
        return None;
    }
    let prior = design
        .devices
        .get(rx["part"].as_str()?)
        .copied()
        .unwrap_or(0);
    let bus = if prior == 0 {
        nets("stored", width)
    } else {
        nets(&format!("stored{prior}_"), width)
    };
    let mut w = pins(
        rx,
        &[
            ("VCC", "3V3"),
            ("GND", "GND"),
            ("SER", &gpio(serial)),
            ("RCLK", &gpio(store)),
            ("SRCLK", &gpio(shift)),
            ("OE_n", "GND"),
            ("SRCLR_n", "3V3"),
            ("SER_OUT", "NC"),
        ],
    )?;
    lanes(rx, &mut w, "Q", &bus, "NC")?;
    place(
        design,
        rx,
        "receive shift and independent parallel storage",
        w,
    );
    Some(bus)
}
pub(super) fn configuration(
    graph: &FunctionGraph,
    parts: &[Value],
    clock: &Value,
) -> Option<Value> {
    let transfer: Transfer =
        serde_json::from_value(graph.evidence.get("connected_word_transfer")?.clone()).ok()?;
    let part = |model: &str| {
        parts.iter().find(|p| {
            allocation::supply(p)
                && p["resource"]["model"] == model
                && p["resource"]["pins"].is_object()
        })
    };
    let mut design = allocation::Design::default();
    let (method, conditions) = match &transfer {
        Transfer::Reload { .. } | Transfer::Compare { .. } => {
            terminals::bind(&transfer, &mut design, parts)?;
            (
                if matches!(transfer, Transfer::Reload { .. }) {
                    "Synchronous preset from terminal count"
                } else {
                    "Registered magnitude comparison"
                },
                "Assert reset across a BIO sample before use; release away from the active clock. Train serial inputs with a full shifted and latched word before measuring. Separate external edges across BIO samples. Observe after counter ripple carry, load feedback, cascaded comparison, and publication settle. Respect setup, hold and reset recovery. Maximum board frequency at 3.3 V is unknown.",
            )
        }
        Transfer::Serial {
            width,
            serial,
            shift,
            store,
            load_n,
            read,
            output,
        } => {
            let rx = part("shift_with_storage")?;
            let tx = part("parallel_load_serial_out")?;
            let capacity = tx["resource"]["pins"]["D"].as_array()?.len();
            if *width > capacity
                || tx["resource"]["width"].as_u64() != Some(capacity as u64)
                || tx["resource"]["edge"] != "rising"
                || tx["resource"]["load"] != "low"
            {
                return None;
            }
            let bus = receive(&mut design, rx, *width, *serial, *shift, *store)?;
            let mut w = pins(
                tx,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("LOAD_n", &gpio(*load_n)),
                    ("CLK", &gpio(*read)),
                    ("INHIBIT", "GND"),
                    ("SER", "GND"),
                    ("Q", &gpio(*output)),
                    ("Q_n", "NC"),
                ],
            )?;
            // Q exposes the highest physical stage. Align the logical MSB there.
            let mut parallel = vec!["GND".to_owned(); capacity - width];
            parallel.extend(bus);
            lanes(tx, &mut w, "D", &parallel, "GND")?;
            place(
                &mut design,
                tx,
                "parallel snapshot and zero-filled serial readout",
                w,
            );
            (
                "Buffered shift with independent serial readout",
                "Train with one full word of serial zeros, then store and load. Present stable serial data before receive. Separate store from receive and the parallel-load window. Release load with read clock low. Observe the high stage before each rising read clock. Receive and read may shift together. Hold each input level across a BIO sample and observe after publication.",
            )
        }
        Transfer::Carry {
            operand,
            tick,
            clear_n,
            ..
        }
        | Transfer::Clamp {
            operand,
            tick,
            clear_n,
            ..
        } => {
            let width = operand.len();
            let sum = nets("sum", width);
            let select = matches!(transfer, Transfer::Clamp { .. });
            let feedback = if let Transfer::Clamp { outputs, .. } = &transfer {
                outputs.iter().copied().map(gpio).collect()
            } else {
                nets("residue", width)
            };
            let inputs = match operand {
                Operand::Parallel(pins) => pins.iter().copied().map(gpio).collect(),
                Operand::Stored(s) => receive(
                    &mut design,
                    part("shift_with_storage")?,
                    width,
                    s.serial,
                    s.shift,
                    s.store,
                )?,
            };
            let adder = part("binary_full_adder")?;
            let digit = adder["resource"]["lanes"].as_u64()? as usize;
            let bank = part("positive_d_register")?;
            let bank_width = bank["resource"]["lanes"].as_u64()? as usize;
            if bank["resource"]["edge"] != "rising"
                || digit == 0
                || bank_width == 0
                || width == 0
                || ["A", "B", "sum"].iter().any(|role| {
                    adder["resource"]["pins"][role].as_array().map(Vec::len) != Some(digit)
                })
            {
                return None;
            }
            let chunks = width.div_ceil(digit);
            if chunks + width.div_ceil(bank_width) + if select { chunks } else { 1 } > 9 {
                return None;
            }
            let carry = |k| {
                if k == 0 {
                    "GND".into()
                } else {
                    format!("carry{k}")
                }
            };
            for k in 0..chunks {
                let mut w = pins(
                    adder,
                    &[
                        ("VCC", "3V3"),
                        ("GND", "GND"),
                        ("carry_in", &carry(k)),
                        ("carry_out", &carry(k + 1)),
                    ],
                )?;
                let range = k * digit..width.min((k + 1) * digit);
                // In unused high lanes 1 + 0 + C propagates the last logical carry.
                for (role, bus, unused) in [
                    ("A", &feedback, "3V3"),
                    ("B", &inputs, "GND"),
                    ("sum", &sum, "NC"),
                ] {
                    lanes(adder, &mut w, role, &bus[range.clone()], unused)?;
                }
                place(&mut design, adder, "unsigned sum with carry", w);
            }
            let d = if select {
                let mux = part("common_select_mux")?;
                let count = mux["resource"]["lanes"].as_u64()? as usize;
                if count == 0 || chunks + width.div_ceil(bank_width) + width.div_ceil(count) > 9 {
                    return None;
                }
                let d = nets("limited", width);
                for (a, y) in sum.chunks(count).zip(d.chunks(count)) {
                    let mut w = pins(
                        mux,
                        &[
                            ("VCC", "3V3"),
                            ("GND", "GND"),
                            ("select", &carry(chunks)),
                            ("enable_n", "GND"),
                        ],
                    )?;
                    lanes(mux, &mut w, "A", a, "GND")?;
                    lanes(mux, &mut w, "B", &[], "3V3")?;
                    lanes(mux, &mut w, "Y", y, "NC")?;
                    place(&mut design, mux, "select unsigned sum or all ones", w);
                }
                d
            } else {
                sum
            };
            let controls = [
                ("CLK", gpio(*tick)),
                ("CLR_n", gpio(*clear_n)),
                ("VCC", "3V3".into()),
                ("GND", "GND".into()),
            ];
            let controls = controls.each_ref().map(|(n, v)| (*n, v.as_str()));
            for (d, q) in d.chunks(bank_width).zip(feedback.chunks(bank_width)) {
                let mut w = pins(bank, &controls)?;
                lanes(bank, &mut w, "D", d, "GND")?;
                lanes(bank, &mut w, "Q", q, "NC")?;
                place(&mut design, bank, "feedback state register", w);
            }
            if let Transfer::Carry { output, .. } = transfer {
                let flag = parts.iter().find(|p| {
                    allocation::supply(p)
                        && p["resource"]["model"] == "complementary_d_register"
                        && p["resource"]["pins"]["CLK"].is_number()
                        && p["resource"]["pins"]["CLR_n"].is_number()
                })?;
                if flag["resource"]["edge"] != "rising" {
                    return None;
                }
                let mut w = pins(flag, &controls)?;
                lanes(flag, &mut w, "D", &[carry(chunks)], "GND")?;
                lanes(flag, &mut w, "Q", &[gpio(output)], "NC")?;
                lanes(flag, &mut w, "Q_n", &[], "NC")?;
                place(&mut design, flag, "registered carry output", w);
            }
            (
                if select {
                    "Saturating feedback adder"
                } else {
                    "Feedback adder with registered carry"
                },
                "Assert active-low clear with tick low and hold across a sample. Release clear away from tick. Keep the parallel operand stable across the physical edge and BIO acquisition. Allow clock-to-Q, all carry stages, selection and register setup before the next tick. Meet hold and clear recovery; observe after BIO publication.",
            )
        }
    };
    if design.assignments.len() > 9 {
        return None;
    }
    let mut conditions = vec![conditions];
    if matches!(
        &transfer,
        Transfer::Carry {
            operand: Operand::Stored(_),
            ..
        } | Transfer::Clamp {
            operand: Operand::Stored(_),
            ..
        }
    ) {
        conditions.push("Initialize by shifting a full word MSB first, then latch before ticking. Hold serial data stable and separate shift, latch and tick edges across distinct BIO samples. Clear resets arithmetic storage only. Hold the committed operand through adder settling and tick setup/hold.");
    }
    let mut cfg = settled(
        design,
        clock,
        method,
        "All enabled GPIO data and OE at settled event observations",
        json!(conditions),
    );
    cfg["transfer"] = json!(transfer);
    Some(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_ports_require_matching_clock_width_and_carry_chain() {
        let mut g = FunctionGraph::new("test");
        g.evidence = json!({"connected_word_transfer":{"Carry":{"operand":{"width":8,"serial":2,"shift":7,"store":1},"tick":3,"clear_n":5,"output":17}}});
        let all: Vec<Value> =
            serde_json::from_str(include_str!("../../technology/deployment/devices.json")).unwrap();
        let devices: Vec<_> = all
            .into_iter()
            .filter(|d| {
                ["SN74HC595N", "CD74HC283E", "SN74HC273N", "SN74HC175N"]
                    .contains(&d["part"].as_str().unwrap_or(""))
            })
            .collect();
        let design = configuration(&g, &devices, &Value::Null).unwrap();
        let stages = design["assignments"].as_array().unwrap();
        assert_eq!(stages.len(), 5);
        let adders: Vec<_> = stages
            .iter()
            .filter(|a| a["device"] == "CD74HC283E")
            .collect();
        assert_eq!(adders.len(), 2);
        assert_eq!(adders[0]["pins"]["7"], "GND");
        assert_eq!(adders[0]["pins"]["9"], adders[1]["pins"]["7"]);
        assert_eq!(stages[0]["pins"]["12"], "GPIO1");
        assert_eq!(stages[4]["pins"]["4"], adders[1]["pins"]["9"]);
        for (product, key, value) in [
            ("SN74HC595N", "width", json!(4)),
            ("SN74HC595N", "edge", json!("falling")),
            ("SN74HC273N", "edge", json!("falling")),
            ("SN74HC175N", "edge", json!("falling")),
        ] {
            let mut parts = devices.clone();
            parts.iter_mut().find(|p| p["part"] == product).unwrap()["resource"][key] = value;
            assert!(configuration(&g, &parts, &Value::Null).is_none());
        }
    }
}
