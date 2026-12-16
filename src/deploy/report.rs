//! Compact device comparison followed by optional evidence from the same JSON report.
use super::*;
use std::fmt::Write;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn value(v: &Value) -> String {
    match v {
        Value::Null => "Unknown".into(),
        Value::String(s) => escape(s),
        _ => escape(&v.to_string()),
    }
}

const COLUMNS: &[(&str, &str)] = &[
    ("Signal pins", "Signal pins"),
    ("Direction-controlled GPIO", "Direction-controlled GPIO"),
    ("Bus rate", "Bus rate"),
    ("End-to-end response", "Response time"),
    ("divide_by", "Divide ratio"),
    ("address_7bit", "I²C address"),
];

fn compact_value(metric: &str, v: &Value) -> String {
    if v.is_null() {
        return "Unknown".into();
    }
    if let Some(values) = v.as_array() {
        if values.is_empty() {
            return "None".into();
        }
        let first = compact_value(metric, &values[0]);
        let last = compact_value(metric, values.last().unwrap());
        if metric == "I/O supply"
            || (metric == "address_7bit"
                && values.windows(2).all(|p| {
                    p[0].as_u64()
                        .and_then(|n| n.checked_add(1))
                        .is_some_and(|n| p[1].as_u64() == Some(n))
                }))
        {
            return if first == last {
                first
            } else {
                format!("{first}–{last}")
            };
        }
        return values
            .iter()
            .map(|v| compact_value(metric, v))
            .collect::<Vec<_>>()
            .join(", ");
    }
    if (metric == "address_7bit" || metric.ends_with("_register"))
        && let Some(n) = v.as_u64()
    {
        return format!("0x{n:02X}");
    }
    value(v)
}

fn verdict(candidate: &Value) -> (&'static str, &'static str) {
    match candidate["screening"].as_str() {
        Some("QUALIFIED") => ("ok", "Qualified"),
        Some("CANDIDATE") => ("ok", "Candidate"),
        Some("EXCLUDED") => ("no", "Excluded"),
        _ => ("unknown", "Needs data"),
    }
}

fn reason(c: &Value, checks: &[Value]) -> String {
    if let Some(check) = checks
        .iter()
        .find(|r| r["result"] == "CONFLICT" || r["result"] == "MISSED_BY_THIS_ROUTE")
    {
        let metric = check["metric"].as_str().unwrap_or("");
        let label = COLUMNS
            .iter()
            .find(|(key, _)| *key == metric)
            .map(|v| v.1)
            .unwrap_or(match metric {
                "BIO instruction RAM" => "Instruction RAM",
                "active_edge" => "Clock edge",
                _ => metric,
            });
        let required = compact_value(metric, &check["required_or_used"]);
        let capacity = compact_value(metric, &check["capability"]);
        let unit = check["unit"].as_str().filter(|s| !s.is_empty());
        let suffix = unit.map_or_else(String::new, |s| format!(" {}", escape(s)));
        return format!(
            "{}: requires {required}{suffix}, device supports {capacity}{suffix}",
            escape(label)
        );
    }
    if c["status"] == "CONFIRMED" {
        return "Board and pins qualified for this contract".into();
    }
    if c["hardware_observation"]["functional_result"] == "FAIL" {
        return "Board test failed".into();
    }
    if c["status"] == "UNDETERMINED" {
        if matches!(c["class"].as_str(), Some("MCU" | "MCU-PIO")) {
            return "Firmware / PIO and worst-case timing unverified".into();
        }
        if c["class"] == "fixed-function"
            && !checks.iter().any(|r| r["metric"] == "Observed interface")
        {
            return "Behavior uncharacterized".into();
        }
        return "Device or test data missing".into();
    }
    if checks
        .iter()
        .any(|x| x["metric"] == "End-to-end response" && x["result"] == "UNKNOWN")
    {
        return "Response time unmeasured".into();
    }
    if c["screening"] == "NEEDS_DATA"
        && let Some(check) = checks
            .iter()
            .filter(|r| r["result"] == "UNKNOWN")
            .min_by_key(|r| r["metric"] == "I/O supply")
    {
        let key = text(&check["metric"]).unwrap_or("");
        if key == "I/O supply" {
            return "Device I/O voltage range unknown".into();
        }
        let label = COLUMNS.iter().find(|m| m.0 == key).map_or(key, |m| m.1);
        return format!("{} unspecified", escape(label));
    }
    if c["hardware_observation"]["functional_result"] == "PASS" {
        return "Function tested on board; pin limits unmeasured".into();
    }
    match c["class"].as_str() {
        Some("fixed-function") => format!(
            "Matches observed interface {}",
            value(&c["behavior_family"])
        ),
        Some("MCU" | "MCU-PIO") => "Implement firmware and verify latency".into(),
        Some("BIO") => {
            if let Some(r) = checks
                .iter()
                .find(|c| c["metric"] == "BIO instruction RAM" && c["result"] == "WITHIN_LIMIT")
            {
                format!(
                    "Instruction RAM {} / {} B; verify pin timing",
                    r["required_or_used"], r["capability"]
                )
            } else {
                "Runs BIO code; verify pin timing".into()
            }
        }
        Some("FPGA") if c["implementation_stage"] == "PLACED_ROUTED" => {
            "Routed; verify board conditions".into()
        }
        Some("FPGA") => "Implement on target device".into(),
        Some("ASIC process") => {
            let count = checks
                .iter()
                .find(|c| c["metric"] == "Mapped core cells")
                .and_then(|c| c["required_or_used"].as_u64());
            count.map_or_else(
                || "Requires ASIC design and fabrication".into(),
                |n| format!("{n} core cells; fabrication and testing required"),
            )
        }
        _ => "Verify implementation conditions".into(),
    }
}

