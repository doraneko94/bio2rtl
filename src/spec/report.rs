use super::*;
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
        Value::Null => "unknown".into(),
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
fn dimensions(image: &str) -> Option<(usize, usize)> {
    let v = image.split_once("viewBox=")?.1;
    let end = v.chars().next()?;
    let values = v[1..]
        .split(end)
        .next()?
        .split_whitespace()
        .collect::<Vec<_>>();
    Some((values.get(2)?.parse().ok()?, values.get(3)?.parse().ok()?))
}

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
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1060 {y}\" width=\"1060\" height=\"{y}\" role=\"img\" font-family=\"system-ui,sans-serif\" fill=\"#222\"><title>{}</title><rect width=\"100%\" height=\"100%\" fill=\"white\"/><text x=\"12\" y=\"23\" font-size=\"17\" font-weight=\"bold\">{}</text><text x=\"12\" y=\"42\" font-size=\"12\">Source port</text><text x=\"370\" y=\"42\" font-size=\"12\">Circuit instance</text><text x=\"760\" y=\"42\" font-size=\"12\">Destination port</text>{svg}</svg>",
        esc(title),
        esc(title)
    )
}
// Place external pins and circuit instances once. Feedback uses a separate
// return track. For large graphs the port-neighborhood view remains readable.
fn connected_diagram(view: &Value) -> Option<String> {
    let nodes = view["nodes"].as_object()?;
    if nodes.is_empty() || nodes.len() > 26 {
        return None;
    }
    let edges: Vec<_> = rows(&view["connections"]).collect();
    let mut column = BTreeMap::new();
    let mut pending: BTreeSet<_> = nodes.keys().map(String::as_str).collect();
    let mut level = 0usize;
    while !pending.is_empty() {
        let mut ready: Vec<_> = pending
            .iter()
            .copied()
            .filter(|id| {
                !edges.iter().any(|e| {
                    e["to"] == *id
                        && e["from"] != *id
                        && pending.contains(e["from"].as_str().unwrap())
                })
            })
            .collect();
        if ready.is_empty() {
            ready.push(*pending.first()?);
        }
        for id in ready {
            pending.remove(id);
            column.insert(id, level);
        }
        level += 1;
    }
    let mut positions = BTreeMap::new();
    let mut row = vec![0usize; level];
    let mut base = 70;
    for (id, col) in &column {
        let y = 55 + 145 * row[*col];
        positions.insert(*id, (35 + 300 * col, y));
        row[*col] += 1;
        base = base.max(y + 126);
    }
    let (width, height) = (300 * level + 70, base + 25 + edges.len() * 7);
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {width} {height}' width='{width}' height='{height}' role='img' font-family='system-ui,sans-serif'><title>Functional circuit and directed signal nets</title><defs><marker id='wire-arrow' viewBox='0 0 8 8' refX='7' refY='4' markerWidth='6' markerHeight='6' orient='auto'><path d='M0 0L8 4L0 8' fill='#222'/></marker></defs><rect width='100%' height='100%' fill='white'/><text x='24' y='24' font-size='14'>Solid: data and outputs · Dashed: events and guards · Dotted: initialization</text>"
    );
    // A word sum and its carry are different ports even when both leave the same symbol.
    let mut ports = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    for edge in &edges {
        *ports
            .entry(edge["from"].as_str()?)
            .or_default()
            .entry(edge["output"].as_str().unwrap_or("Q"))
            .or_default() += 1;
    }
    let mut sinks = BTreeMap::<&str, usize>::new();
    for (i, e) in edges.iter().enumerate() {
        let (src, dst) = (e["from"].as_str()?, e["to"].as_str()?);
        let (x, y) = positions[src];
        let (end, ey) = positions[dst];
        let count = edges.iter().filter(|e| e["to"] == dst).count();
        let slot = sinks.entry(dst).or_default();
        let outputs = &ports[src];
        let port = e["output"].as_str().unwrap_or("Q");
        let output_slot = outputs.keys().position(|&v| v == port)?;
        let (x, y, ey) = (
            x + 198,
            y + 10 + 68 * (output_slot + 1) / (outputs.len() + 1),
            ey + 10 + 68 * (*slot + 1) / (count + 1),
        );
        if outputs[port] > 1 {
            write!(svg, "<circle cx='{}' cy='{y}' r='2' fill='#222'/>", x + 4).ok()?;
        }
        *slot += 1;
        let d = if x < end && end - x <= 300 {
            format!(
                "M{x} {y}H{}V{ey}H{end}",
                x + 15 + (i * 7 % 65).min((end - x) / 2)
            )
        } else {
            let track = base + 7 * i;
            format!("M{x} {y}h14V{track}H{}V{ey}H{end}", end - 14)
        };
        let (color, dash) = match e["role"].as_str()? {
            "data" | "output" | "old_state" | "prior_publication" | "gpio_input" => {
                ("#222", "none")
            }
            "initialization" | "sync_clear" => ("#222", "2 2"),
            _ => ("#222", "5 3"),
        };
        write!(svg,"<path class='signal' data-source='{}' data-target='{}' d='{d}' fill='none' stroke='{color}' stroke-dasharray='{dash}' marker-end='url(#wire-arrow)'><title>{}</title></path>", esc(src),esc(dst),wire_title(e)).ok()?;
    }
    for (id, (x, y)) in positions {
        let n = &nodes[id];
        let kind = label(&n["kind"]).replace('_', " ");
        let details = format!("{}b · {}", label(&n["width"]), params(n));
        write!(svg,"<g data-node='{}'><title>{} · {}</title><rect x='{x}' y='{y}' width='198' height='88' rx='1' fill='white' stroke='#555'/><text x='{}' y='{}' font-size='13'>{}</text><text x='{}' y='{}' font-weight='bold' font-size='15'>{}</text><text x='{}' y='{}' font-size='11'>{}</text></g>",esc(id),esc(&kind),esc(&details),x+9,y+19,esc(id),x+9,y+43,short(&kind,24),x+9,y+67,short(&details,31)).ok()?;
    }
    svg.push_str("</svg>");
    Some(svg)
}

