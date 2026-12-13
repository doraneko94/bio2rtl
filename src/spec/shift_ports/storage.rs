//! Connect two independently enabled words when storage captures the pre-shift value.
use super::*;

pub(super) fn identify(s: &mut Sample, g: &Value, holds: &[u64]) -> Option<Value> {
    let p = &g["parameters"];
    let r = p["state_word"].as_u64()? as usize;
    let w = g["width_bits"].as_u64()? as usize;
    let serial = p["serial_gpio"].as_u64()? as usize;
    let right = match p["direction"].as_str()? {
        "right" => true,
        "left" => false,
        _ => return None,
    };
    if !(2..=32).contains(&w)
        || s.initial[r] != 0
        || s.initial_oe.count_ones() != w as u32
        || s.initial_data & s.initial_oe != 0
    {
        return None;
    }
    let q = s.current[r];
    let shift_in = s.input[serial];
    let index = if right { 0 } else { w - 1 };
    for shift in capture::input_support(s, s.next[r][index]) {
        let enable = s.input[shift as usize];
        if !(0..32).all(|bit| {
            if bit >= w {
                return s.next[r][bit] == 0 && q[bit] == 0;
            }
            let into = if right {
                bit.checked_add(1).filter(|v| *v < w)
            } else {
                bit.checked_sub(1)
            };
            s.bdd.mux(enable, into.map_or(shift_in, |b| q[b]), q[bit]) == s.next[r][bit]
        }) {
            continue;
        }
        for &h in holds {
            let h = h as usize;
            if h == r || s.initial[h] != 0 {
                continue;
            }
            for capture in capture::input_support(s, s.next[h][0]) {
                let save = s.input[capture as usize];
                if !(0..32).all(|b| s.bdd.mux(save, q[b], s.current[h][b]) == s.next[h][b]) {
                    continue;
                }
                let mut outputs = vec![None; w];
                for pin in 0..32 {
                    let oe = (s.initial_oe >> pin & 1) as usize;
                    if s.oe[pin] != oe {
                        return None;
                    }
                    if oe == 1 {
                        let bit = s.next[h][..w]
                            .iter()
                            .position(|&v| v > 1 && v == s.data[pin])?;
                        if outputs[bit].replace(pin).is_some() {
                            return None;
                        }
                    }
                }
                return Some(
                    json!({"mode":"sampled_shift_and_store","shift_word":r,"capture_word":h,
                    "shift_gpio":shift,"capture_gpio":capture,"serial_gpio":serial,"direction":p["direction"],
                    "output_gpios_lsb_first":outputs.into_iter().collect::<Option<Vec<_>>>()?,
                    "proof":"Complete shift D and independent capture D from pre-shift Q, driven data and all OE bits checked by ROBDD."}),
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
    let shift = model("shift_with_storage")?;
    let decoder = model("active_low_decoder")?;
    let bank = model("positive_d_register")?;
    let gpio = |n: &Value| Some(format!("GPIO{}", n.as_u64()?));
    let outputs = i["output_gpios_lsb_first"]
        .as_array()?
        .iter()
        .map(gpio)
        .collect::<Option<Vec<_>>>()?;
    let w = outputs.len();
    if w > shift["resource"]["width"].as_u64()? as usize
        || 2 + (3 + w).div_ceil(bank["resource"]["lanes"].as_u64()? as usize)
            > allocation::MAX_DISCRETE_PACKAGES as usize
    {
        return None;
    }
    let mut d = allocation::Design::default();
    let mut inputs = [
        gpio(&i["shift_gpio"])?,
        gpio(&i["capture_gpio"])?,
        gpio(&i["serial_gpio"])?,
    ]
    .to_vec();
    let mut assigned = ["shift_req", "capture_req", "serial_data"]
        .map(str::to_owned)
        .to_vec();
    let mut stored = (0..w).map(|b| format!("saved_{b}")).collect::<Vec<_>>();
    inputs.extend(stored.iter().cloned());
    assigned.extend(outputs);
    discrete_capture::sample_registers(&mut d, bank, &inputs, &assigned)?;
    let mut gates = pins(decoder, &[("VCC", "3V3"), ("GND", "GND")])?;
    for (role, signals) in [
        ("enable_n", vec!["SAVE_n", "SHIFT_n"]),
        ("A", vec!["capture_req", "shift_req"]),
        ("B", vec!["GND", "GND"]),
        (
            "Y",
            vec!["NC", "save_clock", "NC", "NC", "NC", "shift_clock"],
        ),
    ] {
        lanes(
            decoder,
            &mut gates,
            role,
            &signals.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            "NC",
        )?;
    }
    place(
        &mut d,
        decoder,
        "one qualified rising edge at the end of each separate pulse",
        gates,
    );
    let mut wire = pins(
        shift,
        &[
            ("VCC", "3V3"),
            ("GND", "GND"),
            ("SER", "serial_data"),
            ("RCLK", "save_clock"),
            ("SRCLK", "shift_clock"),
            ("SRCLR_n", "INIT_CLEAR_n"),
            ("OE_n", "GND"),
            ("SER_OUT", "NC"),
        ],
    )?;
    if i["direction"] == "right" {
        stored.reverse()
    }
    lanes(shift, &mut wire, "Q", &stored, "NC")?;
    place(
        &mut d,
        shift,
        "capture old shift contents then shift the sampled serial bit",
        wire,
    );
    let mut result = settled(
        d,
        clock,
        "Sampled serial shift with independent pre-shift capture",
        "Initialized published data and OE under three external nonoverlapping phases",
        json!([
            "Supply coherent external SAMPLE, SAVE_n and SHIFT_n. Acquire requests, serial data and publish the old storage register at SAMPLE. With requests settled pulse SAVE_n once, then SHIFT_n once. Both strobes remain inactive across the following sample.",
            "Clear the shift bank, latch a capture request with shifting disabled, pulse SAVE_n to store zero, then clock zero into publication before observation. Release SRCLR_n outside the shift clock recovery interval.",
            "Match BIO acquisition levels at every sampling aperture. Separate capture and shift edges by the required storage hold/clock skew margin and meet worst-case decoder, register, pulse width and setup limits at 3.3 V. No local phase source is included."
        ]),
    );
    result["shift_ports"] = i.clone();
    result["required_external_clock_signals"] = json!(["SAMPLE", "SAVE_n", "SHIFT_n"]);
    Some(result)
}
