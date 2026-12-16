mod feature_inputs;
mod implementation;
mod layout;
mod sections;
mod solutions;
use super::*;
use sections::{function_name, source_rate};
use std::fmt::Write as _;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn data(s: &Value) -> String {
    esc(&serde_json::to_string_pretty(s).unwrap())
}
fn label(v: &Value) -> String {
    match v {
        Value::Null => "Unknown".into(),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}
fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn props(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .filter_map(|k| {
            v.get(k)
                .filter(|x| !x.is_null())
                .map(|x| format!("{} {}", k.replace('_', " "), label(x)))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}
fn params(n: &Value) -> String {
    let f = &n["spec"];
    let ev = &f["evidence"];
    let mut terms = vec![
        props(f, &["instances", "edge", "feedback", "op", "modulus"]),
        props(
            ev,
            &[
                "period_ticks",
                "quantum_period_ticks",
                "divide_by",
                "resolution_quantum_ticks",
                "pulse_sample_ticks",
                "threshold",
                "setting_range",
            ],
        ),
        props(&ev["properties"], &["divide_by", "address_7bit"]),
        props(&f["parameters"], &["direction", "period_samples"]),
        props(&f["capture"], &["edge", "trigger"]),
    ];
    if let Some(p) = f.as_str() {
        terms.push(p.into())
    }
    terms.retain(|s| !s.is_empty());
    terms.join(" · ")
}
struct Ports<'a> {
    inputs: BTreeMap<&'a str, Vec<&'a Value>>,
    outputs: BTreeMap<&'a str, Vec<&'a Value>>,
}
impl<'a> Ports<'a> {
    fn new(view: &'a Value) -> Self {
        let mut ports = Self {
            inputs: BTreeMap::new(),
            outputs: BTreeMap::new(),
        };
        for e in rows(&view["connections"]) {
            ports
                .inputs
                .entry(e["to"].as_str().unwrap())
                .or_default()
                .push(e);
            ports
                .outputs
                .entry(e["from"].as_str().unwrap())
                .or_default()
                .push(e);
        }
        ports
    }
}
fn port(e: &Value, incoming: bool) -> String {
    let (a, b) = if incoming {
        ("from", "output")
    } else {
        ("to", "input")
    };
    format!("{}.{} · {}b", label(&e[a]), label(&e[b]), e["width"])
}
fn wire_title(e: &Value) -> String {
    esc(&format!(
        "{}.{} → {}.{} · {} bits · {}",
        label(&e["from"]),
        label(&e["output"]),
        label(&e["to"]),
        label(&e["input"]),
        e["width"],
        label(&e["role"])
    ))
}
fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return esc(s);
    }
    esc(&format!("{}…", s.chars().take(max - 1).collect::<String>()))
}
// Each row is a port neighborhood. Net labels refer to the same node at every
// occurrence, including feedback and fan-out; no graph inference in the renderer.
fn diagram(view: &Value, ids: &[&str], ports: &Ports, title: &str) -> String {
    let mut svg = String::new();
    let mut y = 52usize;
    for &id in ids {
        let n = &view["nodes"][id];
        let left = ports.inputs.get(id).map(Vec::as_slice).unwrap_or_default();
        let right = ports.outputs.get(id).map(Vec::as_slice).unwrap_or_default();
        let h = 84.max(20 * (left.len().max(right.len()) + 1));
        let _ = write!(
            svg,
            "<g data-node=\"{}\"><rect x=\"355\" y=\"{y}\" width=\"330\" height=\"{h}\" rx=\"1\" fill=\"white\" stroke=\"#555\"/><text x=\"371\" y=\"{}\" font-size=\"12\">{}</text><text x=\"371\" y=\"{}\" font-weight=\"bold\">{}</text>",
            esc(id),
            y + 18,
            esc(id),
            y + 40,
            short(&label(&n["kind"]).replace('_', " "), 35)
        );
        let spec = format!("{} bits · {}", label(&n["width"]), params(n));
        let _ = write!(
            svg,
            "<text x=\"371\" y=\"{}\" font-size=\"12\"><title>{}</title>{}</text>",
            y + 62,
            esc(&spec),
            short(&spec, 48)
        );
        for (incoming, list) in [(true, left), (false, right)] {
            for (i, e) in list.iter().enumerate() {
                let py = y + 17 + i * 20;
                let role = label(&e["role"]);
                let (color, dash) = match role.as_str() {
                    "event" | "sample_clock" => ("#222", "5 2"),
                    "initialization" | "sync_clear" => ("#222", "2 2"),
                    "data" | "output" | "old_state" | "prior_publication" => ("#222", "none"),
                    _ => ("#222", "4 2"),
                };
                let (x1, x2, tx) = if incoming {
                    (284, 355, 12)
                } else {
                    (685, 752, 760)
                };
                let name = port(e, incoming);
                let _ = write!(
                    svg,
                    "<g class=\"signal\"><title>{}</title><path d=\"M{x1} {py}H{x2}\" fill=\"none\" stroke=\"{color}\" stroke-dasharray=\"{dash}\"/><path d=\"M{} {}l5 3 -5 3\" fill=\"{color}\"/><text x=\"{tx}\" y=\"{}\" font-size=\"12\">{}</text></g>",
                    wire_title(e),
                    x2 - 5,
                    py - 3,
                    py + 4,
                    short(&format!("{name} · {role}"), 43)
                );
            }
        }
        svg.push_str("</g>");
        y += h + 14;
    }
    format!(
        "<svg class=\"port-sheet\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1060 {y}\" width=\"1060\" height=\"{y}\" role=\"img\" font-family=\"system-ui,sans-serif\" fill=\"#222\"><title>{}</title><rect width=\"100%\" height=\"100%\" fill=\"white\"/><text x=\"12\" y=\"23\" font-size=\"17\" font-weight=\"bold\">{}</text><text x=\"12\" y=\"42\" font-size=\"12\">Source port</text><text x=\"370\" y=\"42\" font-size=\"12\">Circuit instance</text><text x=\"760\" y=\"42\" font-size=\"12\">Destination port</text>{svg}</svg>",
        esc(title),
        esc(title)
    )
}
/// Pin-numbered package drawings. Identical net labels connect across packages.
/// Use terminal lists as supplied, including connectors with nonnumeric identifiers.
fn package_diagram(nets: &serde_json::Map<String, Value>, assignments: &Value) -> String {
    let mut packages = BTreeMap::<&str, Vec<(&str, &str)>>::new();
    for (signal, pins) in nets {
        for pin in rows(pins).filter_map(Value::as_str) {
            if let Some((chip, number)) = pin.rsplit_once('.') {
                packages.entry(chip).or_default().push((number, signal));
            }
        }
    }
    // NC terminals are deliberately absent from shared nets. Draw each separately.
    for chip in rows(assignments) {
        if let Some(unit) = chip["unit"].as_str()
            && let Some(pins) = packages.get_mut(unit)
        {
            for (number, signal) in objects(&chip["pins"]) {
                if signal == "NC" && !pins.iter().any(|(pin, _)| *pin == number) {
                    pins.push((number, "NC"));
                }
            }
        }
    }
    let mut body = String::new();
    let count = packages.len();
    let cols = count.clamp(1, 3);
    let max_rows = packages
        .values()
        .map(|pins| pins.len().div_ceil(2))
        .max()
        .unwrap_or(1);
    let label_chars = nets.keys().map(|n| n.chars().count()).max().unwrap_or(5);
    let pitch = 2 * (label_chars.max(8) * 8 + 76);
    let height = max_rows * 20 + 74;
    for (index, (part, mut pins)) in packages.into_iter().enumerate() {
        pins.sort_by_key(|(pin, _)| (pin.parse::<usize>().unwrap_or(usize::MAX), *pin));
        let x = index % cols * pitch + pitch / 2;
        let y = index / cols * height + 28;
        let half = pins.len().div_ceil(2);
        write!(body,"<g><title>{}</title><text x='{x}' y='{y}' text-anchor='middle' font-weight='bold'>{}</text><rect x='{}' y='{}' width='74' height='{}' fill='#f1f6f6' stroke='#526a74'/>",esc(part),esc(part),x-37,y+8,half*20+8).unwrap();
        for (i, (pin, signal)) in pins.iter().enumerate() {
            let left = i < half;
            let row = if left { i } else { pins.len() - 1 - i };
            let yy = y + 25 + 20 * row;
            let (edge, tip, textx, numberx, anchor) = if left {
                (x - 37, x - 53, x - 57, x - 23, "end")
            } else {
                (x + 37, x + 53, x + 57, x + 23, "start")
            };
            write!(body,"<path d='M{edge} {}H{tip}' stroke='#506774'/><text x='{numberx}' y='{yy}' text-anchor='middle'>{}</text><text x='{textx}' y='{yy}' text-anchor='{anchor}'>{}</text>",yy-4,esc(pin),esc(signal)).unwrap();
        }
        body.push_str("</g>");
    }
    let (w, h) = (cols * pitch, count.div_ceil(cols).max(1) * height);
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {w} {h}' width='{w}' height='{h}' font-size='12' font-family='monospace' role='img'><title>Numbered package terminals and shared nets</title><rect width='100%' height='100%' fill='white'/>{body}</svg>"
    )
}