fn package_diagram<'a>(nets: impl IntoIterator<Item = (&'a String, &'a Value)>) -> String {
    let mut body = String::new();
    let mut y = 28;
    for (net, pins) in nets {
        let names = rows(pins).map(label).collect::<Vec<_>>();
        if names.is_empty() {
            continue;
        }
        let last = y + 18 * (names.len() - 1);
        let _ = write!(
            body,
            "<text x='6' y='{y}'>{}</text><path d='M315 {}H375V{}' fill='none' stroke='#222'/>",
            esc(net),
            y - 4,
            last - 4
        );
        for pin in names {
            let _ = write!(
                body,
                "<path d='M375 {}h30' stroke='#222'/><text x='412' y='{y}'>{}</text>",
                y - 4,
                esc(&pin)
            );
            y += 18;
        }
        y += 8;
    }
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 775 {y}' width='775' height='{y}' font-size='12' font-family='monospace' role='img'><title>Package wiring by shared signal</title>{body}</svg>"
    )
}

fn focus(view: &Value) -> Vec<&str> {
    view["nodes"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, n)| {
            !matches!(
                n["kind"].as_str(),
                Some(
                    "GPIO"
                        | "event source"
                        | "update event"
                        | "initialized boundary"
                        | "sampled GPIO"
                        | "pad_data"
                        | "pad_enable"
                )
            )
        })
        .map(|(id, _)| id.as_str())
        .collect()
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
        write!(svg,"<g><title>{} enables [{}], data words [{}]; default holds Q</title><path d='M187 {y}h85 M470 {y}h108' fill='none' stroke='#222'/><text x='12' y='{y}'>g: {}</text><text x='314' y='{y}'>d: {}</text><text x='600' y='{y}'>{} [{}] · {kind}{publication}</text></g>",esc(id), all_en,all_d,if en.is_empty(){"hold"}else{&en},d,esc(id),state["width"]).ok()?;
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
            det["before"],
            det["input_bit"],
            det["after"],
            if qualifiers.is_empty() {
                String::new()
            } else {
                format!(" and {}", qualifiers.join(" and "))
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
            pad["bit"],
            pad["bit"],
            chips.join(" → "),
            esc(&label(&pad["sense"])),
            esc(&label(&pad["driver"]))
        )
        .ok()?;
    }
    svg.push_str("</g></svg>");
    Some(svg)
}

