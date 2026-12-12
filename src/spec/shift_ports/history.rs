//! Match a sampled serial history whose all-zero/all-one predicates update a held bit.
use super::*;

pub(super) fn identify(s: &mut Sample, group: &Value) -> Option<Value> {
    let p = &group["parameters"];
    let word = p["word"].as_u64()? as usize;
    let w = group["width_bits"].as_u64()? as usize;
    let pin = p["serial_gpio"].as_u64()? as usize;
    if !(1..8).contains(&w)
        || p["direction"] != "left"
        || s.initial[word] != 0
        || s.initial_oe.count_ones() != 1
        || s.initial_data & s.initial_oe != 0
    {
        return None;
    }
    let out = s.initial_oe.trailing_zeros() as usize;
    let input = s.input[pin];
    let q = s.current[word];
    if s.next[word][0] != input
        || s.next[word][1..w] != q[..w - 1]
        || (0..32).any(|b| s.oe[b] != usize::from(b == out))
    {
        return None;
    }
    let ones = q[..w].iter().fold(input, |v, &bit| s.bdd.and(v, bit));
    let mixed_or_high = q[..w].iter().fold(input, |v, &bit| s.bdd.or(v, bit));
    for held in 0..16 {
        if held == word || s.initial[held] != 0 || s.current[held][0] < 2 {
            continue;
        }
        let keep = s.bdd.and(mixed_or_high, s.current[held][0]);
        let result = s.bdd.or(ones, keep);
        if s.next[held][0] == result && s.data[out] == result {
            return Some(
                json!({"mode":"sampled_consensus","history_word":word,"retained_history_bits":w,"test_width":w+1,"held_word":held,
                "input_gpio":pin,"output_gpio":out,"proof":"ROBDD checks the retained shift lanes, both consensus predicates on prior history plus current input, next held bit, staged DATA and every OE. Unused high history bits do not affect the observed cone."}),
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
    let shift = model("bidirectional_shift_register")?;
    let cmp = model("active_low_equality_comparator")?;
    let bank = model("positive_d_register")?;
    let w = i["retained_history_bits"].as_u64()? as usize;
    let width = shift["resource"]["lanes"].as_u64()? as usize;
    if width == 0 || w + 1 > cmp["resource"]["width"].as_u64()? as usize {
        return None;
    }
    let input = format!("GPIO{}", i["input_gpio"].as_u64()?);
    let mut design = allocation::Design::default();
    let mut compare = (0..w).map(|b| format!("history_{b}")).collect::<Vec<_>>();
    let mut serial = "sample_bit".to_owned();
    let rails = [("VCC", "3V3"), ("GND", "GND")];
    for group in compare.chunks(width) {
        let mut wire = pins(
            shift,
            &[
                rails[0],
                rails[1],
                ("CLK", "STROBE_n"),
                ("MR_n", "INIT_CLEAR_n"),
                ("S0", "3V3"),
                ("S1", "GND"),
                ("DSR", &serial),
                ("DSL", "GND"),
            ],
        )?;
        lanes(shift, &mut wire, "D", &[], "GND")?;
        lanes(shift, &mut wire, "Q", group, "NC")?;
        place(
            &mut design,
            shift,
            "advance prior history after acquiring the decision",
            wire,
        );
        serial = group.last()?.clone();
    }
    compare.push(input.clone());
    for (net, value) in [("not_all_high", "3V3"), ("not_all_low", "GND")] {
        let mut wire = pins(cmp, &[rails[0], rails[1], ("E_n", "GND"), ("Y_n", net)])?;
        lanes(cmp, &mut wire, "A", &compare, "GND")?;
        lanes(
            cmp,
            &mut wire,
            "B",
            &vec![value.to_owned(); compare.len()],
            "GND",
        )?;
        place(
            &mut design,
            cmp,
            "compare retained history and the current input",
            wire,
        );
    }
    phase_source::logic_gates(
        &mut design,
        parts,
        7,
        &[
            ("held", "not_all_low", "drop_held"),
            ("drop_held", "not_all_high", "new_held"),
        ],
        "hold the decision on a mixed history",
    )?;
    discrete_capture::sample_registers(
        &mut design,
        bank,
        &[input, "new_held".into(), "held".into()],
        &[
            "sample_bit".into(),
            "held".into(),
            format!("GPIO{}", i["output_gpio"].as_u64()?),
        ],
    )?;
    let mut cfg = settled(
        design,
        clock,
        "Serial history and registered consensus",
        "Complete initialized decision and previous-sample publication",
        json!([
            "Supply one SAMPLE rising edge followed by one low STROBE_n pulse. At SAMPLE publish the old held bit, capture the new decision and input. At the trailing strobe edge shift the captured bit into history.",
            "Clear history and initialize decision, sampled input and publication to zero before operation (hold input low and clock twice while history is cleared). Meet the complete input-to-comparison-to-register setup path and same-edge hold."
        ]),
    );
    cfg["shift_ports"] = i.clone();
    cfg["required_external_clock_signals"] = json!(["SAMPLE", "STROBE_n"]);
    Some(cfg)
}
