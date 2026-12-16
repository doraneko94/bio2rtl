use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Product {
    pub source: Option<String>,
    pub bus_hz: Option<u64>,
    pub max_response_ns: Option<u64>,
    pub io_mv: Option<u64>,
    pub min_signal_pins: Option<usize>,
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
        {
            return Err("product requirements need a source and positive quantities".into());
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

pub(crate) fn catalog(path: Option<&Path>) -> Result<(Value, String)> {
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
        for field in [
            "max_gpio",
            "direction_controlled_gpio",
            "fixed_signal_pins",
            "instruction_ram_bytes_per_core",
            "profile_io_mv",
            "max_bus_hz",
        ] {
            if let Some(v) = d.get(field)
                && !(v.is_null() || v.is_u64())
            {
                return Err(format!("invalid numeric device capability: {field}").into());
            }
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
    spec: &Value,
) -> Result<Value> {
    let cells = &spec["tr1um"]["value"]["core"];
    let gpio_lines = spec["pins"]["value"].as_array().map(|pins| {
        pins.iter()
            .filter(|p| p["electrical_kind"] == "bidirectional_gpio")
            .count()
    });
    let behavior = &spec["observed_behavior"];
    let family = behavior["family"].as_str();
    let properties = behavior["properties"].as_object();
    let mut candidates = Vec::new();
    for device in list(catalog)? {
        if device["allocation_only"] == true {
            continue;
        }
        let mut d = device.clone();
        d.as_object_mut()
            .ok_or("Invalid catalog entry")?
            .remove("hardware_observation");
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
        // A fixed pinout provides only a physical upper bound; direction and
        // protocol checks independently reject pins that cannot do the job.
        let pin_capacity = if fixed && d["fixed_signal_pins"].is_u64() {
            (
                d["fixed_signal_pins"].as_u64(),
                d["pinout_source"]
                    .as_str()
                    .unwrap_or("catalog.fixed_signal_pins"),
            )
        } else {
            (
                d["max_gpio"].as_u64(),
                d["max_gpio_source"].as_str().unwrap_or("catalog.max_gpio"),
            )
        };
        let pin_check = ceiling_check(
            "Signal pins",
            "pins",
            (
                pins as u64,
                "product_requirements.minimum_signal_pins_including_requested_reserve",
            ),
            pin_capacity,
        );
        if let Some(n) = pin_capacity.0 {
            let msg = format!(
                "{pins} required signal pins, physical pin limit {n} before role allocation"
            );
            if pin_check["result"] == "CONFLICT" {
                failures.push(msg);
            } else {
                reasons.push(msg);
            }
        }
        let mut comparisons = vec![pin_check];
        if class == "BIO"
            && let Some(bytes) = spec["firmware_bytes"]["value"].as_u64()
        {
            let check = ceiling_check(
                "BIO instruction RAM",
                "B",
                (bytes, "specification.firmware_bytes.value"),
                (
                    d["instruction_ram_bytes_per_core"].as_u64(),
                    "catalog.instruction_ram_bytes_per_core",
                ),
            );
            if check["result"] == "CONFLICT" {
                failures.push(format!(
                    "{bytes} program bytes exceed per-core instruction RAM {}",
                    check["capability"]
                ));
            }
            comparisons.push(check);
        }
        if let Some(count) = gpio_lines.filter(|n| *n > 0) {
            let (limit, source) = if fixed {
                (
                    d["direction_controlled_gpio"].as_u64(),
                    "catalog.direction_controlled_gpio",
                )
            } else {
                (d["max_gpio"].as_u64(), "catalog.max_gpio")
            };
            let check = ceiling_check(
                "Direction-controlled GPIO",
                "pins",
                (
                    count as u64,
                    "specification.pins.value[electrical_kind=bidirectional_gpio]",
                ),
                (limit, source),
            );
            if check["result"] == "CONFLICT" {
                failures.push(format!(
                    "{count} direction-controlled GPIO required; available {}",
                    check["capability"]
                ));
            }
            comparisons.push(check);
        }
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
            if let Some(want) = family {
                let result = match d["behavior_family"].as_str() {
                    None => "UNKNOWN",
                    Some(has) if has == want => "MATCH",
                    Some(_) => "CONFLICT",
                };
                comparisons.push(comparison(
                    "Observed interface",
                    "",
                    (json!(want), "specification.observed_behavior.family"),
                    (d["behavior_family"].clone(), "catalog.behavior_family"),
                    "=",
                    result,
                ));
            }
            match (family, d["behavior_family"].as_str()) {
                (Some(want), Some(has)) if want != has => {
                    failures.push(format!("Device interface {has}; BIO behavior {want}"))
                }
                (Some(_), Some(_)) => {
                    for (key, value) in properties.into_iter().flatten() {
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
                                &format!("specification.observed_behavior.properties.{key}"),
                            ),
                            (supported.clone(), &format!("catalog.properties.{key}")),
                            "in supported set",
                            result,
                        ));
                    }
                }
                _ => pending.push("No supported behavior comparison for this interface".into()),
            }
            if d["behavior_family"] == json!(family)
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
            if stage != "NOT_TESTED" {
                reasons.push(format!("Evidence for this board: {stage}"));
            }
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
        if matches!(class, "MCU" | "MCU-PIO") && qualified.is_none() {
            comparisons.push(comparison(
                "Target implementation",
                "",
                (json!("same external behavior"), "machine-derived design"),
                (
                    Value::Null,
                    "no validated firmware or PIO implementation for this design",
                ),
                "implementation and worst-case timing verified",
                "UNKNOWN",
            ));
            pending.push("Implement this design on the MCU and verify I/O timing".into());
        }
        if fixed
            && family == Some("i2c-target")
            && d["behavior_family"] == "i2c-target"
            && qualified.is_none()
        {
            comparisons.push(comparison(
                "Register and transaction compatibility",
                "",
                (json!("same bus behavior"), "finite IR address probe"),
                (
                    Value::Null,
                    "address recognition alone does not establish register semantics",
                ),
                "transaction behavior verified",
                "UNKNOWN",
            ));
        }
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
        let status = if !failures.is_empty() {
            "INCOMPATIBLE"
        } else if tested_failure {
            pending.push("Resolve the reported functional failure".into());
            "UNDETERMINED"
        } else if comparisons
            .iter()
            .any(|c| c["result"] == "MISSED_BY_THIS_ROUTE")
        {
            pending.push("Timing constraint missed by the current route".into());
            "UNDETERMINED"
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
            || matches!(class, "MCU" | "MCU-PIO")
            || (fixed && (family.is_none() || d["behavior_family"].is_null()))
            // An unrouted FPGA is screened below against its device data.
            || (stage == "NOT_TESTED" && class != "FPGA" && reasons.is_empty())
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
            if matches!(class, "MCU" | "MCU-PIO") {
                (
                    "D",
                    "Implement firmware or PIO and verify pin assignment, logic and worst-case timing",
                )
            } else {
                ("D", "Collect missing functional or implementation evidence")
            }
        } else if fixed && d["behavior_family"] != json!(family) {
            ("C", "The device implements a different function")
        } else if fixed && !failures.is_empty() {
            let adaptable = d["adaptable_properties"].as_array();
            let documented = properties.into_iter().flatten().all(|(k, v)| {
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
        // Screening compares the supplied contract. Final product qualification also
        // needs functional, electrical, timing and hardware evidence for this design.
        d["screening"] = json!(match status {
            "CONFIRMED" => "QUALIFIED",
            "INCOMPATIBLE" => "EXCLUDED",
            "UNDETERMINED" => "NEEDS_DATA",
            _ if comparisons.iter().any(|check| check["result"] == "UNKNOWN") => "NEEDS_DATA",
            _ => "CANDIDATE",
        });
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
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_adaptations_from_hard_limits() {
        let db = catalog(None).unwrap().0;
        for (family, properties, part, expected) in [
            (
                "edge-sequence",
                json!({"divide_by":4,"active_edge":"rising"}),
                "SN74HC393",
                "B",
            ),
            ("edge-sequence", json!({"divide_by":4}), "TCA9534", "C"),
            ("i2c-target", json!({"address_7bit":66}), "MCP23008", "B"),
            ("i2c-target", json!({"address_7bit":66}), "TCA9534", "B"),
            ("i2c-target", json!({"address_7bit":66}), "Baochip-1x", "A"),
        ] {
            let spec = json!({"observed_behavior":{"family":family,"properties":properties}});
            let candidates = select(&db, &Product::default(), 5, &[], &Value::Null, &spec).unwrap();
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
    fn numeric_screening_keeps_missing_data_distinct_from_capacity_failures() {
        let product = Product {
            io_mv: Some(3300),
            ..Default::default()
        };
        let spec = json!({"firmware_bytes":{"value":58}, "pins":{"value":[
            {"electrical_kind":"bidirectional_gpio"}, {"electrical_kind":"open_drain"}
        ]}});
        let db = json!([{"part":"test", "class":"BIO", "max_gpio":3,
                        "io_mv":[1800,3300], "instruction_ram_bytes_per_core":58}]);
        let assess = |devices: &Value| {
            select(devices, &product, 3, &[], &Value::Null, &spec).unwrap()[0].clone()
        };
        let at_limit = assess(&db);
        assert_eq!(at_limit["screening"], "CANDIDATE");
        assert_eq!(at_limit["status"], "CONDITIONAL");
        let gpio = at_limit["comparisons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["metric"] == "Direction-controlled GPIO")
            .unwrap();
        assert_eq!(gpio["required_or_used"], 1);
        let mut changed = db.clone();
        changed[0]["instruction_ram_bytes_per_core"] = json!(57);
        assert_eq!(assess(&changed)["screening"], "EXCLUDED");
        changed[0]["instruction_ram_bytes_per_core"] = Value::Null;
        assert_eq!(assess(&changed)["screening"], "NEEDS_DATA");
        changed[0]["max_gpio"] = json!(2);
        assert_eq!(assess(&changed)["screening"], "EXCLUDED");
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
            "UNDETERMINED"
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
            "UNDETERMINED"
        );
    }
}
