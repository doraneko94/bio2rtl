use super::*;

pub(super) fn function_name(f: &Value) -> &'static str {
    match f["kind"].as_str().unwrap_or("") {
        "feedback_accumulator" => "Feedback accumulator",
        "buffered_serial_transfer" => "Buffered serial transfer",
        "periodic" => "Periodic signal generator",
        "counter" => "Counter",
        "divider" => "Frequency divider",
        "edge_sequence" => "Edge sequence",
        "shift_register" => "Shift register",
        "pulse_width" => "Pulse-width measurement",
        "count_triggered_pulse" => "Count-triggered pulse",
        "hysteresis_counter" => "Hysteresis counter",
        "logic_gate" => "Logic gate",
        "quadrature_counter" => "Quadrature counter",
        "configured_pwm" => "Programmable PWM",
        "configured_compare" => "Programmable comparator",
        "timer" => "Timer",
        "data_hold" if f["evidence"]["count_source"].is_string() => "Capture register",
        "data_hold" => "Data register",
        "pwm" => "Pulse-width modulator",
        "i2c_target" => "I²C target",
        _ => "Functional block",
    }
}
fn description(f: &Value) -> String {
    let ev = &f["evidence"];
    let fallback = match f["kind"].as_str().unwrap_or("") {
        "feedback_accumulator" => "Feeds the stored result into the next addition.",
        "buffered_serial_transfer" => "Shifts serial data and retains a separate committed word.",
        "periodic" => "Repeats a state or output sequence at a recovered interval.",
        "counter" => "Updates the retained count on the indicated event.",
        "divider" => "Divides the input event stream to produce a slower output.",
        "edge_sequence" => "Advances through the recovered output sequence on qualifying edges.",
        "shift_register" => "Moves stored bits on each qualifying update.",
        "pulse_width" => "Counts sampling intervals during an asserted pulse.",
        "count_triggered_pulse" => "Produces a pulse when the count meets its trigger condition.",
        "hysteresis_counter" => "Changes the output at the recovered count thresholds.",
        "logic_gate" => "Maps input levels to the observed output.",
        "quadrature_counter" => {
            "Updates position according to the order of the sampled input transitions."
        }
        "configured_pwm" => "Uses the sampled setting to control pulse width.",
        "configured_compare" => "Compares the input or state with a stored setting.",
        "timer" => "Accumulates elapsed intervals under the recovered control conditions.",
        "data_hold" if ev["count_source"].is_string() => {
            "Captures the count and holds it until the next capture or clear."
        }
        "data_hold" => "Retains a value between qualifying updates.",
        "pwm" => "Generates a repeating pulse train with a controlled high interval.",
        "i2c_target" => "Responds to matching I²C bus transactions.",
        _ => "See the recovered transfer.",
    };
    let stages = list(&ev["stages"]);
    if !stages.is_empty() {
        return stages.join(". ");
    }
    let facts = props(
        ev,
        &[
            "operation",
            "update",
            "overflow",
            "divide_by",
            "period_ticks",
            "period_edges",
            "threshold",
            "setting_range",
            "simultaneous_order",
        ],
    );
    [
        fallback.to_owned(),
        facts,
        props(
            &ev["properties"],
            &["divide_by", "high_fraction", "address_7bit"],
        ),
        props(f, &["initial"]),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}
fn title(f: &Value) -> String {
    let width = f["width"]
        .as_u64()
        .map_or(String::new(), |w| format!("{w}-bit "));
    format!("{width}{}", function_name(f).to_lowercase())
}
pub(super) fn summary(h: &mut String, r: &Value, name: &str) -> Result<()> {
    let s = &r["semiconductor_selection"];
    let req = &s["requirements"];
    let features = &r["functions"]["features"];
    let mut names: Vec<_> = objects(features).map(|(_, f)| title(f)).collect();
    for (_, f) in objects(features) {
        if objects(&f["evidence"]["connected_word_transfer"])
            .any(|(_, t)| t["operand"]["serial"].is_number())
        {
            names.push("Serial input with independent parallel storage".into())
        }
    }
    let least = rows(&s["specialist_ics"])
        .filter(|c| c["coverage"] == "CONDITIONAL_WHOLE")
        .filter_map(|c| c["packages"].as_u64())
        .min();
    let mcus = rows(&s["microcontrollers"])
        .filter(|m| m["status"] == "CONDITIONAL")
        .map(|m| label(&m["part"]))
        .collect::<Vec<_>>()
        .join(", ");
    write!(
        h,
        "<header id='summary'><div class='eyebrow'>BIO2SPEC &nbsp;/&nbsp; SEMICONDUCTOR SELECTION</div><h1>{}</h1><p class='lead'>{}</p>",
        esc(name),
        if names.is_empty() {
            "No classified function".into()
        } else {
            esc(&names.join(" · "))
        }
    )?;
    h.push_str("<dl class='metrics'>");
    let cores = &r["functions"]["evidence"]["cores"];
    let bytes = r["bio_image_bytes"].as_u64().or_else(|| {
        let images = cores.as_object()?;
        (!images.is_empty()).then_some(())?;
        images
            .values()
            .try_fold(0u64, |sum, c| sum.checked_add(c["bytes"].as_u64()?))
    });
    for (k, v) in [
        ("Machine code", unit(&json!(bytes), "bytes")),
        ("Input GPIOs", count(&req["input_pins"])),
        ("Output GPIOs", count(&req["output_pins"])),
        ("Internal state", unit(&req["internal_state_bits"], "bits")),
        (
            "Discrete ICs",
            least.map_or("No whole solution".into(), |n| format!("{n} · conditional")),
        ),
    ] {
        write!(h, "<div><dt>{k}</dt><dd>{}</dd></div>", esc(&v))?;
    }
    write!(
        h,
        "</dl><p><b>Conditional MCU candidates</b> &nbsp; {} &nbsp;·&nbsp; <a href='#mcu'>Compare devices</a></p><div class='scope'><span>{}</span><span>{}</span><span>Hardware validation: {}</span></div></header>",
        if mcus.is_empty() {
            "None".into()
        } else {
            esc(&mcus)
        },
        if r["source_assessment"]["all_outputs_recognized"] == true
            && list(&r["functions"]["residual"]).is_empty()
        {
            "All modeled outputs recognized"
        } else {
            "Incomplete or unverified functional coverage"
        },
        source_rate(req).map_or("Required sample rate: unknown".into(), |f| format!(
            "Source sample rate: {f} Hz"
        )),
        if r["physical_test"] == "NOT_TESTED" {
            "not performed (NOT_TESTED)".into()
        } else {
            esc(&label(&r["physical_test"]))
        }
    )?;
    Ok(())
}
pub(super) fn functions(h: &mut String, r: &Value) -> Result<()> {
    let g = &r["functions"];
    table(
        h,
        &[
            "ID",
            "Function",
            "Width",
            "Input",
            "Trigger",
            "Output",
            "Description",
        ],
    );
    for (id, f) in objects(&g["features"]) {
        let mut inputs = rows(&g["connections"])
            .filter(|e| e["to"] == *id && e["role"] != "sample_clock")
            .filter_map(|e| e["from"].as_str())
            .collect::<BTreeSet<_>>();
        if let Some(stages) = r["functions"]["evidence"]["connected_stages"]["nodes"].as_object() {
            for (key, n) in stages {
                if !rows(&r["functions"]["evidence"]["connected_stages"]["connections"])
                    .any(|e| e["from"] == *key)
                    && !n["spec"]
                        .as_str()
                        .is_some_and(|s| s.contains(" rising") || s.contains(" falling"))
                {
                    continue;
                }
                if let Some(p) = n["spec"].as_str().filter(|s| s.starts_with("GPIO")) {
                    inputs.insert(p);
                }
            }
        }
        let outputs = rows(&g["connections"])
            .filter(|e| e["from"] == *id)
            .filter_map(|e| e["to"].as_str())
            .collect::<Vec<_>>()
            .join(", ");
        write!(
            h,
            "<tr id='feature-{}' data-select='{}'><td><button class='link' data-select='{}'>{}</button></td>",
            esc(id),
            esc(id),
            esc(id),
            esc(id)
        )?;
        cells(
            h,
            &[
                function_name(f).into(),
                bits(&f["width"]),
                inputs.into_iter().collect::<Vec<_>>().join(", "),
                match (f["input"].as_u64(), f["edge"].as_str()) {
                    (Some(pin), Some(edge @ ("rising" | "falling"))) => {
                        format!("GPIO{pin} {edge} edge")
                    }
                    _ => label(&f["edge"]),
                },
                outputs,
                description(f),
            ],
        );
        h.push_str("</tr>");
    }
    end_table(h);
    if objects(&g["features"]).next().is_none() {
        h.push_str("<p>No recognized feature. See the retained operations and unresolved behavior below.</p>");
    }
    Ok(())
}
pub(super) fn resources(h: &mut String, r: &Value) -> Result<()> {
    let s = &r["semiconductor_selection"]["requirements"];
    let pinset = |k: &str| {
        rows(&s[k])
            .filter_map(Value::as_u64)
            .collect::<BTreeSet<_>>()
    };
    let (ins, outs) = (pinset("input_pins"), pinset("output_pins"));
    write!(
        h,
        "<h3>GPIO interface</h3><p><strong>{}</strong> known physical pins · {} used in both directions.</p>",
        esc(&label(&s["known_gpio_count"])),
        ins.intersection(&outs).count()
    )?;
    table(h, &["Pin", "Direction", "Logical bit or role"]);
    for pin in ins.union(&outs) {
        let mut roles = vec![];
        for (id, f) in objects(&r["functions"]["features"]) {
            if let Some(bit) = f["outputs"].get(pin.to_string()) {
                roles.push(format!("{id} output [{bit}]"));
            }
            if f["input"].as_u64() == Some(*pin) {
                roles.push(format!("{id} {}", label(&f["edge"])));
            }
        }
        let id = format!("GPIO{pin}");
        for e in
            rows(&r["functions"]["connections"]).filter(|e| e["from"] == id && e["role"] != "input")
        {
            roles.push(format!("{} {}", label(&e["to"]), label(&e["role"])));
        }
        for (name, node) in objects(&r["functions"]["evidence"]["connected_stages"]["nodes"]) {
            if node["spec"]
                .as_str()
                .is_some_and(|s| s.split(|c: char| !c.is_alphanumeric()).any(|t| t == id))
            {
                roles.push(format!("{} ({name})", label(&node["kind"])));
            }
        }
        row(
            h,
            &[
                id,
                match (ins.contains(pin), outs.contains(pin)) {
                    (true, true) => "Bidirectional",
                    (true, false) => "Input",
                    _ => "Output",
                }
                .into(),
                roles.join(" · "),
            ],
        );
    }
    end_table(h);
    h.push_str("<h3>Retained state</h3>");
    table(h, &["State", "Role", "Bits", "Initial value", "Update"]);
    for st in rows(&s["state"]) {
        let word = &st["word"];
        let f = objects(&r["functions"]["features"]).find(|(_, f)| f["evidence"]["word"] == *word);
        let nodes = &r["functions"]["circuits"]["storage"];
        let nets = &r["functions"]["circuits"]["nets"];
        let storage = rows(nodes).find(|n| n["word"] == *word);
        let history = storage.is_some_and(|n| {
            let d = &nets[n["d"].to_string()];
            d["op"] == "sample"
                || (d["op"] == "and"
                    && rows(&d["inputs"]).any(|i| nets[i.to_string()]["op"] == "sample")
                    && rows(&d["inputs"]).any(|i| nets[i.to_string()]["op"] == "literal"))
        });
        let role = if let Some((id, f)) = f {
            format!("{id} · {}", function_name(f))
        } else if history {
            "Previous input states".into()
        } else {
            label(&st["role"]).replace('_', " ")
        };
        row(
            h,
            &[
                format!("x{word}"),
                role,
                label(&st["retained_bits"]),
                label(&st["initial"]),
                if history {
                    "On sampling".into()
                } else {
                    f.map_or_else(
                        || storage.map_or("Unknown".into(), |s| format!("Word net n{}", s["d"])),
                        |(_, f)| label(&f["edge"]),
                    )
                },
            ],
        );
    }
    end_table(h);
    write!(
        h,
        "<p>Internal state totals {}. Pad publication, MCU workspace and BIO instruction bytes are accounted for separately.</p>",
        esc(&unit(&s["internal_state_bits"], "bits"))
    )?;
    h.push_str("<h3>Sampling and publication</h3>");
    table(h, &["Quantity", "Recovered value"]);
    let t = &s["timebase"];
    for (k, v) in [
        ("Source clock", unit(&t["instruction_clock_hz"], "Hz")),
        ("Quantum divider (raw)", label(&t["quantum_divider_raw"])),
        ("Sample interval", display(&t["sample_period_seconds"])),
        (
            "State and GPIO update interval",
            unit(
                &t["gpio_and_state_update_interval_quantum_ticks"],
                "Quantum ticks",
            ),
        ),
        (
            "Sampled result to publication",
            unit(
                &t["sampled_result_to_publication_quantum_ticks"],
                "Quantum ticks",
            ),
        ),
        (
            "Input stability",
            label(&t["initialized_external_input_condition"]),
        ),
        (
            "Physical pad aperture",
            unit(&t["physical_pad_aperture_seconds"], "s"),
        ),
    ] {
        row(h, &[k.into(), v]);
    }
    end_table(h);
    Ok(())
}
pub(super) fn source_rate(req: &Value) -> Option<f64> {
    let t = &req["timebase"]["sample_period_seconds"];
    let seconds = t
        .as_f64()
        .or_else(|| Some(t["numerator"].as_f64()? / t["denominator"].as_f64()?))?;
    (seconds > 0.).then(|| 1. / seconds)
}
