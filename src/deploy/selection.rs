use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Product {
    pub source: Option<String>,
    pub function: Option<String>,
    pub bus_hz: Option<u64>,
    pub max_response_ns: Option<u64>,
    pub io_mv: Option<u64>,
    pub min_signal_pins: Option<usize>,
    pub properties: BTreeMap<String, Value>,
    pub pad_kinds: BTreeMap<u8, String>,
}

impl Product {
    pub fn load(path: Option<&Path>) -> Result<(Self, Option<String>)> {
        let Some(path) = path else {
            return Ok((Self::default(), None));
        };
        let (value, digest) = crate::file_hash::read_json_hashed(path)?;
        let product: Self = serde_json::from_value(value)?;
        if product
            .source
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
            || [product.bus_hz, product.max_response_ns, product.io_mv].contains(&Some(0))
            || product.min_signal_pins == Some(0)
            || product
                .properties
                .values()
                .any(|v| !(v.is_number() || v.is_string() || v.is_boolean()))
        {
            return Err(
                "product requirements need a source, positive quantities and scalar properties"
                    .into(),
            );
        }
        Ok((product, Some(digest)))
    }
    pub fn validate_pads(&self, pins: &[Value]) -> Result<()> {
        for (&number, kind) in &self.pad_kinds {
            let actual = pins
                .iter()
                .find(|p| p["bio_gpio"] == number)
                .and_then(|p| p["electrical_kind"].as_str());
            if actual != Some(kind.as_str()) {
                return Err(format!("Required GPIO{number} pad kind {kind} conflicts with analyzed interface {actual:?}").into());
            }
        }
        Ok(())
    }
}

pub(super) fn catalog(path: Option<&Path>) -> Result<(Value, String)> {
    use sha2::{Digest, Sha256};
    let (devices, digest) = match path {
        Some(p) => crate::file_hash::read_json_hashed(p)?,
        None => {
            let bytes = include_bytes!("../../technology/deployment/devices.json");
            (
                serde_json::from_slice(bytes)?,
                format!("{:x}", Sha256::digest(bytes)),
            )
        }
    };
    let mut seen = BTreeSet::new();
    for d in list(&devices)? {
        if !seen.insert(text(&d["part"])?)
            || text(&d["source"])?.is_empty()
            || text(&d["class"])?.is_empty()
        {
            return Err("candidate catalog requires unique parts, class and source".into());
        }
        if let Some(range) = d.get("io_mv") {
            let vals: [u64; 2] = serde_json::from_value(range.clone())?;
            if vals[0] == 0 || vals[0] > vals[1] {
                return Err("invalid candidate I/O voltage range".into());
            }
        }
        if let Some(props) = d.get("properties") {
            for vals in props
                .as_object()
                .ok_or("invalid device properties")?
                .values()
            {
                list(vals)?;
            }
        }
    }
    Ok((devices, digest))
}

// Keep the values and their origins together for the JSON report and the HTML table.
fn comparison(
    metric: &str,
    unit: &str,
    demand: (Value, &str),
    capability: (Value, &str),
    rule: &str,
    result: &str,
) -> Value {
    json!({"metric":metric, "unit":unit, "required_or_used":demand.0, "required_or_used_source":demand.1,
           "capability":capability.0, "capability_source":capability.1, "rule":rule, "result":result})
}

fn ceiling_check(
    metric: &str,
    unit: &str,
    demand: (u64, &str),
    capacity: (Option<u64>, &str),
) -> Value {
    let result = match capacity.0 {
        Some(limit) if demand.0 > limit => "CONFLICT",
        Some(_) => "WITHIN_LIMIT",
        None => "UNKNOWN",
    };
    comparison(
        metric,
        unit,
        (json!(demand.0), demand.1),
        (json!(capacity.0), capacity.1),
        "<=",
        result,
    )
}

