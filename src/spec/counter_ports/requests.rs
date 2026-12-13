//! Convert independent sampled level requests to one settled pulse per sample.
//! An external nonoverlapping strobe is part of the interface, not a free oscillator.
use super::*;

pub(super) fn identify(
    s: &mut Sample,
    word: usize,
    d: &[usize],
    bidirectional: bool,
    controls: &BTreeSet<u8>,
    outputs: &[usize],
) -> Option<Value> {
    let q = s.current[word];
    let width = d.len();
    let inc = binary(&mut s.bdd, "add", q, bits(1), u32::MAX).ok()?;
    let dec = binary(&mut s.bdd, "sub", q, bits(1), u32::MAX).ok()?;
    let nonzero = q[..width].iter().fold(0, |acc, &b| s.bdd.or(acc, b));
    for &up in controls {
        for &down in controls.iter().filter(|&&p| p != up) {
            let u = s.input[usize::from(up)];
            if !bidirectional && controls.len() != 2 {
                continue;
            }
            let v = s.input[usize::from(down)];
            let load = if bidirectional {
                controls.iter().copied().find(|&p| p != up && p != down)
            } else {
                Some(down)
            };
            let consume = s.bdd.and(u, nonzero);
            let l = load.map_or(0, |p| s.input[usize::from(p)]);
            let mut preset = 0u32;
            if (0..width).all(|bit| {
                let on_load = s.bdd.and(l, d[bit]);
                if on_load != 0 && on_load != l {
                    return false;
                }
                let one = usize::from(on_load != 0);
                preset |= (one as u32) << bit;
                let rising = s.bdd.mux(v, q[bit], inc[bit]);
                let falling = s.bdd.mux(v, dec[bit], q[bit]);
                let count = if bidirectional {
                    s.bdd.mux(u, rising, falling)
                } else {
                    s.bdd.mux(consume, dec[bit], q[bit])
                };
                s.bdd.mux(l, one, count) == d[bit]
            }) {
                return Some(
                    json!({"mode":"sampled_requests","state_word":word,"up_gpio":bidirectional.then_some(up),"down_gpio":if bidirectional {down} else {up},
                    "stop_at_zero":!bidirectional,
                    "load_high_gpio":load,"parallel_load_value":preset,"output_gpios_lsb_first":outputs,
                    "simultaneous":if bidirectional {"hold unless load"}else{"load takes priority over decrement"},"proof":"All count bits, constant load, GPIO data and enables compared by ROBDD."}),
                );
            }
        }
    }
    None
}

