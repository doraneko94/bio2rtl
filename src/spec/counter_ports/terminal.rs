//! A single terminal predicate both inhibits a synchronous counter and drives publication.
use super::*;

pub(super) fn identify(s: &mut Sample, word: usize, ceiling: &Value) -> Option<Value> {
    let limit = u32::try_from(ceiling.as_u64()?).ok()?;
    if !(1..=255).contains(&limit)
        || s.initial[word] != 0
        || s.initial_oe.count_ones() != 1
        || s.initial_data & s.initial_oe != 0
        || s.oe != bits(s.initial_oe)
    {
        return None;
    }
    let q = s.current[word];
    let above = binary(&mut s.bdd, "ltu", bits(limit), q, 1).ok()?[0];
    let legal = s.bdd.not(above);
    let terminal = binary(&mut s.bdd, "eq", q, bits(limit), 1).ok()?[0];
    let increment = binary(&mut s.bdd, "add", q, bits(1), u32::MAX).ok()?;
    let d = s.next[word];
    let next_terminal = binary(&mut s.bdd, "eq", d, bits(limit), 1).ok()?[0];
    let pad = s.initial_oe.trailing_zeros() as usize;
    let diff = s.bdd.xor(s.data[pad], next_terminal);
    if s.bdd.and(diff, legal) != 0 {
        return None;
    }
    for pin in capture::input_support(s, d[0]) {
        let run = s.bdd.not(s.input[pin as usize]);
        if (0..32).all(|b| {
            let step = s.bdd.mux(terminal, q[b], increment[b]);
            let expected = s.bdd.and(run, step);
            let diff = s.bdd.xor(d[b], expected);
            s.bdd.and(legal, diff) == 0
        }) {
            return Some(
                json!({"mode":"sampled_terminal","state_word":word,"terminal":limit,"restart_gpio":pin,"terminal_gpio":pad,
              "proof":"Zero seed; on 0..terminal, complete D equals restart ? 0 : terminal ? Q : Q+1. The interval closes; driven DATA equals next terminal predicate, OE constant."}),
            );
        }
    }
    None
}

pub(super) fn bind(i: &Value, parts: &[Value], clock: &Value) -> Option<Value> {
    let model = |m: &str| {
        parts
            .iter()
            .find(|p| allocation::supply(p) && p["resource"]["model"] == m)
    };
    let ctr = parts.iter().find(|p| {
        allocation::supply(p)
            && p["resource"]["model"] == "binary_counter"
            && p["resource"]["edge"] == "rising"
            && p["resource"]["reset"] == "asynchronous active low"
            && p["resource"]["pins"]["RCO"].is_number()
            && p["resource"]["pins"]["LOAD_n"].is_number()
    })?;
    let bank = model("positive_d_register")?;
    let decoder = model("active_low_decoder")?;
    let cmp = model("active_low_equality_comparator")?;
    let limit = i["terminal"].as_u64()?;
    let width = (64 - limit.leading_zeros()) as usize;
    let chunk = ctr["resource"]["width"].as_u64()? as usize;
    if chunk == 0
        || width > cmp["resource"]["width"].as_u64()? as usize
        || width.div_ceil(chunk) + 3 > allocation::MAX_DISCRETE_PACKAGES as usize
    {
        return None;
    }
    let mut design = allocation::Design::default();
    discrete_capture::sample_registers(
        &mut design,
        bank,
        &[
            format!("GPIO{}", i["restart_gpio"].as_u64()?),
            "terminal".into(),
        ],
        &[
            "restart_sample".into(),
            format!("GPIO{}", i["terminal_gpio"].as_u64()?),
        ],
    )?;
    let rails = [("VCC", "3V3"), ("GND", "GND")];
    let mut pol = pins(decoder, &rails)?;
    for (role, signals, unused) in [
        ("A", vec!["restart_sample", "nonterminal"], "GND"),
        ("B", vec![], "GND"),
        ("enable_n", vec![], "GND"),
        (
            "Y",
            vec!["NC", "load_n", "NC", "NC", "NC", "terminal"],
            "NC",
        ),
    ] {
        lanes(
            decoder,
            &mut pol,
            role,
            &signals.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            unused,
        )?;
    }
    place(
        &mut design,
        decoder,
        "restart load polarity and published terminal polarity",
        pol,
    );
    let qs = (0..width).map(|b| format!("count_{b}")).collect::<Vec<_>>();
    let fixed = (0..width)
        .map(|b| {
            if limit >> b & 1 != 0 {
                "3V3".into()
            } else {
                "GND".into()
            }
        })
        .collect::<Vec<_>>();
    let mut eq = pins(
        cmp,
        &[rails[0], rails[1], ("E_n", "GND"), ("Y_n", "nonterminal")],
    )?;
    lanes(cmp, &mut eq, "A", &qs, "GND")?;
    lanes(cmp, &mut eq, "B", &fixed, "GND")?;
    place(
        &mut design,
        cmp,
        "terminal equality shared by count inhibition and publication",
        eq,
    );
    let mut carry = "3V3".to_owned();
    for (k, group) in qs.chunks(chunk).enumerate() {
        let next = if k + 1 == width.div_ceil(chunk) {
            "NC".into()
        } else {
            format!("carry{k}")
        };
        let mut wire = pins(
            ctr,
            &[
                rails[0],
                rails[1],
                ("CLR_n", "INIT_CLEAR_n"),
                ("CLK", "STROBE_n"),
                ("LOAD_n", "load_n"),
                ("ENP", "nonterminal"),
                ("ENT", &carry),
                ("RCO", &next),
            ],
        )?;
        lanes(ctr, &mut wire, "D", &[], "GND")?;
        lanes(ctr, &mut wire, "Q", group, "NC")?;
        place(
            &mut design,
            ctr,
            "common-edge synchronous count, priority zero load",
            wire,
        );
        carry = next;
    }
    let mut cfg = settled(
        design,
        clock,
        "Terminal-inhibited counter and registered indication",
        "Initialized terminal indication on each settled acquisition",
        json!([
            "Supply SAMPLE followed by exactly one complete active-low STROBE_n pulse per acquisition. Hold INIT_CLEAR_n low until counters settle, then sample terminal zero before observing.",
            "Sample restart and publish the old terminal comparison at SAMPLE. At the trailing strobe edge load zero with priority or increment while nonterminal. Allow count, cascade and comparator to settle before the next SAMPLE."
        ]),
    );
    cfg["counter_ports"] = i.clone();
    cfg["required_external_clock_signals"] = json!(["SAMPLE", "STROBE_n"]);
    Some(cfg)
}
