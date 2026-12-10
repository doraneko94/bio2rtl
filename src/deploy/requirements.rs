//! Collect the logical word operations and all source registers feeding each update.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
fn collect(v: &Value, dependencies: &mut BTreeSet<String>, ops: &mut BTreeSet<String>) {
    if let Some(a) = v.as_array() {
        let arg = a.get(1).and_then(Value::as_str);
        match a.first().and_then(Value::as_str) {
            Some("REG") => {
                if let Some(n) = arg {
                    dependencies.insert(n.into());
                }
            }
            Some("GPIO_INPUT") => {
                dependencies.insert("gpio_in".into());
            }
            Some("OP") => {
                if let Some(n) = arg {
                    ops.insert(n.into());
                }
            }
            Some(
                n @ ("EQ" | "NE" | "LT" | "GE" | "LTU" | "GEU" | "SLT" | "ULT" | "UGE" | "NOT_SLT"),
            ) => {
                ops.insert(n.into());
            }
            _ => {}
        }
        for child in a {
            collect(child, dependencies, ops);
        }
    }
}
pub(super) fn dependencies(ir: &Value) -> Result<Value> {
    let mut by_target = BTreeMap::<String, BTreeSet<String>>::new();
    let mut ops = BTreeSet::new();
    let predicates = list(&ir["predicate_basis"])?;
    for rule in list(&ir["update_rules"])? {
        let source = by_target
            .entry(text(&rule["target"])?.to_owned())
            .or_default();
        collect(&rule["outcome"], source, &mut ops);
        for guard in list(&rule["enable"])? {
            let def = predicates
                .iter()
                .find(|p| p["id"] == guard["basis"])
                .ok_or("unknown guard")?;
            collect(&def["expression"], source, &mut ops);
        }
    }
    let details = ops.iter().map(|op| {
        let predicate = matches!(op.as_str(),"EQ"|"NE"|"LT"|"GE"|"LTU"|"GEU"|"SLT"|"ULT"|"UGE"|"NOT_SLT");
        json!({"operation":op,"semantic_operand_bits":32,"semantic_result_bits":if predicate {1} else {32},"role":if predicate {"predicate"} else {"word operation"},"mapped_operator_bits":null})
    }).collect::<Vec<_>>();
    Ok(
        json!({"per_operation": details, "register_and_gpio_dependencies":by_target,"operations":ops,"semantic_word_bits":32,
        "origin":"machine-derived outcomes and controlling predicates; event-history dependencies are recorded by the scheduler","required_minimum_operator_width":null}),
    )
}
pub(super) fn prior_official(build: &Path, firmware: &str) -> Result<Value> {
    let baseline: Value =
        serde_json::from_str(include_str!("../../docs/baseline/bio-event-dwell.json"))?;
    for f in fs::read_dir(build)? {
        let p = f?.path();
        if p.to_string_lossy().ends_with(".structural.v") {
            let hash = crate::file_hash::sha256(&p)?;
            if let Some(c) = list(&baseline["cases"])?
                .iter()
                .find(|c| c["firmware_sha256"] == firmware && c["mapped_sha256"] == hash)
            {
                return Ok(
                    json!({"origin":"archived projected official BIO vs TR-1um","source":"docs/baseline/bio-event-dwell.json","scope":baseline["scope"],"reference":baseline["reference"],"proof_basis":c["proof"]["proof_basis"],"firmware_sha256":firmware,"mapped_sha256":hash,"contract_sha256":c["contract_sha256"],"startup":c["startup_verdict"],"steady_128us":c["original_128us_steady"],"min_half_cycles":c["minimum_half_cycles"],"max_response_half_cycles":c["maximum_output_response_half_cycles"]}),
                );
            }
        }
    }
    Ok(
        json!({"status":"NOT_TESTED","scope":"no matching continuous-dwell proof for this executable and mapping"}),
    )
}