pub(super) fn bind(i: &Value, parts: &[Value], clock: &Value) -> Option<Value> {
    let model = |kind: &str| {
        parts
            .iter()
            .find(|p| allocation::supply(p) && p["resource"]["model"] == kind)
    };
    let counter = model("dual_clock_up_down_counter")?;
    let decoder = model("active_low_decoder")?;
    let register = model("positive_d_register")?;
    let width = counter["resource"]["width"].as_u64()? as usize;
    let bank = register["resource"]["lanes"].as_u64()? as usize;
    let gpio = |n: &Value| Some(format!("GPIO{}", n.as_u64()?));
    let outputs = i["output_gpios_lsb_first"]
        .as_array()?
        .iter()
        .map(gpio)
        .collect::<Option<Vec<_>>>()?;
    let stop_at_zero = i["stop_at_zero"] == true;
    let mut inputs = if stop_at_zero {
        vec![gpio(&i["down_gpio"])?, "nonzero".into()]
    } else {
        vec![gpio(&i["up_gpio"])?, gpio(&i["down_gpio"])?]
    };
    let mut latched = vec!["request_a".into(), "request_b".into()];
    let has_load = i["load_high_gpio"].is_number();
    if has_load {
        inputs.push(gpio(&i["load_high_gpio"])?);
        latched.push("load_sample".into());
    }
    let count = outputs.len();
    let n = count.div_ceil(width);
    if n + (inputs.len() + count).div_ceil(bank) + 1 + usize::from(stop_at_zero)
        > allocation::MAX_DISCRETE_PACKAGES as usize
    {
        return None;
    }
    let qs = (0..count).map(|b| format!("count_{b}")).collect::<Vec<_>>();
    let mut design = allocation::Design::default();
    if stop_at_zero {
        let cmp = model("active_low_equality_comparator")?;
        if count > cmp["resource"]["width"].as_u64()? as usize {
            return None;
        }
        let mut w = pins(
            cmp,
            &[
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("E_n", "GND"),
                ("Y_n", "nonzero"),
            ],
        )?;
        lanes(cmp, &mut w, "A", &qs, "GND")?;
        lanes(cmp, &mut w, "B", &[], "GND")?;
        place(
            &mut design,
            cmp,
            "sample nonzero count before the next decrement",
            w,
        );
    }
    inputs.extend(qs.iter().cloned());
    latched.extend(outputs);
    discrete_capture::sample_registers(&mut design, register, &inputs, &latched)?;
    let mut w = pins(decoder, &[("VCC", "3V3"), ("GND", "GND")])?;
    // The second half of the decoder partitions the strobe between load and count.
    for (role, signals) in [
        (
            "enable_n",
            vec![
                if has_load {
                    "count_phase_n"
                } else {
                    "STROBE_n"
                },
                if has_load { "STROBE_n" } else { "3V3" },
            ],
        ),
        (
            "A",
            vec!["request_a", if has_load { "load_sample" } else { "GND" }],
        ),
        ("B", vec!["request_b", "GND"]),
        (
            "Y",
            vec![
                "NC",
                if stop_at_zero { "NC" } else { "up_pulse" },
                if stop_at_zero { "NC" } else { "down_pulse" },
                if stop_at_zero { "down_pulse" } else { "NC" },
                if has_load { "count_phase_n" } else { "NC" },
                if has_load { "load_n" } else { "NC" },
            ],
        ),
    ] {
        lanes(
            decoder,
            &mut w,
            role,
            &signals.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            "NC",
        )?;
    }
    place(
        &mut design,
        decoder,
        "exclusive count or parallel-load pulse on the settled request",
        w,
    );
    let preset = i["parallel_load_value"].as_u64()?;
    let mut up = if stop_at_zero { "3V3" } else { "up_pulse" }.to_owned();
    let mut down = "down_pulse".to_owned();
    for (k, group) in qs.chunks(width).enumerate() {
        let next = |net: &str| {
            if k + 1 == n {
                "NC".to_owned()
            } else {
                format!("{net}{k}")
            }
        };
        let (co, bo) = (next("carry"), next("borrow"));
        let mut wire = pins(
            counter,
            &[
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("CLR", "INIT_CLEAR"),
                ("LOAD_n", if has_load { "load_n" } else { "3V3" }),
                ("UP", &up),
                ("DOWN", &down),
                ("CO_n", &co),
                ("BO_n", &bo),
            ],
        )?;
        let data = (0..width)
            .map(|b| {
                if (preset >> (k * width + b)) & 1 == 0 {
                    "GND".into()
                } else {
                    "3V3".into()
                }
            })
            .collect::<Vec<String>>();
        lanes(counter, &mut wire, "D", &data, "GND")?;
        lanes(counter, &mut wire, "Q", group, "NC")?;
        place(
            &mut design,
            counter,
            "count on selected rising pulse, cascade terminal signals",
            wire,
        );
        (up, down) = (co, bo);
    }
    let mut result = settled(
        design,
        clock,
        "Latched requests with nonoverlapping count strobe",
        "Initialized publication at each sample under externally supplied nonoverlapping phases",
        json!([
            "Supply coherent external SAMPLE and STROBE_n. No onboard timebase is included. Exactly one low strobe entirely between successive rising samples. A self-timed board needs a separately budgeted phase source.",
            "At startup hold INIT_CLEAR high and STROBE_n high; clock zero count into publication registers. Release clear outside count/load recovery windows.",
            "Keep STROBE_n disabled throughout sample and request settling. Both external levels must match the BIO synchronized acquisition and meet register setup/hold.",
            "Strobe width must cover decoder propagation and counter minimum low or load pulse time. Close strobe and allow decoder, carry/borrow and counter Q (including any nonzero comparison) to settle before the next publication setup window. Check high time, skew and hold at the actual 3.3 V load.",
            "Each selected clock returns high once with the opposite clock high. Equal up/down requests cancel in bidirectional mode. A zero-inhibited decrement samples the previous count. Parallel load has priority. Observe constant OE and registered DATA after sample clock-to-Q."
        ]),
    );
    result["counter_ports"] = i.clone();
    result["required_external_clock_signals"] = json!(["SAMPLE", "STROBE_n"]);
    Some(result)
}