pub(super) fn select(
    catalog: &Value,
    product: &Product,
    pins: usize,
    boards: &[Value],
    design: &Value,
    cells: &Value,
) -> Result<Value> {
    let mut candidates = Vec::new();
    for device in list(catalog)? {
        let mut d = device.clone();
        let board = boards.iter().find(|b| b["target"] == d["part"]);
        let stage = match board {
            Some(b) if b["hardware"] == "PASS" => "HARDWARE_TESTED",
            Some(b) if b["place_route"] == "PASS" && b["timing"] == "PASS" => "PLACED_ROUTED",
            Some(b) if b["synthesis"] == "PASS" => "TARGET_SYNTHESIS",
            Some(b) if b["family_synthesis"]["status"] == "PASS" => "FAMILY_SYNTHESIS",
            _ => "NOT_TESTED",
        };
        let mut failures = Vec::new();
        let mut reasons = Vec::new();
        let mut pending = Vec::new();
        let class = text(&device["class"])?;
        let fixed = class == "fixed-function";
        if let Some(note) = d["notes"].as_str() {
            reasons.push(note.to_owned());
        }
        let pin_check = ceiling_check(
            "Signal pins",
            "pins",
            (
                pins as u64,
                "product_requirements.minimum_signal_pins_including_requested_reserve",
            ),
            (d["max_gpio"].as_u64(), "catalog.max_gpio"),
        );
        if let Some(n) = d["max_gpio"].as_u64() {
            let msg = format!("{pins} required signal pins, {n} available before multiplexing");
            if pin_check["result"] == "CONFLICT" {
                failures.push(msg);
            } else {
                reasons.push(msg);
            }
        }
        let mut comparisons = vec![pin_check];
        if let Some(mv) = product.io_mv {
            let (range, origin) = if let Some(v) = d["profile_io_mv"].as_u64() {
                (Some((v, v)), "catalog.profile_io_mv")
            } else {
                (
                    d["io_mv"][0].as_u64().zip(d["io_mv"][1].as_u64()),
                    "catalog.io_mv",
                )
            };
            let result = match range {
                Some((lo, hi)) if mv < lo || mv > hi => {
                    failures.push(format!(
                        "{mv} mV outside {lo}..{hi} mV for this implementation"
                    ));
                    "CONFLICT"
                }
                Some((lo, hi)) => {
                    reasons.push(format!("{mv} mV within supply/profile range {lo}..{hi} mV; threshold and load qualification pending"));
                    "WITHIN_LIMIT"
                }
                None => {
                    pending.push(format!("Electrical qualification at {mv} mV"));
                    "UNKNOWN"
                }
            };
            comparisons.push(comparison(
                "I/O supply",
                "mV",
                (json!(mv), "product_requirements.value.io_mv"),
                (json!(range), origin),
                "in range",
                result,
            ));
        }
        if let Some(hz) = product.bus_hz {
            let check = ceiling_check(
                "Bus rate",
                "Hz",
                (hz, "product_requirements.value.bus_hz"),
                (d["max_bus_hz"].as_u64(), "catalog.max_bus_hz"),
            );
            if check["result"] == "CONFLICT" {
                failures.push(format!(
                    "{hz} Hz exceeds device bus ceiling {}",
                    d["max_bus_hz"]
                ));
            } else {
                pending.push(format!(
                    "Check {hz} Hz at pads with actual supply, loading and protocol"
                ));
            }
            comparisons.push(check);
        }
        if let Some(ns) = product.max_response_ns {
            pending.push(format!(
                "Prove end-to-end response within {ns} ns including pad and external timing"
            ));
            comparisons.push(comparison(
                "End-to-end response",
                "ns",
                (json!(ns), "product_requirements.value.max_response_ns"),
                (Value::Null, "unverified end-to-end latency"),
                "device latency <= deadline",
                "UNKNOWN",
            ));
        }
        let mut capacity_conflict = !failures.is_empty();
        if fixed {
            match (product.function.as_deref(), d["function"].as_str()) {
                (Some(want), Some(has)) if want != has => {
                    failures.push(format!("Device implements {has}; requested {want}"))
                }
                (Some(_), Some(_)) => {
                    for (key, value) in &product.properties {
                        let supported = &d["properties"][key];
                        let result = match supported.as_array() {
                            Some(options) if !options.contains(value) => {
                                failures
                                    .push(format!("{key} requires {value}; supported {supported}"));
                                "CONFLICT"
                            }
                            None => {
                                pending.push(format!("Unverified {key} = {value}"));
                                "UNKNOWN"
                            }
                            _ => {
                                reasons.push(format!("Supported {key} = {value}"));
                                "MATCH"
                            }
                        };
                        comparisons.push(comparison(
                            key,
                            "",
                            (
                                value.clone(),
                                &format!("product_requirements.value.properties.{key}"),
                            ),
                            (supported.clone(), &format!("catalog.properties.{key}")),
                            "in supported set",
                            result,
                        ));
                    }
                }
                _ => pending.push("Product function or device contract unspecified".into()),
            }
            if d["function"] == json!(product.function)
                && let Some(hint) = d["adaptation"].as_str()
            {
                reasons.push(hint.into());
            }
        }
        if class == "ASIC process" {
            for (key, label, unit) in [
                ("count", "Mapped core cells", "cells"),
                ("area_um2", "Mapped core area", "µm²"),
            ] {
                comparisons.push(comparison(
                    label,
                    unit,
                    (
                        cells[key].clone(),
                        &format!("specification.tr1um.value.core.{key}"),
                    ),
                    (Value::Null, "no die or area budget supplied"),
                    "mapped implementation",
                    "USAGE_ONLY",
                ));
            }
            reasons.push(format!("Mapped core: {} cells, {} um2 of standard cells. Die area and fabrication price unconfirmed", cells["count"],cells["area_um2"]));
        }
        if class == "FPGA" {
            if let Some(utilization) = board
                .filter(|b| b["place_route"] == "PASS")
                .and_then(|b| b["route_report"]["utilization"].as_object())
            {
                for (resource, counts) in utilization {
                    if let Some(used) = counts["used"].as_u64() {
                        let check = ceiling_check(
                            resource,
                            "sites",
                            (used, "boards[].route_report.utilization.<metric>.used"),
                            (
                                counts["available"].as_u64(),
                                "boards[].route_report.utilization.<metric>.available",
                            ),
                        );
                        if check["result"] == "CONFLICT" {
                            capacity_conflict = true;
                            failures.push(format!(
                                "{resource}: routed use {used} exceeds target capacity {}",
                                counts["available"]
                            ));
                        }
                        comparisons.push(check);
                    }
                }
            }
            if let Some(domains) = board
                .filter(|b| b["place_route"] == "PASS")
                .and_then(|b| b["routed_timing"]["clock_domains_mhz"].as_object())
            {
                for (domain, timing) in domains {
                    let result = match (timing["constraint"].as_f64(), timing["achieved"].as_f64())
                    {
                        (Some(required), Some(achieved)) if achieved >= required => "WITHIN_LIMIT",
                        (Some(_), Some(_)) => "MISSED_BY_THIS_ROUTE",
                        _ => "UNKNOWN",
                    };
                    comparisons.push(comparison(
                        &format!("Internal clock {domain}"),
                        "MHz",
                        (
                            timing["constraint"].clone(),
                            "boards[].routed_timing.clock_domains_mhz[domain].constraint",
                        ),
                        (
                            timing["achieved"].clone(),
                            "boards[].routed_timing.clock_domains_mhz[domain].achieved",
                        ),
                        "<=",
                        result,
                    ));
                }
            }
            reasons.push(format!("Evidence for this board: {stage}"));
        }
        // A measured qualification is specific to executable, project configuration,
        // required pins and product conditions. It never supplies a compiler proof.
        let qualified = d["qualifications"]
            .as_array()
            .and_then(|records| {
                records.iter().find(|q| {
                    q["design"] == *design
                        && q["signal_pins"] == pins
                        && q["requirements"] == json!(product)
                        && q["evidence"].as_str().is_some_and(|s| !s.trim().is_empty())
                        && ["function", "pad_timing", "electrical", "hardware"]
                            .iter()
                            .all(|k| q["checks"][*k] == "PASS")
                })
            })
            .cloned();
        let unknown_class = !matches!(
            class,
            "BIO" | "MCU" | "MCU-PIO" | "FPGA" | "fixed-function" | "ASIC process"
        );
        let observation = board.and_then(|b| b.get("hardware_observation"));
        if let Some(o) = observation {
            let result = text(&o["record"]["result"])?;
            let scope = text(&o["scope"])?;
            d["hardware_observation"] = json!({"functional_result":result,"scope":scope,"record_sha256":o["record_sha256"]});
            reasons.push(format!("Board functional observation: {result} ({scope})"));
        }
        let tested_failure = observation.is_some_and(|o| o["record"]["result"] == "FAIL");
        let status = if tested_failure {
            pending.push("Resolve the reported functional failure".into());
            "UNDETERMINED"
        } else if !failures.is_empty() {
            "INCOMPATIBLE"
        } else if let Some(record) = qualified {
            pending.clear();
            reasons.clear();
            reasons.push(format!(
                "External qualification for this exact design and contract: {}",
                record["evidence"]
            ));
            d["qualification_used"] = record;
            "CONFIRMED"
        } else if unknown_class
            || (fixed && (product.function.is_none() || d["function"].is_null()))
            || (stage == "NOT_TESTED" && reasons.is_empty())
            || (matches!(class, "MCU" | "MCU-PIO" | "FPGA")
                && stage == "NOT_TESTED"
                && ["max_gpio", "io_mv", "profile_io_mv", "max_bus_hz"]
                    .iter()
                    .all(|k| d[*k].is_null()))
        {
            pending.push("Insufficient device or functional specification".into());
            "UNDETERMINED"
        } else {
            "CONDITIONAL"
        };
        let (category, action) = if capacity_conflict {
            (
                "C",
                "A requested pin, voltage or rate is outside this device profile",
            )
        } else if status == "UNDETERMINED" {
            ("D", "Collect missing functional or implementation evidence")
        } else if fixed && d["function"] != json!(product.function) {
            ("C", "The device implements a different function")
        } else if fixed && !failures.is_empty() {
            let adaptable = d["adaptable_properties"].as_array();
            let documented = product.properties.iter().all(|(k, v)| {
                d["properties"][k]
                    .as_array()
                    .is_none_or(|options| options.contains(v))
                    || adaptable.is_some_and(|keys| keys.contains(&json!(k)))
            });
            if adaptable.is_none()
                && let Some(hint) = d["adaptation"].as_str()
            {
                ("D", hint)
            } else if documented && let Some(hint) = d["adaptation"].as_str() {
                ("B", hint)
            } else {
                (
                    "C",
                    "A specified function or property exceeds the documented implementation",
                )
            }
        } else if status == "CONFIRMED" {
            ("A", "Exact product qualification is available")
        } else if matches!(class, "MCU" | "MCU-PIO") {
            (
                "B",
                "Implement firmware or PIO, allocate pins, then verify arithmetic, protocol, reset and worst-case latency",
            )
        } else if class == "BIO" || board.is_some_and(|b| b["simulation"] == "PASS") {
            (
                "A",
                "Existing digital interface; outstanding product conditions are listed separately",
            )
        } else {
            (
                "D",
                "Check the complete interface, startup, electrical and timing conditions on the target",
            )
        };
        d["interface_fit"] = json!({"class":category,"action":action});
        d["status"] = json!(status);
        d["implementation_stage"] = json!(stage);
        d["digital_implementation_status"] =
            json!(if matches!(stage, "PLACED_ROUTED" | "HARDWARE_TESTED")
                && board.is_some_and(|b| b["formal"] == "PASS")
            {
                "CONFIRMED"
            } else {
                "UNDETERMINED"
            });
        d["unverified"] = json!(pending);
        d["conflicts"] = json!(failures);
        d["comparisons"] = json!(comparisons);
        d["reason"] = json!(
            failures
                .into_iter()
                .chain(reasons)
                .chain(pending)
                .collect::<Vec<_>>()
                .join(". ")
        );
        candidates.push(d);
    }
    Ok(json!(candidates))
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn display_value(value: &Value) -> String {
    match value {
        Value::Null => "Unknown".into(),
        Value::String(s) => escape(s),
        _ => escape(&value.to_string()),
    }
}

pub(super) fn html(out: &Path, r: &Value) -> Result<()> {
    let mut rows = String::new();
    for board in list(&r["boards"])? {
        rows += &format!("<tr><th>{}</th>", escape(text(&board["target"])?));
        for k in [
            "simulation",
            "formal",
            "synthesis",
            "place_route",
            "timing",
            "bitstream",
            "hardware",
        ] {
            if k == "hardware"
                && let Some(o) = board.get("hardware_observation")
            {
                rows += &format!(
                    "<td>{} ({}); exact bitstream {}</td>",
                    escape(text(&o["record"]["result"])?),
                    escape(text(&o["scope"])?),
                    escape(text(&board[k])?)
                );
            } else {
                rows += &format!("<td>{}</td>", escape(text(&board[k])?));
            }
        }
        rows += "</tr>";
    }
    let mut candidates = String::new();
    for c in list(&r["candidates"])? {
        candidates += &format!(
            "<li><b>{}</b> · {} · interface {}. {} <details><summary>Decision reasons</summary>{}</details>",
            escape(text(&c["part"])?),
            escape(text(&c["status"])?),
            escape(text(&c["interface_fit"]["class"])?),
            escape(text(&c["interface_fit"]["action"])?),
            escape(text(&c["reason"])?)
        );
        candidates += "<table><tr><th>Criterion</th><th>Required or used</th><th>Rule</th><th>Candidate value</th><th>Result</th></tr>";
        for check in list(&c["comparisons"])? {
            // Zero-use routing resources remain in the complete machine-readable report.
            if check["unit"] == "sites" && check["required_or_used"] == 0 {
                continue;
            }
            let unit = escape(text(&check["unit"])?);
            candidates += &format!(
                "<tr><th>{}</th><td>{} {unit}</td><td>{}</td><td>{} {unit}</td><td>{}</td></tr>",
                escape(text(&check["metric"])?),
                display_value(&check["required_or_used"]),
                escape(text(&check["rule"])?),
                display_value(&check["capability"]),
                escape(text(&check["result"])?)
            );
        }
        candidates += "</table></li>";
    }
    let mapping = escape(text(&r["tr1um_equivalence"]["mapping"]["status"])?);
    let official = &r["archived_official"];
    let reference = if official["steady_128us"] == "PASS" {
        format!(
            "PASS (archived projected model, 128 µs steady-state contract); startup {}",
            escape(text(&official["startup"])?)
        )
    } else {
        escape(official["status"].as_str().unwrap_or("NOT_PROVED"))
    };
    let spec = &r["specification"];
    let p = &r["product_requirements"];
    let min_pins = p["value"]["min_signal_pins"]
        .as_u64()
        .map_or_else(|| "unspecified".to_owned(), |n| n.to_string());
    let pin_budget = escape(&format!(
        "BIO signal pins: {} input + {} output + {} bidirectional. Including board reset where selected: {}. Product minimum: {min_pins}. Required pin count (larger of design and product minimum): {}.",
        spec["input_count"],
        spec["output_count"],
        spec["bidirectional_count"],
        spec["external_signal_pins"]["value"],
        p["minimum_signal_pins_including_requested_reserve"]
    ));
    let page = format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>bio2rtl deployment</title><style>body{{font:16px system-ui;color:#182d34;max-width:72rem;margin:4vw auto;padding:1rem}}th,td{{padding:.6rem;text-align:left;border-bottom:1px solid #abc}}table{{border-collapse:collapse}}pre{{white-space:pre-wrap;overflow-wrap:anywhere}}li{{margin:.6rem 0}}</style><h1>{}</h1><p>bio2rtl — Prototype on Baochip, Deploy Anywhere</p><p>{} inputs · {} outputs · {} bidirectional pins</p><table><tr><th>FPGA</th><th>Simulation</th><th>Event proof</th><th>Synthesis</th><th>Place &amp; route</th><th>Clock timing</th><th>Bitstream</th><th>Hardware</th></tr>{rows}</table><h2>Reference and mapping</h2><p>Validated machine-code listing. TR-1um mapping {mapping}. Official BIO evidence: {reference}. Post-route netlist equivalence: NOT_TESTED. Pad speed limits: unmeasured.</p><h2>bio2spec device comparison</h2><p>{pin_budget}</p><p>Signal pins come from the design and board interface. Voltage, bus rate and protocol properties come from the supplied product requirements. Routed site counts and internal clock estimates describe this FPGA implementation. Bus rate is checked against a device bus ceiling. The TR-1um figures are mapped core usage. WITHIN_LIMIT covers one numerical limit. A conflict with the unchanged contract gives INCOMPATIBLE. CONDITIONAL indicates outstanding implementation or qualification work. UNDETERMINED flags missing evidence or an unresolved hardware failure. CONFIRMED requires independent qualification of the exact design and product contract.</p><p>A · Existing interface. B · Adaptation required. C · Outside device capability or profile. D · Insufficient evidence.</p><ul>{candidates}</ul><details><summary>Requirements and evidence</summary><pre>{}</pre></details></html>",
        escape(text(&r["project"])?),
        r["specification"]["input_count"],
        r["specification"]["output_count"],
        r["specification"]["bidirectional_count"],
        escape(&serde_json::to_string_pretty(r)?)
    );
    Ok(fs::write(out.join("report.html"), page)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_adaptations_from_hard_limits() {
        let db = catalog(None).unwrap().0;
        for (source, part, expected) in [
            (
                include_str!("../../technology/deployment/divider.json"),
                "SN74HC393",
                "B",
            ),
            (
                include_str!("../../technology/deployment/divider.json"),
                "TCA9534",
                "C",
            ),
            (
                include_str!("../../technology/deployment/expander.json"),
                "MCP23008",
                "B",
            ),
            (
                include_str!("../../technology/deployment/expander.json"),
                "TCA9534",
                "B",
            ),
            (
                include_str!("../../technology/deployment/expander.json"),
                "Baochip-1x",
                "A",
            ),
        ] {
            let product = serde_json::from_str(source).unwrap();
            let candidates = select(&db, &product, 5, &[], &Value::Null, &Value::Null).unwrap();
            let d = candidates
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["part"] == part)
                .unwrap();
            assert_eq!(d["interface_fit"]["class"], expected);
            assert_ne!(d["status"], "CONFIRMED");
        }
    }

    #[test]
    fn a_sourced_qualification_applies_only_to_its_exact_design_and_requirements() {
        let product = Product {
            source: Some("test contract".into()),
            bus_hz: Some(100_000),
            ..Default::default()
        };
        let design = json!({"firmware_sha256":"fixture","config_sha256":"contract","portable_rtl_sha256":"circuit"});
        let db = json!([{"part":"example","class":"MCU","source":"test fixture","max_gpio":4,
            "qualifications":[{"design":design,"signal_pins":3,"requirements":product,
                "evidence":"independent fixture record","checks":{"function":"PASS","pad_timing":"PASS","electrical":"PASS","hardware":"PASS"}}]}]);
        let assess = |p: &Product, pins, d: &Value| {
            select(&db, p, pins, &[], d, &Value::Null).unwrap()[0]["status"].clone()
        };
        assert_eq!(assess(&product, 3, &design), "CONFIRMED");
        assert_eq!(
            assess(&product, 3, &json!({"different":"executable"})),
            "CONDITIONAL"
        );
        assert_eq!(assess(&product, 5, &design), "INCOMPATIBLE");
        assert_eq!(
            assess(
                &Product {
                    bus_hz: Some(400_000),
                    ..product
                },
                3,
                &design
            ),
            "CONDITIONAL"
        );
    }
}
