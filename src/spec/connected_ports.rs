//! Numbered package pins for connected, BDD-certified transfer functions.
use super::connected::Transfer;
use super::discrete_capture::{lanes, pins, place, settled};
use super::*;
fn gpio(n: usize) -> String {
    format!("GPIO{n}")
}
fn nets(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{i}")).collect()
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
            if [rx, tx].iter().any(|p| {
                p["resource"]["width"].as_u64() != Some(*width as u64)
                    || p["resource"]["edge"] != "rising"
            }) || tx["resource"]["load"] != "low"
            {
                return None;
            }
            let bus = nets("stored", *width);
            let mut w = pins(
                rx,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("SER", &gpio(*serial)),
                    ("RCLK", &gpio(*store)),
                    ("SRCLK", &gpio(*shift)),
                    ("OE_n", "GND"),
                    ("SRCLR_n", "3V3"),
                    ("SER_OUT", "NC"),
                ],
            )?;
            lanes(rx, &mut w, "Q", &bus, "NC")?;
            place(
                &mut design,
                rx,
                "receive shift and independent parallel storage",
                w,
            );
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
            lanes(tx, &mut w, "D", &bus, "GND")?;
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
            let inputs: Vec<_> = operand.iter().copied().map(gpio).collect();
            let adder = part("binary_full_adder")?;
            let digit = adder["resource"]["lanes"].as_u64()? as usize;
            let bank = part("positive_d_register")?;
            let bank_width = bank["resource"]["lanes"].as_u64()? as usize;
            if digit == 0 || bank_width == 0 || !width.is_multiple_of(digit) {
                return None;
            }
            let chunks = width / digit;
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
                let range = k * digit..(k + 1) * digit;
                for (role, bus) in [("A", &feedback), ("B", &inputs), ("sum", &sum)] {
                    lanes(adder, &mut w, role, &bus[range.clone()], "NC")?;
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
    let mut cfg = settled(
        design,
        clock,
        method,
        "All enabled GPIO data and OE at settled event observations",
        json!([conditions]),
    );
    cfg["transfer"] = json!(transfer);
    Some(cfg)
}
