//! Operator observations apply to one functional setup. Reference build hashes
//! identify the inputs to the digital checks; they are not flash readbacks.
use super::*;
use sha2::{Digest, Sha256};

fn observation(report: &Value, catalog: &Value) -> Option<Value> {
    let sha = report["machine_sha256"].as_str()?;
    let common = &catalog["hardware_demos"];
    let implementation = &catalog["implementation"];
    let clock = &report["clock"];
    // A bare listing can identify a recorded reference setup. An explicit,
    // different timing contract or board port assignment cannot inherit it.
    for (field, expected) in [
        ("equivalence", implementation["contract"].clone()),
        ("bio_clock_hz", implementation["clock_hz"].clone()),
        (
            "quantum_divider_raw",
            json!(implementation["divider"].as_u64()?.checked_mul(65536)?),
        ),
        ("gpio_sync_bypass_mask", json!(0)),
        ("quantum_sampled", json!(true)),
    ] {
        if !clock[field].is_null() && clock[field] != expected {
            return None;
        }
    }
    if (clock["source"] == "associated bio2rtl project" && report["fpga_ports"].is_null())
        || (!report["fpga_word_implementation"].is_null()
            && report["fpga_word_implementation"] != "combinational")
        || report["settings"]["sampled_divider_restart"]["value"] == true
        || clock["tolerance_ps"].as_u64().is_some_and(|v| v != 0)
        || common["result"] != "PASS"
        || !clock["output_max_delay_ps"].is_null()
        || clock["input_windows"]
            .as_object()
            .is_some_and(|v| !v.is_empty())
    {
        return None;
    }
    for demo in catalog["demos"].as_object()?.values() {
        let observed = &demo["owner_observation"];
        let Some(tested) = observed["tested_image"].as_str() else {
            continue;
        };
        let image = &demo[tested];
        let direct = image["BIO_sha256"] == sha;
        if !direct
            && !observed["compared_images"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|variant| demo[variant]["BIO_sha256"] == sha)
        {
            continue;
        }
        if !report["fpga_ports"].is_null() && report["fpga_ports"] != observed["ports"] {
            continue;
        }
        // A functional observation can also describe a setup whose strict
        // timing coverage is partial. Match the numbered wiring independently.
        if !report["allocation"]["configurations"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|candidate| {
                candidate["devices"] == observed["selected_devices"]
                    && candidate["package_nets"].is_object()
                    && observed["reference_package_nets_sha256"]
                        == format!(
                            "{:x}",
                            Sha256::digest(candidate["package_nets"].to_string().as_bytes())
                        )
            })
        {
            continue;
        }
        let mut record = json!({
            "functional_result": common["result"], "source": common["source"],
            "reported_on":common["reported_on"], "platforms":common["platforms"],
            "scope":common["scope"], "function":observed["function"],
            "image_relationship":if direct {"observed_image"} else {"digitally_compared_image"},
            "tested_variant":tested,"tested_machine_sha256":image["BIO_sha256"], "tested_image_bytes":image["BIO_bytes"],
            "configuration":{"fpga":implementation["FPGA"],"mode":implementation["contract"],
                "clock_hz":implementation["clock_hz"],"divider":implementation["divider"],
                "input_synchronizer_stages":implementation["input_synchronizer_stages"],
                "ports":observed["ports"],"assembled_devices":observed["assembled_devices"],
                "reference_package_nets_sha256":observed["reference_package_nets_sha256"]},
        });
        if !direct {
            record["digital_comparison"] = demo["low_speed_digital_comparison"].clone();
        }
        if let Some(video) = observed.get("video") {
            record["video"] = video.clone();
        }
        return Some(record);
    }
    None
}

// Older snapshots and resource models carry explicit placeholders. Drop only
// absent bench/qualification evidence at publication, keeping proof verdicts
// and electrical or timing requirements intact.
pub(super) fn omit_placeholders(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|key, v| {
                !(matches!(
                    key.as_str(),
                    "physical_test"
                        | "physical_board_validation"
                        | "product_qualification"
                        | "hardware"
                        | "qualification"
                        | "electrical"
                        | "board"
                        | "electrical_qualification"
                        | "electrical_timing"
                ) && matches!(v.as_str(), Some("NOT_TESTED" | "UNVERIFIED")))
            });
            for (key, v) in fields {
                // Only the old generated notes included these suffixes. A
                // user-provided port label or generated source is opaque.
                if matches!(
                    key.as_str(),
                    "conditions" | "operating_conditions" | "scope"
                ) && let Value::String(s) = v
                {
                    if let Some(prefix) = s.strip_suffix(" Board timing and hardware NOT_TESTED.") {
                        *s = prefix.to_owned();
                    } else if let Some(prefix) =
                        s.strip_suffix("All rates are models; board qualification is NOT_TESTED.")
                    {
                        *s = format!("{prefix}All rates are model estimates.");
                    }
                } else {
                    omit_placeholders(v);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(omit_placeholders),
        _ => (),
    }
}

pub(super) fn prepare(report: &mut Value) -> Result<()> {
    let catalog: Value =
        serde_json::from_str(include_str!("../../docs/practical/fpga-ports.json"))?;
    // Redrawing an archive must not retain an earlier association.
    if let Some(object) = report.as_object_mut() {
        object.remove("hardware_verification");
    }
    if let Some(record) = observation(report, &catalog) {
        report["hardware_verification"] = record;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_one_package_pin_invalidates_the_reference_setup() {
        let catalog: Value =
            serde_json::from_str(include_str!("../../docs/practical/fpga-ports.json")).unwrap();
        let mut report: Value = serde_json::from_str(include_str!(
            "../../examples/counter_capture_8bit/report/report.json"
        ))
        .unwrap();
        assert!(observation(&report, &catalog).is_some());
        for config in report["allocation"]["configurations"]
            .as_array_mut()
            .unwrap()
        {
            if let Some(nets) = config["package_nets"].as_object_mut() {
                nets.remove("GND");
            }
        }
        assert!(observation(&report, &catalog).is_none());
    }
}