fn requirements(h: &mut String, view: &Value, title: &str) -> Result<()> {
    let Some(nodes) = view["nodes"].as_object() else {
        return Ok(());
    };
    let ports = Ports::new(view);
    write!(
        h,
        "<details><summary>{} · {} nodes</summary><table><tr><th>Instance</th><th>Bits</th><th>Timing and state</th><th>Input ports and sources</th><th>Output ports and sinks</th></tr>",
        esc(title),
        nodes.len()
    )?;
    for (id, n) in nodes {
        let links = |list: Option<&Vec<&Value>>, incoming| {
            list.into_iter()
                .flatten()
                .map(|e| {
                    format!(
                        "{} · {} · {}",
                        label(&e[if incoming { "input" } else { "output" }]),
                        port(e, incoming),
                        label(&e["role"])
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        write!(
            h,
            "<tr data-instance=\"{}\"><td>{}<br>{}</td><td>{}</td><td>{}<details><summary>State and source</summary><pre>{}</pre></details></td><td><pre>{}</pre></td><td><pre>{}</pre></td></tr>",
            esc(id),
            esc(id),
            esc(&label(&n["kind"])),
            esc(&label(&n["width"])),
            esc(&params(n)),
            data(&n["spec"]),
            esc(&links(ports.inputs.get(id.as_str()), true)),
            esc(&links(ports.outputs.get(id.as_str()), false))
        )?;
    }
    h.push_str("</table></details>");
    Ok(())
}
fn parts(c: &Value) -> String {
    c["devices"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(p, n)| format!("{p} × {n}"))
        .collect::<Vec<_>>()
        .join(", ")
}
/// A row connects a symbolic write enable and shared data nets to one old-Q bank.
fn event_diagram(net: &Value, pads: &Value) -> Option<String> {
    let registers = net["registers"].as_object()?;
    let detectors = net["scheduler_circuit"]["detect"].as_object()?;
    let drivers: Vec<_> = rows(&pads["pads"])
        .filter(|p| rows(&p["packages"]).next().is_some())
        .collect();
    let height = 155 + 38 * registers.len() + 24 * (detectors.len() + drivers.len());
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='920' height='{height}' viewBox='0 0 920 {height}' font-family='system-ui' font-size='13' role='img'><title>Qualified-event controller and datapath</title><rect width='100%' height='100%' fill='white'/><g fill='#193d38'><text x='12' y='22' font-size='17'>Qualified-event controller and datapath</text><text x='12' y='49'>Event / predicate decision outputs</text><text x='310' y='49'>Word data sources</text><text x='602' y='49'>Parallel state bank</text>"
    );
    for (idx, (id, state)) in registers.iter().enumerate() {
        let y = 77 + 38 * idx;
        let list = |field: &str| {
            let all = rows(&state["writes"])
                .map(|w| label(&w[field]))
                .collect::<Vec<_>>();
            let short = all.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            (
                if all.len() > 3 {
                    format!("{short} …")
                } else {
                    short
                },
                all.join(", "),
            )
        };
        let (en, all_en) = list("enable");
        let (d, all_d) = list("data");
        let kind = if state["constant_control_candidate"] == true {
            "control"
        } else {
            "state"
        };
        let publication = match id.as_str() {
            "G_DIR" => " → pad enable",
            "G_DATA" => " → pad data",
            _ => "",
        };
        write!(svg,"<g><title>{} enables [{}], data words [{}]; default holds Q</title><path d='M187 {y}h85 M470 {y}h108' fill='none' stroke='#222'/><text x='12' y='{y}'>g: {}</text><text x='314' y='{y}'>d: {}</text><text x='600' y='{y}'>{} [{}] · {kind}{publication}</text></g>",esc(id),esc(&all_en),esc(&all_d),esc(if en.is_empty(){"hold"}else{&en}),esc(&d),esc(id),esc(&label(&state["width"]))).ok()?;
    }
    let mut y = 96 + 38 * registers.len();
    write!(
        svg,
        "<text x='12' y='{y}' font-weight='bold'>Event inputs and history</text>"
    )
    .ok()?;
    for (id, det) in detectors {
        y += 24;
        let qualifiers = rows(&det["qualify"])
            .map(|q| format!("GPIO{} = {}", q[0], q[1]))
            .collect::<Vec<_>>();
        write!(
            svg,
            "<text x='12' y='{y}'>{} = ({} = {}) and (GPIO{} = {}){}</text>",
            esc(id),
            esc(&label(&det["history"])),
            esc(&label(&det["before"])),
            esc(&label(&det["input_bit"])),
            esc(&label(&det["after"])),
            if qualifiers.is_empty() {
                String::new()
            } else {
                format!(" and {}", esc(&qualifiers.join(" and ")))
            }
        )
        .ok()?;
    }
    y += 26;
    write!(svg,"<text x='12' y='{y}' font-weight='bold'>Settled outputs after the parallel state update</text>").ok()?;
    for pad in drivers {
        y += 24;
        let chips = rows(&pad["packages"])
            .map(|p| esc(&label(&p["part"])))
            .collect::<Vec<_>>();
        write!(
            svg,
            "<text x='12' y='{y}'>G_DIR.Q[{}], G_DATA.Q[{}] → {} → {} · {}</text>",
            esc(&label(&pad["bit"])),
            esc(&label(&pad["bit"])),
            chips.join(" → "),
            esc(&label(&pad["sense"])),
            esc(&label(&pad["driver"]))
        )
        .ok()?;
    }
    svg.push_str("</g></svg>");
    Some(svg)
}

fn objects(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flatten()
}
fn list(v: &Value) -> Vec<String> {
    match v {
        Value::Null => vec![],
        Value::Array(a) => a.iter().map(display).collect(),
        _ => vec![display(v)],
    }
}
fn display(v: &Value) -> String {
    match v {
        Value::Object(o) => o
            .iter()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| format!("{}: {}", k.replace('_', " "), display(v)))
            .collect::<Vec<_>>()
            .join(" · "),
        Value::Array(a) => a.iter().map(display).collect::<Vec<_>>().join(", "),
        _ => label(v),
    }
}
fn unit(v: &Value, u: &str) -> String {
    if v.is_null() {
        return "Unknown".into();
    }
    let n = if let Some(i) = v.as_u64() {
        let s = i.to_string();
        s.chars()
            .enumerate()
            .map(|(k, c)| {
                if k > 0 && (s.len() - k).is_multiple_of(3) {
                    format!(",{c}")
                } else {
                    c.to_string()
                }
            })
            .collect()
    } else {
        label(v)
    };
    format!("{n} {u}")
}
fn bits(v: &Value) -> String {
    unit(v, if v == 1 { "bit" } else { "bits" })
}
fn count(v: &Value) -> String {
    v.as_array()
        .map_or("Unknown".into(), |a| a.len().to_string())
}
fn table(h: &mut String, titles: &[&str]) {
    h.push_str("<div class='scroll'><table><thead><tr>");
    for title in titles {
        write!(h, "<th scope='col'>{}</th>", esc(title)).unwrap();
    }
    h.push_str("</tr></thead><tbody>");
}
fn end_table(h: &mut String) {
    h.push_str("</tbody></table></div>");
}
fn cells(h: &mut String, values: &[String]) {
    for v in values {
        write!(
            h,
            "<td>{}</td>",
            if v.is_empty() { "—".into() } else { esc(v) }
        )
        .unwrap();
    }
}
fn row(h: &mut String, values: &[String]) {
    h.push_str("<tr>");
    cells(h, values);
    h.push_str("</tr>");
}
const STATUS: &[(&str, &str)] = &[
    (
        "FULL_FUNCTION_MATCH",
        "One device matches the modeled function; check the stated conditions.",
    ),
    (
        "ASSISTED_MATCH",
        "The modeled function uses supporting components.",
    ),
    (
        "CONDITIONAL_WHOLE",
        "All modeled outputs and resources are covered under the stated conditions.",
    ),
    (
        "PARTIAL_IMPLEMENTATION",
        "Additional functions or connections remain to be implemented.",
    ),
    ("PARTIAL", "Only part of the behavior is covered."),
    (
        "INCOMPATIBLE",
        "A required behavior conflicts with the product model.",
    ),
    (
        "CONDITIONAL",
        "The implementation fits under the listed resource and timing assumptions.",
    ),
    (
        "DESIGN_CANDIDATE",
        "A proposed implementation still has unresolved requirements.",
    ),
    ("INSUFFICIENT", "A modeled device limit is exceeded."),
    (
        "UNDETERMINED",
        "The available model cannot decide suitability.",
    ),
    (
        "PASS",
        "The specified check succeeded within its stated scope.",
    ),
    ("FAIL", "A check found a discrepancy."),
    ("UNKNOWN", "Evidence is insufficient for a decision."),
];
fn badge(v: &Value) -> String {
    let s = label(v);
    let d = STATUS.iter().find(|(k, _)| *k == s).map_or("", |(_, d)| *d);
    format!("<span class='status' title='{}'>{}</span>", esc(d), esc(&s))
}
const SECTIONS: [(&str, &str); 8] = [
    ("summary", "Summary"),
    ("architecture", "Functional architecture"),
    ("resources", "Resource requirements"),
    ("discrete", "Discrete IC solutions"),
    ("mcu", "Microcontroller solutions"),
    ("implementation", "FPGA / ASIC implementation"),
    ("verification", "Verification and limitations"),
    ("details", "Detailed analysis"),
];
fn section(h: &mut String, i: usize) {
    let (id, title) = SECTIONS[i];
    write!(h, "<section id='{id}'><h2>{title}</h2>").unwrap();
}
fn source_name(input: &Path) -> String {
    let file = input.file_name().unwrap_or_default().to_string_lossy();
    input.parent().and_then(Path::file_name).map_or_else(
        || file.to_string(),
        |dir| format!("{}/{file}", dir.to_string_lossy()),
    )
}

fn hardware_summary(hw: &Value) -> String {
    let scope = if hw["image_relationship"] == "observed_image" {
        String::new()
    } else {
        format!(
            " for the {} implementation of this demo",
            label(&hw["tested_variant"]).to_uppercase()
        )
    };
    format!(
        "Hardware verified{scope} · {}",
        list(&hw["platforms"]).join(" · ")
    )
}

fn render(dir: &Path, name: &str, r: &Value, input: Option<&Path>) -> Result<()> {
    let arch = &r["architecture"];
    let f = &r["functions"];
    let sel = &r["semiconductor_selection"];
    let default = &arch[arch["default_view"].as_str().unwrap_or("overview")];
    let stages = &f["evidence"]["connected_stages"];
    let v = if stages["nodes"].is_object() {
        stages
    } else {
        default
    };
    let drawing = layout::draw(v, &f["features"], std::ptr::eq(v, stages)).unwrap_or_else(|| {
        let ids = objects(&v["nodes"])
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>();
        diagram(v, &ids, &Ports::new(v), "Signal ports by instance")
    });
    let mut h = format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'><title>{} · bio2spec</title><style>{}</style></head><body><aside><div class='brand'>bio<span>2</span>spec</div><nav aria-label='Report contents'>",
        esc(name),
        include_str!("report/page.css")
    );
    for (id, title) in SECTIONS {
        write!(h, "<a href='#{id}'>{title}</a>")?;
    }
    h.push_str("</nav></aside><main>");
    sections::summary(&mut h, r, name)?;
    section(&mut h, 1);
    write!(
        h,
        "<div class='figure'><div class='tools'><b>Functional block diagram</b><button id='smaller' aria-label='Zoom out'>−</button><button id='larger' aria-label='Zoom in'>+</button><button id='fit'>Fit</button><a href='architecture.svg'>Open SVG</a><a href='architecture.svg' download>Save</a></div><div class='viewport'>{drawing}</div></div>"
    )?;
    sections::functions(&mut h, r)?;
    h.push_str("</section>");
    section(&mut h, 2);
    sections::resources(&mut h, r)?;
    h.push_str("</section>");
    section(&mut h, 3);
    solutions::discrete(&mut h, r)?;
    h.push_str("</section>");
    section(&mut h, 4);
    solutions::mcus(&mut h, r)?;
    h.push_str("</section>");
    section(&mut h, 5);
    implementation::guide(
        &mut h,
        input,
        r["source_assessment"]["sampled_semantics_available"] == true,
    )?;
    if let Some(mut result) = sel["fpga_asic"]["recorded_result"].as_object().cloned() {
        if result
            .get("portable_proof")
            .is_some_and(|p| p == "NOT_TESTED")
        {
            result.remove("portable_proof");
        }
        write!(
            h,
            "<details><summary>Previously recorded implementation evidence</summary><p>{}</p></details>",
            esc(&display(&Value::Object(result)))
        )?;
    }
    h.push_str("</section>");
    section(&mut h, 6);
    table(&mut h, &["Property", "Evidence and scope"]);
    let source = &r["source_assessment"];
    for (k, v) in [
        (
            "Recognized functions",
            format!(
                "{} feature(s) in the {} model.",
                objects(&f["features"]).count(),
                label(&f["model"])
            ),
        ),
        (
            "Output coverage",
            match source["all_outputs_recognized"].as_bool() {
                Some(true) => "All modeled outputs recognized",
                Some(false) => "Incomplete",
                None => "Unknown",
            }
            .into(),
        ),
        (
            "Resource assignment",
            "See each whole or partial configuration and its remaining work.".into(),
        ),
        (
            "Initialized behavior",
            display(&f["evidence"]["official_rtl_equivalence"]),
        ),
        ("Power-up and startup", label(&source["startup"])),
        (
            "Required sampling rate",
            source_rate(&sel["requirements"])
                .map_or("Unknown".into(), |v| format!("{v} samples/s")),
        ),
        (
            "Electrical conditions",
            format!(
                "Target supply: {}. Check package timing, drive and load for the assembled circuit.",
                unit(&r["io_supply_mv"], "mV")
            ),
        ),
    ] {
        if !matches!(v.as_str(), "NOT_TESTED" | "UNVERIFIED") {
            row(&mut h, &[k.into(), v]);
        }
    }
    if source["strict_pin_timing"]
        .as_str()
        .is_some_and(|v| v != "UNVERIFIED")
    {
        row(
            &mut h,
            &[
                "Physical pin timing".into(),
                label(&source["strict_pin_timing"]),
            ],
        );
    }
    end_table(&mut h);
    if let Some(hw) = r.get("hardware_verification") {
        write!(
            h,
            "<h3 id='hardware-verification'>Hardware functional verification</h3><p>{}. {} {}</p><p>{} · {}.</p>",
            esc(&list(&hw["platforms"]).join(" · ")),
            esc(&label(&hw["function"])),
            esc(&label(&hw["scope"])),
            esc(&label(&hw["source"])),
            esc(&label(&hw["reported_on"]))
        )?;
        write!(
            h,
            "<p>Tested {} image: {} bytes · SHA-256 <code>{}</code>. FPGA setup: {} Hz, divider {}. Assembled parts: {}.</p>",
            esc(&label(&hw["tested_variant"]).to_uppercase()),
            esc(&label(&hw["tested_image_bytes"])),
            esc(&label(&hw["tested_machine_sha256"])),
            esc(&label(&hw["configuration"]["clock_hz"])),
            esc(&label(&hw["configuration"]["divider"])),
            esc(&display(&hw["configuration"]["assembled_devices"]))
        )?;
        if hw["image_relationship"] == "digitally_compared_image" {
            write!(
                h,
                "<p>This assembly image was compared digitally using the same demo stimuli ({} settled DATA/OE observations in the official BIO simulation). The physical observation applies to the tested image identified above.</p>",
                esc(&label(
                    &hw["digital_comparison"]["official_APB_Q500_25MHz_DATA_OE"]
                ))
            )?;
        }
    }
    h.push_str("<h3 id='unresolved-behavior'>Unresolved behavior</h3>");
    let residual = list(&f["residual"]);
    if residual.is_empty() {
        h.push_str(if source["all_outputs_recognized"] == true {
            "<p>No unresolved behavior reported for the modeled outputs.</p>"
        } else {
            "<p>No individual residual listed. Complete output coverage has not been established.</p>"
        });
    } else {
        h.push_str("<ul>");
        for issue in residual {
            write!(h, "<li>{}</li>", esc(&issue))?;
        }
        h.push_str("</ul>");
    }
    h.push_str("<details><summary>Assessment codes and definitions</summary>");
    table(&mut h, &["Code", "Meaning"]);
    for (k, v) in STATUS {
        row(&mut h, &[k.to_string(), v.to_string()]);
    }
    end_table(&mut h);
    h.push_str("</details></section>");
    section(&mut h, 7);
    h.push_str("<p><a href='report.json'>Open machine-readable report</a> · Complete equations, register transfers, device checks and analysis metadata.</p>");
    for (id, _) in objects(&f["evidence"]["cores"]) {
        if id.parse::<u32>().is_ok() {
            write!(
                h,
                "<p><a href='core-{id}/report.html'>Core {id} report</a></p>"
            )?;
        }
    }
    write!(
        h,
        "<details><summary>Machine identity and verification evidence</summary><p>SHA-256 <code>{}</code></p>",
        esc(&label(&r["machine_sha256"]))
    )?;
    for (k, v) in [
        (
            "Mapping equivalence scope",
            &r["allocation"]["discrete_equivalence"],
        ),
        ("Startup", &r["historical_source_startup"]),
        ("Instrumented bench test", &r["instrumented_bench"]),
        (
            "Conditional snapped GPIO timing",
            &f["evidence"]["snapped_io_schedule"],
        ),
        ("Retirement and publication", &f["evidence"]["io_sequence"]),
        ("Machine boundary", &arch["machine_boundary"]),
    ] {
        if !v.is_null()
            && v.as_str() != Some("")
            && (k != "Mapping equivalence scope"
                || objects(&f["features"])
                    .filter(|(_, f)| f["kind"] == "counter")
                    .count()
                    > 1)
        {
            write!(h, "<h4>{k}</h4><pre>{}</pre>", data(v))?;
        }
    }
    h.push_str("</details>");
    if let Some(diag) = event_diagram(&arch["fsmd"], &r["allocation"]["event_pad_interface"]) {
        write!(
            h,
            "<details><summary>Qualified-event controller and datapath</summary>{diag}</details>"
        )?;
    }
    let net = &arch["functional_netlist"];
    if net["nodes"].is_object() {
        let ports = Ports::new(net);
        h.push_str("<details><summary>Detailed logical circuit · direct cell ports</summary>");
        let ids = objects(&net["nodes"])
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>();
        for chunk in ids.chunks(12) {
            write!(
                h,
                "<details><summary>{} … {}</summary>{}</details>",
                esc(chunk[0]),
                esc(chunk[chunk.len() - 1]),
                diagram(net, chunk, &ports, "Direct functional cell ports")
            )?;
        }
        h.push_str("</details>");
    }
    for (key, title) in [
        ("overview", "Recognized functions and external signals"),
        ("functional_blocks", "State and control dependencies"),
        ("logic", "Word equations and source ports"),
        ("block_groups", "Subcircuit inventory"),
    ] {
        requirements(&mut h, &arch[key], title)?;
    }
    // Partial peripheral allocations can also carry a numbered terminal map.
    let shown: BTreeSet<_> = rows(&sel["specialist_ics"])
        .filter_map(|c| c["configuration_index"].as_u64())
        .collect();
    for (i, c) in rows(&r["allocation"]["configurations"]).enumerate() {
        if !shown.contains(&(i as u64))
            && let Some(nets) = c["package_nets"].as_object().filter(|n| !n.is_empty())
        {
            write!(
                h,
                "<details data-configuration='{i}'><summary>{} · terminal assignment</summary>{}</details>",
                esc(&parts(c)),
                package_diagram(nets, &c["assignments"])
            )?;
        }
    }
    for (name, code) in objects(&r["implementation_models"]["files"]) {
        write!(
            h,
            "<details id='model-{}'><summary>{}</summary><pre>{}</pre></details>",
            esc(name),
            esc(name),
            esc(&label(code))
        )?;
    }
    if r["implementation_models"]["output"] == "sidecars" {
        let files = rows(&r["allocation"]["configurations"])
            .flat_map(|c| rows(&c["assignments"]))
            .filter_map(|a| a["program"].as_str())
            .map(super::pico::filename)
            .collect::<BTreeSet<_>>();
        for file in files {
            if dir.join(&file).is_file() {
                write!(h, "<p><a href='{}'>{}</a></p>", esc(&file), esc(&file))?;
            }
        }
    }
    write!(
        h,
        "</section></main><script>{}</script></body></html>",
        include_str!("report/page.js")
    )?;
    fs::write(dir.join("architecture.svg"), drawing)?;
    fs::write(dir.join("report.html"), h)?;
    Ok(())
}

// Publication helper for an archived analysis. Never re-run selection on snapshots.
pub(crate) fn redraw(path: &Path, name: &str) -> Result<()> {
    let mut r: Value = serde_json::from_slice(&fs::read(path)?)?;
    if r["schema"] != "bio2spec-allocation-v2" || !r["architecture"].is_object() {
        return Err("Expected an analyzed bio2spec report".into());
    }
    hardware::omit_placeholders(&mut r);
    hardware::prepare(&mut r)?;
    render(path.parent().unwrap_or(Path::new(".")), name, &r, None)?;
    // Keep the compact, trailing MCU appendix used by the archive refresh tool.
    let appendix = r
        .as_object_mut()
        .and_then(|fields| fields.remove("mcu_reassessment"));
    let mut archive = serde_json::to_string_pretty(&r)?;
    if let Some(assessment) = appendix {
        archive.truncate(archive.len() - "\n}".len());
        write!(archive, ",\n  \"mcu_reassessment\": {assessment}\n}}\n")?;
    }
    Ok(fs::write(path, archive)?)
}

pub(super) fn write(
    dir: &Path,
    input: &Path,
    mut r: Value,
    labels: Option<&crate::project::Labels>,
    inline: Option<&Path>,
) -> Result<String> {
    r["architecture"] = architecture::extract(&r["functions"]);
    if let Some(controller) = r["allocation"]
        .as_object_mut()
        .and_then(|o| o.remove("event_controller"))
    {
        r["architecture"]["fsmd"] = controller;
    }
    r["placements"] = architecture::placements(&r["allocation"]);
    r["semiconductor_selection"] = super::selection::evaluate(&r);
    if let Some(labels) = labels {
        let requirements = &r["semiconductor_selection"]["requirements"];
        let mask = rows(&requirements["input_pins"])
            .chain(rows(&requirements["output_pins"]))
            .filter_map(Value::as_u64)
            .fold(0u32, |mask, pin| mask | (1 << pin));
        let pins = labels.io(mask)?.into_iter().map(|(gpio, name)| {
            let user = labels.pins.contains_key(&format!("GPIO{gpio}"));
            json!({"gpio":gpio,"gpio_source":"machine","name":{"value":name,"source":if user {"user"} else {"default"}}})
        }).collect::<Vec<_>>();
        r["settings"] = json!({"project_name":{"value":labels.project_name(input)?,
            "source":if labels.name.is_some() {"user"} else {"default"}}, "pins":pins});
    }
    let configs = &r["allocation"]["configurations"];
    let mut programs = BTreeMap::<String, String>::new();
    for cfg in rows(configs) {
        for a in rows(&cfg["assignments"]) {
            if let Some(code) = a["program"].as_str() {
                programs.insert(super::pico::filename(code), code.into());
            }
        }
    }
    if let Some(root) = inline {
        // Only text models emitted by our allocators. Event-compiler scratch
        // and any external tooling trees are outside the public report schema.
        let mut folders = vec![root.to_path_buf()];
        for entry in fs::read_dir(root)? {
            let path = entry?.path();
            if path.is_dir()
                && path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("port-"))
            {
                folders.push(path);
            }
        }
        for folder in folders {
            for entry in fs::read_dir(folder)? {
                let p = entry?.path();
                if p.is_file()
                    && matches!(
                        p.extension().and_then(|s| s.to_str()),
                        Some("sv" | "c" | "h")
                    )
                {
                    let name = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                    programs.insert(name, fs::read_to_string(p)?);
                }
            }
        }
        r["implementation_models"] = json!({"output":"embedded","files":programs});
    } else {
        for (name, code) in programs {
            fs::write(dir.join(&name), code)?;
        }
        r["implementation_models"] = json!({"output":"sidecars"});
    }
    hardware::prepare(&mut r)?;
    fs::write(dir.join("report.json"), serde_json::to_string_pretty(&r)?)?;
    render(dir, &source_name(input), &r, Some(input))?;
    let selection = &r["semiconductor_selection"];
    let ic = &selection["specialist_ics"];
    let mcus = &selection["microcontrollers"];
    let whole = rows(ic)
        .filter(|c| c["coverage"] == "CONDITIONAL_WHOLE")
        .count();
    let conditional = rows(mcus).filter(|m| m["status"] == "CONDITIONAL").count();
    let designs = rows(mcus)
        .filter(|m| m["status"] == "DESIGN_CANDIDATE")
        .count();
    let substitutions = rows(&selection["functional_substitutions"])
        .filter(|p| {
            matches!(
                p["classification"].as_str(),
                Some("FULL_FUNCTION_MATCH" | "ASSISTED_MATCH" | "FUNCTIONAL_ALTERNATIVE")
            )
        })
        .count();
    let hardware = r
        .get("hardware_verification")
        .map(|record| format!(" {}", hardware_summary(record)))
        .unwrap_or_default();
    Ok(format!(
        "Function-level IC matches and alternatives: {substitutions}. Small IC options (conditional whole / partial): {whole}/{}. MCU products (conditional / design candidates): {conditional}/{designs}.{hardware}",
        rows(ic).count() - whole
    ))
}