pub(super) fn write(dir: &Path, mut r: Value, inline: Option<&Path>) -> Result<String> {
    r["architecture"] = architecture::extract(&r["functions"]);
    if let Some(controller) = r["allocation"]
        .as_object_mut()
        .and_then(|o| o.remove("event_controller"))
    {
        r["architecture"]["fsmd"] = controller;
    }
    r["placements"] = architecture::placements(&r["allocation"]);
    r["semiconductor_selection"] = super::selection::evaluate(&r);
    let a = &r["architecture"];
    let over = &a["overview"];
    let block = &a["functional_blocks"];
    let view = &a[a["default_view"].as_str().unwrap()];
    let ids = focus(view);
    let ports = Ports::new(view);
    let mut html = format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>BIO functional architecture</title><style>{}</style><main><h1>BIO functional architecture</h1><p>{} bytes · Machine SHA-256 <code>{}</code></p>",
        include_str!("../deploy/report.css"),
        r["bio_image_bytes"],
        esc(&label(&r["machine_sha256"]))
    );
    for (id, f) in r["functions"]["features"].as_object().into_iter().flatten() {
        write!(
            html,
            "<p><b>{}</b> · {} · {} bits</p>",
            esc(id),
            esc(&label(&f["kind"]).replace('_', " ")),
            esc(&label(&f["width"]))
        )?;
        if let Some(stages) = f["evidence"]["stages"].as_array() {
            write!(html, "<ol>")?;
            for stage in stages {
                write!(html, "<li>{}</li>", esc(&label(stage)))?;
            }
            html.push_str("</ol>");
        }
    }
    html.push_str("<h2>Functional architecture</h2>");
    let connected = connected_diagram(&r["functions"]["evidence"]["connected_stages"])
        .or_else(|| connected_diagram(view));
    let show_whole = connected.is_some() || ids.len() <= 16;
    let drawing =
        connected.unwrap_or_else(|| diagram(view, &ids, &ports, "Functional signal connections"));
    if let Some(rel) = r["functions"]["evidence"].get("event_relation") {
        write!(
            html,
            "<details><summary>Qualified-event transitions</summary><p>{} event classes, {} state words, {} guarded writes. Unwritten words hold their previous value. The JSON report includes each guard and update expression.</p><pre>{}</pre></details>",
            rows(&rel["classes"]).count(),
            rows(&rel["state"]).count(),
            rows(&rel["updates"]).count(),
            data(&rel["detectors"])
        )?;
    }
    if let Some(reason) = a["fsmd"]["reason"].as_str() {
        write!(
            html,
            "<p>Controller reconstruction is unsupported. {}</p>",
            esc(reason)
        )?;
    }
    let mut drawing = drawing;
    if let Some(svg) = event_diagram(&a["fsmd"], &r["allocation"]["event_pad_interface"]) {
        html.push_str("<p>Guard IDs address the shared decision graph. Data IDs address word operations on old state. Simultaneous transfers commit together.</p><details><summary>Controller equations, data ports and pad drivers</summary><pre>");
        html.push_str(&data(&a["fsmd"]));
        html.push_str(&data(&r["allocation"]["event_pad_interface"]));
        html.push_str("</pre></details>");
        // Stack the two independently scalable views in the standalone SVG.
        if let (Some((w, h)), Some((sw, sh))) = (dimensions(&drawing), dimensions(&svg)) {
            let stacked = svg.replacen("<svg ", &format!("<svg y='{h}' "), 1);
            drawing = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{height}' viewBox='0 0 {width} {height}'><title>Functional circuit and qualified-event transfers</title>{drawing}{stacked}</svg>",
                width = w.max(sw),
                height = h + sh
            );
        }
    }
    let functional_drawing = drawing.clone();
    let screen = &r["semiconductor_selection"];
    if let Some((width, height)) = dimensions(&drawing) {
        let mut lines = vec![format!(
            "{} known GPIOs · {} internal variable bits · startup {}",
            screen["requirements"]["known_gpio_count"],
            label(&screen["requirements"]["internal_state_bits"]),
            label(&screen["startup"])
        )];
        for design in
            rows(&screen["specialist_ics"]).filter(|d| d["coverage"] == "CONDITIONAL_WHOLE")
        {
            let Some(devices) = design["devices"].as_object() else {
                continue;
            };
            let bom = devices
                .iter()
                .map(|(part, count)| format!("{part} × {count}"))
                .collect::<Vec<_>>()
                .join(" + ");
            lines.push(format!("{bom} · conditional whole assembly"));
            if let Some(class) = design["phase_control"]["class"].as_str() {
                lines.push(format!(
                    "Phase source: {class} · {}",
                    label(&design["method"])
                ));
            }
            for condition in rows(&design["operating_conditions"]).filter_map(Value::as_str) {
                let mut line = String::new();
                for word in condition.split_whitespace() {
                    if line.len() + word.len() > 94 {
                        lines.push(std::mem::take(&mut line));
                    }
                    if !line.is_empty() {
                        line.push(' ');
                    }
                    line.push_str(word);
                }
                lines.push(line);
            }
            let Some(index) = design["configuration_index"].as_u64() else {
                continue;
            };
            for component in rows(&r["allocation"]["configurations"][index as usize]["assignments"])
            {
                let Some(wires) = component["pins"].as_object() else {
                    continue;
                };
                let unit = label(&component["unit"]);
                let mut pins: Vec<_> = wires
                    .iter()
                    .filter_map(|(pin, net)| Some((pin.parse::<u32>().ok()?, net.as_str()?)))
                    .collect();
                pins.sort_unstable_by_key(|&(pin, _)| pin);
                for group in pins.chunks(6) {
                    let nets = group
                        .iter()
                        .map(|(pin, net)| format!("{pin}={net}"))
                        .collect::<Vec<_>>()
                        .join("  ");
                    lines.push(format!("{unit}   {nets}"));
                }
            }
        }
        for p in rows(&screen["functional_substitutions"]) {
            let name = p["devices"]
                .as_array()
                .map(|parts| parts.iter().map(label).collect::<Vec<_>>().join(" + "))
                .unwrap_or_else(|| label(&p["part"]));
            lines.push(format!(
                "{name} · {} package(s) · {}",
                p["packages"],
                label(&p["classification"])
            ));
        }
        for check in rows(&screen["direct_product_checks"]) {
            let differences = rows(&check["compared"])
                .filter(|p| p["equal"] == false)
                .filter_map(|p| p["parameter"].as_str())
                .collect::<Vec<_>>();
            if !differences.is_empty() {
                lines.push(format!(
                    "{} · differing properties: {}",
                    label(&check["part"]),
                    differences.join(", ")
                ));
            }
        }
        let mcus = rows(&screen["microcontrollers"])
            .filter(|m| m["status"] == "CONDITIONAL" || m["status"] == "DESIGN_CANDIDATE")
            .map(|m| format!("{} ({})", label(&m["part"]), label(&m["status"])))
            .collect::<Vec<_>>();
        lines.extend(mcus.chunks(2).map(|chunk| chunk.join(" · ")));
        for m in rows(&screen["microcontrollers"]).filter(|m| m["status"] != "INSUFFICIENT") {
            if let Some(route) = rows(&m["attempts"]).find(|a| {
                a["execution"] == "PERIPHERAL_AND_CPU"
                    && (a["conditional"] == true || a["design_candidate"] == true)
            }) {
                lines.push(format!(
                    "{} · {} · conditional peripheral/CPU design",
                    label(&m["part"]),
                    label(&route["method"])
                ));
            }
        }
        if r["functions"]["evidence"]["snapped_io_schedule"].is_object() {
            lines.push("Conditional snapped I/O: acquire at T - 2 ACLK; publish DATA and OE at the following snap.".into());
        }
        lines.push(
            "See report.html for host changes, reset, throughput and electrical conditions.".into(),
        );
        let footer = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                format!(
                    "<text x='12' y='{}' font-family='sans-serif' font-size='13'>{}</text>",
                    height + 24 + i * 21,
                    esc(line)
                )
            })
            .collect::<String>();
        drawing = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {} {}'><title>Functional architecture and semiconductor candidates</title>{drawing}{footer}</svg>",
            width.max(850),
            height + lines.len() * 21 + 18
        );
    }
    fs::write(dir.join("architecture.svg"), &drawing)?;
    write!(
        html,
        "<p>{} · <a href='architecture.svg'>Standalone SVG</a>. Repeated IDs identify shared circuits. Dashed lines carry control, events or initialization. The update clock belongs to the indicated domain.</p>",
        esc(&label(&a["semantic_model"]))
    )?;
    if show_whole {
        write!(
            html,
            "<div class='functional-figure'>{functional_drawing}</div>"
        )?;
    } else {
        for chunk in ids.chunks(12) {
            write!(
                html,
                "<details><summary>{} … {}</summary>{}</details>",
                esc(chunk[0]),
                esc(chunk[chunk.len() - 1]),
                diagram(view, chunk, &ports, "Function group")
            )?;
        }
    }
    let mut detail = String::new();
    if let Some(net) = a.get("functional_netlist").filter(|v| v.is_object()) {
        detail.push_str("<details><summary>Executable functional circuit · direct port connections</summary><p>The overview can omit intermediate operators. This circuit connects library equations and residual operators to the simultaneous register bank and GPIO publication ports.</p>");
        let ports = Ports::new(net);
        let ids = net["nodes"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>();
        if let Some(svg) = connected_diagram(net) {
            detail.push_str(&svg)
        } else {
            for chunk in ids.chunks(12) {
                detail.push_str(&diagram(net, chunk, &ports, "Direct functional cell ports"));
            }
        }
        detail.push_str("</details>");
    }
    for (id, expansion) in a["event_expansions"].as_object().into_iter().flatten() {
        if let Some(svg) = connected_diagram(expansion) {
            write!(
                detail,
                "<details><summary>Expand {} · event recurrence</summary>{svg}</details>",
                esc(id)
            )?;
        }
    }
    if !block.is_null() && !std::ptr::eq(view, block) {
        let bp = Ports::new(block);
        for chunk in focus(block).chunks(12) {
            write!(
                detail,
                "<details><summary>Expand state and control · {} … {}</summary>{}</details>",
                esc(chunk[0]),
                esc(chunk[chunk.len() - 1]),
                diagram(block, chunk, &bp, "State and control dependencies")
            )?;
        }
    }
    write!(
        detail,
        "<h2>Functional requirements</h2><p>Each ID identifies one instance in its view. Counts at different levels overlap. Circuit timebase and publication order:</p><pre>{}</pre>",
        data(&a["sample_contract"])
    )?;
    let reductions = &r["functions"]["evidence"]["word_transfer"]["proved_width_reductions"];
    if reductions.as_array().is_some_and(|a| !a.is_empty()) {
        detail.push_str("<h3>Inductive storage bounds</h3><table><tr><th>State word</th><th>Original possible bits</th><th>Certified range</th><th>Storage width</th></tr>");
        for row in rows(reductions) {
            let width = |v: &Value| 64 - v.as_u64().unwrap_or(0).leading_zeros();
            write!(
                detail,
                "<tr><td>x{}</td><td>{}</td><td>{}–{}</td><td>{} bits</td></tr>",
                row["word"],
                width(&row["before_possible"]),
                row["minimum"],
                row["maximum"],
                width(&row["possible"])
            )?;
        }
        detail.push_str("</table>");
    }
    if a["machine_boundary"]["retirement_events"].is_object() {
        write!(
            detail,
            "<details><summary>Instruction retirement and pad publication</summary><pre>{}</pre></details>",
            data(&a["machine_boundary"]["retirement_events"])
        )?;
    }
    requirements(&mut detail, &a["block_groups"], "Grouped block inventory")?;
    requirements(
        &mut detail,
        over,
        "Recognized functions and external signals",
    )?;
    requirements(&mut detail, block, "Functional blocks")?;
    detail.push_str("<details><summary>Detailed word operations and state feedback</summary>");
    requirements(
        &mut detail,
        &a["logic"],
        "Logic, operands and state feedback",
    )?;
    detail.push_str("</details>");
    write!(
        detail,
        "<details><summary>Subgraph membership and alternatives</summary><pre>{}\n{}</pre></details>",
        data(&a["groups"]),
        data(&a["feature_state_members"])
    )?;
    let selection = &r["semiconductor_selection"];
    let req = &selection["requirements"];
    write!(
        html,
        "<h2>Resource requirements</h2><p>{} known GPIOs · {} internal state bits · {} bytes of BIO machine code.</p><details><summary>State storage, processing width, port direction and operations</summary><pre>{}</pre></details>",
        req["known_gpio_count"],
        label(&req["internal_state_bits"]),
        req["bio_image_bytes"],
        data(req)
    )?;
    if let Some(sequence) = r["functions"]["evidence"]
        .get("io_sequence")
        .filter(|s| s.is_object())
    {
        write!(
            html,
            "<details><summary>Retired input, state and pad-bank updates</summary><pre>{}</pre></details>",
            data(sequence)
        )?;
    }
    let wait = &r["functions"]["evidence"]["wait_paths"];
    if wait["liveness"] == "UNKNOWN" {
        let pcs = [
            "implicit_sites_before_first_read",
            "implicit_sites_on_recurrence",
        ]
        .into_iter()
        .flat_map(|key| rows(&wait[key]))
        .filter_map(|v| v["pc"].as_u64())
        .map(|pc| format!("0x{pc:x}"))
        .collect::<BTreeSet<_>>();
        if !pcs.is_empty() {
            write!(
                html,
                "<p>Implicit Quantum operand at PC {}. Progress to the next GPIO read is unresolved. The partial circuit describes a retired read when reached.</p>",
                pcs.into_iter().collect::<Vec<_>>().join(", ")
            )?;
        }
    }
    html.push_str("<h2>Specialist IC candidates</h2><table><tr><th>Parts</th><th>Packages</th><th>Coverage</th><th>Implementation</th></tr>");
    for item in rows(&selection["specialist_ics"]) {
        write!(
            html,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&parts(item)),
            item["packages"],
            esc(&format!(
                "{} · {}",
                label(&item["classification"]),
                label(&item["coverage"])
            )),
            esc(&label(&item["method"]))
        )?;
    }
    html.push_str("</table>");
    for item in rows(&selection["specialist_ics"]).filter(|i| i["operating_conditions"].is_array())
    {
        write!(
            html,
            "<details><summary>{} · operating conditions</summary><ul>",
            esc(&parts(item))
        )?;
        for condition in rows(&item["operating_conditions"]).filter_map(Value::as_str) {
            write!(html, "<li>{}</li>", esc(condition))?;
        }
        html.push_str("</ul>");
        if item["phase_control"].is_object() {
            write!(html, "<pre>{}</pre>", data(&item["phase_control"]))?;
            let config = &r["allocation"]["configurations"]
                [item["configuration_index"].as_u64().unwrap() as usize];
            write!(html, "<pre>{}</pre>", data(&config["external_components"]))?;
        }
        html.push_str("</details>");
    }
    for item in rows(&selection["functional_substitutions"]) {
        write!(
            html,
            "<details><summary>{} · {} · {} package(s)</summary><pre>{}</pre></details>",
            esc(&label(&item["part"])),
            esc(&label(&item["classification"])),
            item["packages"],
            data(item)
        )?;
    }
    for item in rows(&selection["direct_product_checks"]) {
        write!(
            html,
            "<details><summary>{} · {}</summary><pre>{}</pre></details>",
            esc(&label(&item["part"])),
            esc(&label(&item["status"])),
            data(&item["compared"])
        )?;
    }
    html.push_str("<h2>MCU specification comparison</h2><table><tr><th>Product</th><th>Architecture / SRAM / internal flash (bytes)</th><th>Assessment</th><th>CPU and peripherals</th><th>Estimated sample ceiling</th></tr>");
    for m in rows(&selection["microcontrollers"]) {
        let spec = &m["specifications"];
        let preferred = m["preferred"].as_u64().map(|i| &m["attempts"][i as usize]);
        write!(
            html,
            "<tr><td>{}</td><td>{} / {} / {}</td><td>{}</td><td>{}<br>{}<details><summary>Resource and timing checks</summary><pre>{}</pre></details></td><td>{}</td></tr>",
            esc(&label(&m["part"])),
            esc(&label(&spec["architecture"])),
            spec["sram_bytes"],
            spec["internal_flash_bytes"],
            esc(&label(&m["status"])),
            esc(preferred.map_or_else(
                || m["reason"]
                    .as_str()
                    .unwrap_or("See outstanding requirements"),
                |v| v["method"].as_str().unwrap_or("")
            )),
            esc(preferred.and_then(|v| v["cpu_role"].as_str()).unwrap_or("")),
            data(m),
            preferred
                .and_then(|p| p["sample_ceiling_hz"].as_u64())
                .map_or_else(|| "Unknown".into(), |v| format!("{v} Hz"))
        )?;
    }
    html.push_str("</table>");
    for m in rows(&selection["microcontrollers"]) {
        for a in rows(&m["attempts"]) {
            if let (Some(live), Some(reserved)) = (
                a["word_schedule_peak_temp_bytes"].as_u64(),
                a["ram_reservation_bytes"].as_u64(),
            ) {
                write!(
                    html,
                    "<p><strong>{}</strong> · {} bytes of simultaneously live word temporaries. The evaluated worker reserves {} bytes of RAM and budgets {} bytes for instructions. Stack and interrupt storage remain open.</p>",
                    esc(&label(&m["part"])),
                    live,
                    reserved,
                    label(&a["worker_code_reservation_bytes"])
                )?;
            }
            if a["execution"] == "PERIPHERAL_AND_CPU"
                && (a["design_candidate"] == true || a["conditional"] == true)
                && m["status"] != "INSUFFICIENT"
            {
                let cost = a["budget"]["service_cycles"]
                    .as_u64()
                    .or_else(|| a["partition_budget"]["estimated_period_cycles"].as_u64());
                write!(
                    html,
                    "<details><summary>{} · {}</summary><p>{}. {}</p><p>{}</p><pre>{}</pre></details>",
                    esc(&label(&m["part"])),
                    esc(&label(&a["method"])),
                    esc(&label(&a["cpu_role"])),
                    esc(&label(&a["reason"])),
                    cost.map_or("CPU service cost unmeasured".to_string(), |n| format!(
                        "Estimated CPU service: {n} clocks per sample"
                    )),
                    data(a)
                )?;
            }
            let byte = &a["byte_service_estimate"];
            if let Some(cycles) = byte["body_cycles"].as_u64() {
                write!(
                    html,
                    "<p><strong>{}</strong> · I²C byte service estimate, {} body cycles at {} Hz. {}</p>",
                    esc(&label(&m["part"])),
                    cycles,
                    label(&byte["clock_hz"]),
                    esc(&label(&byte["scope"]))
                )?;
            }
        }
    }
    write!(
        html,
        "<h2>FPGA and ASIC implementation</h2><pre>{}</pre>",
        data(&selection["fpga_asic"])
    )?;
    let configs = &r["allocation"]["configurations"];
    for (key, title) in [
        ("discrete", "Discrete IC mapping"),
        ("microcontrollers", "Compatible microcontrollers"),
    ] {
        write!(
            html,
            "<h2>{title}</h2><p>{}</p>",
            esc(&label(&r["placements"]["order"]))
        )?;
        let solutions = rows(&r["placements"][key]).collect::<Vec<_>>();
        if solutions.is_empty() {
            html.push_str("<p>No modeled placement. See the required circuits and unresolved behavior above.</p>");
        }
        let mut drawn = BTreeSet::new();
        for entry in solutions {
            let c = &configs[entry["configuration"].as_u64().unwrap() as usize];
            let name = parts(c);
            let method = c["implementation"]
                .as_str()
                .unwrap_or("Functional channels");
            write!(
                html,
                "<details><summary>{} · {} · {}</summary><pre>{}</pre>",
                esc(&name),
                esc(method),
                esc(&label(&entry["scope"])),
                data(&c["assignments"])
            )?;
            if let Some(ports) = c.get("event_predicate_ports") {
                write!(
                    html,
                    "<details><summary>Old state inputs and event guard outputs</summary><pre>{}</pre></details>",
                    data(ports)
                )?;
            }
            if key == "microcontrollers" {
                write!(
                    html,
                    "<details><summary>Installed MCU resources</summary><pre>{}</pre></details>",
                    data(&entry["silicon"])
                )?;
            }
            if let Some(nets) = c["package_nets"].as_object().filter(|x| !x.is_empty()) {
                if drawn.insert(method) {
                    if nets.len() <= 160 {
                        write!(
                            html,
                            "<details><summary>Physical wiring diagram</summary>{}</details>",
                            package_diagram(nets)
                        )?;
                    } else {
                        for chunk in nets.iter().collect::<Vec<_>>().chunks(64) {
                            write!(
                                html,
                                "<details><summary>Package signals {} … {}</summary>{}</details>",
                                esc(chunk[0].0),
                                esc(chunk.last().unwrap().0),
                                package_diagram(chunk.iter().copied())
                            )?;
                        }
                    }
                }
                html.push_str("<details><summary>Package connections · shared net and physical terminals</summary><table><tr><th>Signal</th><th>Connected pins</th></tr>");
                for (net, pins) in nets {
                    write!(
                        html,
                        "<tr><td>{}</td><td>{}</td></tr>",
                        esc(net),
                        esc(&rows(pins).map(label).collect::<Vec<_>>().join(" ─ "))
                    )?;
                }
                html.push_str("</table></details>");
            }
            write!(
                html,
                "<details><summary>Resources, timing, external parts and uncovered requirements</summary><pre>{}</pre></details></details>",
                data(c)
            )?;
        }
    }
    html.push_str("<h3>Operating frequency bands</h3><p>Eligible placements must also satisfy the discrete timer setting, phase and pin conditions.</p>");
    let selection = &r["allocation"]["frequency_selection"];
    let choices = &r["allocation"]["prototype_choices"];
    for b in rows(&selection["bands"]) {
        let targets = rows(&b["objectives"]["eligible"])
            .filter_map(Value::as_u64)
            .map(|i| parts(&choices[i as usize]))
            .collect::<BTreeSet<_>>();
        writeln!(
            html,
            "<p>{}–{} samples/s · {}</p>",
            b["sample_hz_min"],
            b["sample_hz_max"]
                .as_u64()
                .map_or("∞".into(), |v| v.to_string()),
            if targets.is_empty() {
                "No modeled operating point".into()
            } else {
                esc(&targets.into_iter().collect::<Vec<_>>().join(" / "))
            }
        )?;
    }
    write!(
        html,
        "<details><summary>Exact settings and model conditions</summary><pre>{}</pre></details><h2>Timing and verification</h2>",
        data(selection)
    )?;
    for (k, v) in [
        (
            "Conditional snapped GPIO timing",
            &r["functions"]["evidence"]["snapped_io_schedule"],
        ),
        ("Machine observation boundary", &a["machine_boundary"]),
        (
            "Mapping equivalence scope",
            &r["allocation"]["discrete_equivalence"],
        ),
        ("Source and startup", &r["source_assessment"]),
        (
            "Recorded startup discrepancy",
            &r["historical_source_startup"],
        ),
        ("Unresolved behavior", &r["functions"]["residual"]),
        (
            "Direct part comparisons",
            &r["allocation"]["direct_comparisons"],
        ),
        ("Instrumented observations", &r["instrumented_bench"]),
        ("Physical test", &r["physical_test"]),
    ] {
        if !v.is_null() {
            write!(html, "<h3>{k}</h3><pre>{}</pre>", data(v))?;
        }
    }
    for (id, _) in r["functions"]["evidence"]["cores"]
        .as_object()
        .into_iter()
        .flatten()
    {
        write!(
            html,
            "<p><a href='core-{}/report.html'>Core {}</a></p>",
            esc(id),
            esc(id)
        )?;
    }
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
        for (name, code) in &programs {
            write!(
                html,
                "<details id='model-{}'><summary>{}</summary><pre>{}</pre></details>",
                esc(name),
                esc(name),
                esc(code)
            )?;
        }
        r["implementation_models"] = json!({"output":"embedded","files":programs});
    } else {
        for (name, code) in programs {
            fs::write(dir.join(&name), code)?;
            write!(html, "<p><a href='{name}'>{name}</a></p>")?;
        }
        r["implementation_models"] = json!({"output":"sidecars"});
    }
    let serialized = serde_json::to_string_pretty(&r)?;
    html.push_str("<h2>Detailed functional analysis</h2>");
    html.push_str(&detail);
    html.push_str("</main></html>");
    fs::write(dir.join("report.json"), serialized)?;
    fs::write(dir.join("report.html"), html)?;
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
    Ok(format!(
        "Function-level IC matches and alternatives: {substitutions}. Small IC options (conditional whole / partial): {whole}/{}. MCU products (conditional / design candidates): {conditional}/{designs}.",
        rows(ic).count() - whole
    ))
}