fn checks_table(c: &Value, checks: &[Value]) -> Result<String> {
    let mut rows = format!(
        "<li><details><summary>{} · {}</summary><table><tr><th>Criterion</th><th>Required or used</th><th>Rule</th><th>Candidate value</th><th>Result</th></tr>",
        escape(text(&c["part"])?),
        value(&c["status"])
    );
    for check in checks {
        if check["unit"] == "sites" && check["required_or_used"] == 0 {
            continue;
        }
        let unit = escape(text(&check["unit"])?);
        write!(
            rows,
            "<tr><th>{}</th><td>{} {unit}</td><td>{}</td><td>{} {unit}</td><td>{}</td></tr>",
            value(&check["metric"]),
            value(&check["required_or_used"]),
            value(&check["rule"]),
            value(&check["capability"]),
            value(&check["result"])
        )?;
    }
    write!(
        rows,
        "</table><p>{}</p></details></li>",
        value(&c["interface_fit"]["action"])
    )?;
    Ok(rows)
}

pub(super) fn html(out: &Path, r: &Value) -> Result<()> {
    let candidates = list(&r["candidates"])?;
    let spec = &r["specification"];
    let project = escape(text(&r["project"])?);
    let mut page = format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{project} · bio2spec</title><style>{}</style><main><header><span>bio2spec</span><h1>Chip replacement assessment (experimental)</h1><p>{project}</p></header>"#,
        include_str!("report.css")
    );
    let product = &r["product_requirements"]["value"];
    let dffs = spec["tr1um"]["value"]["core"]["by_type"]["DFFR"]
        .as_u64()
        .unwrap_or(0);
    write!(page, "<section class=design><h2>Design analysis</h2><dl>")?;
    for (label, val) in [
        ("Inputs", &spec["input_count"]),
        ("Outputs", &spec["output_count"]),
        ("Bidirectional", &spec["bidirectional_count"]),
    ] {
        write!(
            page,
            "<div><dt>{label}</dt><dd>{} <small>pins</small></dd></div>",
            value(val)
        )?;
    }
    if let Some(bytes) = spec["firmware_bytes"]["value"].as_u64() {
        write!(
            page,
            "<div><dt>Program size</dt><dd>{bytes} <small>B</small></dd></div>"
        )?;
    }
    write!(
        page,
        "<div><dt>TR-1um storage</dt><dd>{dffs} <small>FF</small></dd></div></dl></section>"
    )?;
    let behavior = &spec["observed_behavior"];
    let function = behavior["family"]
        .as_str()
        .map(escape)
        .unwrap_or_else(|| "Uncharacterized".into());
    write!(
        page,
        "<details class=contract><summary>Observed BIO behavior: <b>{function}</b>"
    )?;
    if let Some(mv) = product["io_mv"].as_u64() {
        write!(page, " · I/O rail: {} V", mv as f64 / 1000.0)?;
    }
    page.push_str("</summary><dl>");
    if let Some(method) = behavior["method"].as_str() {
        write!(
            page,
            "<div><dt>Method</dt><dd>{}</dd></div><div><dt>Scope</dt><dd>{}</dd></div>",
            escape(method),
            value(&behavior["scope"])
        )?;
    }
    if let Some(file) = r["product_requirements"]["file"].as_str() {
        write!(
            page,
            "<div><dt>Requirements file</dt><dd>{}</dd></div>",
            escape(file)
        )?;
    }
    if let Some(props) = behavior["properties"].as_object() {
        for (k, v) in props {
            write!(
                page,
                "<div><dt>{}</dt><dd>{}</dd></div>",
                escape(k),
                compact_value(k, v)
            )?;
        }
    }
    write!(
        page,
        "<div><dt>Independent RTL waveform check</dt><dd>{}</dd></div></dl></details>",
        value(&r["portable_event_equivalence"]["status"])
    )?;
    let columns: Vec<_> = COLUMNS
        .iter()
        .filter_map(|(metric, label)| {
            let row = candidates
                .iter()
                .filter_map(|c| c["comparisons"].as_array())
                .flatten()
                .find(|r| r["metric"] == *metric)?;
            Some((*metric, *label, row))
        })
        .collect();
    write!(
        page,
        "<h2>Device comparison <small>({})</small></h2><div class=scroll><table id=candidates><thead><tr><th scope=col>Device</th><th scope=col>Decision</th>",
        candidates.len()
    )?;
    for (metric, label, row) in &columns {
        let requirement = if *metric == "End-to-end response" {
            "Deadline"
        } else {
            "Required"
        };
        write!(
            page,
            "<th scope=col>{label}<small>{requirement} {} {}</small></th>",
            compact_value(metric, &row["required_or_used"]),
            value(&row["unit"])
        )?;
    }
    page.push_str("<th scope=col>Reason</th></tr></thead><tbody>");
    let mut sorted: Vec<_> = candidates.iter().collect();
    sorted.sort_by_key(|c| match c["screening"].as_str() {
        Some("QUALIFIED") => 0,
        Some("CANDIDATE") => 1,
        Some("NEEDS_DATA") => 2,
        _ => 3,
    });
    let mut details = String::new();
    for c in sorted {
        let checks = list(&c["comparisons"])?;
        let (class, label) = verdict(c);
        write!(
            page,
            "<tr><th scope=row>{}</th><td><strong class={class}>{label}</strong></td>",
            value(&c["part"])
        )?;
        for (metric, _, _) in &columns {
            let check = checks.iter().find(|r| r["metric"] == *metric);
            let Some(check) = check else {
                page.push_str("<td class=unknown>—</td>");
                continue;
            };
            let (mark, style) = match check["result"].as_str() {
                Some("WITHIN_LIMIT" | "MATCH") => ("Fits", "ok"),
                Some("CONFLICT") => ("Conflict", "no"),
                _ => ("Unknown", "unknown"),
            };
            let limit = compact_value(metric, &check["capability"]);
            write!(page, "<td class=\"num {style}\">{mark} {limit}</td>")?;
        }
        write!(page, "<td>{}</td></tr>", reason(c, checks))?;
    }
    for c in candidates {
        details += &checks_table(c, list(&c["comparisons"])?)?;
    }
    page.push_str("</tbody></table></div><p class=key>An em dash indicates an unavailable comparison. Pin counts are package limits.</p><details><summary>All comparisons by device</summary><ul>");
    page += &details;
    page.push_str("</ul></details><details><summary>Implementation and verification</summary>");
    for b in list(&r["boards"])? {
        write!(page, "<h3>{}</h3><dl>", value(&b["target"]))?;
        for (key, label) in [
            ("simulation", "Simulation"),
            ("formal", "RTL event proof"),
            ("synthesis", "Synthesis"),
            ("place_route", "Place and route"),
            ("timing", "Timing analysis"),
            ("bitstream", "Bitstream"),
            ("hardware", "Exact bitstream board test"),
        ] {
            if key == "hardware" && !matches!(b[key].as_str(), Some("PASS" | "FAIL")) {
                continue;
            }
            write!(
                page,
                "<div><dt>{label}</dt><dd>{}</dd></div>",
                value(&b[key])
            )?;
        }
        if let Some(o) = b
            .get("hardware_observation")
            .filter(|o| matches!(o["record"]["result"].as_str(), Some("PASS" | "FAIL")))
        {
            write!(
                page,
                "<div><dt>Board observation</dt><dd>{} · {}</dd></div>",
                value(&o["record"]["result"]),
                value(&o["scope"])
            )?;
        }
        page.push_str("</dl>");
    }
    let reference = &r["archived_official"];
    let official = if reference["steady_128us"] == "PASS" {
        format!(
            "Projected model, steady state at 128 µs: PASS / startup {}",
            value(&reference["startup"])
        )
    } else {
        value(&reference["status"])
    };
    write!(
        page,
        "<p>TR-1um {} · Official BIO comparison {official} · Post-route formal equivalence NOT_TESTED · Pin speed limits unmeasured</p></details><details><summary>JSON and sources</summary><pre>{}</pre></details></main></html>",
        value(&r["tr1um_equivalence"]["mapping"]["status"]),
        escape(&serde_json::to_string_pretty(r)?)
    )?;
    Ok(fs::write(out.join("report.html"), page)?)
}