#[cfg(test)]
mod presentation_tests {
    use super::*;

    #[test]
    fn partial_packages_do_not_supply_a_whole_circuit_minimum() {
        let r = json!({"semiconductor_selection":{"specialist_ics":[
            {"packages":1,"coverage":"PARTIAL"},{"packages":5,"coverage":"CONDITIONAL_WHOLE"}
        ]}});
        let mut output = String::new();
        sections::summary(&mut output, &r, "A&B <demo>").unwrap();
        assert!(output.contains("5 · conditional"));
        assert!(output.contains("A&amp;B &lt;demo&gt;"));
        let mut partial = r;
        partial["semiconductor_selection"]["specialist_ics"]
            .as_array_mut()
            .unwrap()
            .pop();
        output.clear();
        sections::summary(&mut output, &partial, "input.dis").unwrap();
        assert!(output.contains("No whole solution"));
    }

    #[test]
    fn diagram_quotes_signal_names_and_keeps_open_terminals_separate() {
        let nets = json!({"A&B":["U<1>.1","U<1>.4"]});
        let diagram = package_diagram(
            nets.as_object().unwrap(),
            &json!([
                {"unit":"U<1>","pins":{"1":"A&B","2":"NC","3":"NC","4":"A&B"}}
            ]),
        );
        assert_eq!(diagram.matches(">NC</text>").count(), 2);
        assert_eq!(diagram.matches(">A&amp;B</text>").count(), 2);
        assert!(diagram.contains("U&lt;1&gt;"));
    }
}
