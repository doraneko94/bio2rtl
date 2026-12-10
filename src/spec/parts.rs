//! Package quantities and the board components required by each implementation.
use super::*;
pub(super) fn shortlist(configurations: &[Value]) -> Vec<Value> {
    let mut lowest = BTreeMap::<String, (u64, Vec<usize>)>::new();
    let mut record = |label: String, value: u64, index: usize| {
        let best = lowest.entry(label).or_insert((value, Vec::new()));
        if value < best.0 {
            *best = (value, Vec::new());
        }
        if value == best.0 {
            best.1.push(index);
        }
    };
    for (index, setup) in configurations.iter().enumerate().filter(|(_, c)| {
        c["status"] == "CONDITIONAL MATCH"
            && c["assessment"]["initialized_output_coverage"] != false
            && c["package_paths"]["zero_skew_hold_closed"] != false
            && (c["assessment"]["sampled_semantics"] != true
                || c["assessment"]["throughput_screen_eligible"] != false)
    }) {
        let chips = setup["chip_count"].as_u64().unwrap();
        record("Fewest ICs".into(), chips, index);
        if setup["assignments"]
            .as_array()
            .is_some_and(|rows| !rows.is_empty() && rows.iter().all(|a| a["unit"].is_string()))
        {
            record("Fewest ICs without firmware".into(), chips, index);
        }
        if setup["cpu_interventions_after_start"] == 0 {
            record(
                "Fewest ICs with zero CPU service after setup".into(),
                chips,
                index,
            );
        }
    }
    lowest
        .into_iter()
        .map(|(axis, (value, ids))| json!({"axis":axis,"value":value,"configuration_indices":ids}))
        .collect()
}

pub(super) fn attach(setup: &mut Value, parts: &[Value]) -> Result<()> {
    if let Some(p) = parts.iter().find(|p| {
        setup["devices"]
            .as_object()
            .is_some_and(|d| d.len() == 1 && d.get(p["part"].as_str().unwrap()) == Some(&json!(1)))
            && p["minimum_board"].is_object()
    }) {
        setup["production_bom_requirements"] = p["minimum_board"].clone();
    }
    // These assemblies use a board-supplied reset sequence. Keep its source
    // as a separate integration requirement.
    let packed = setup["package_conditions"].is_object();
    let mixed = setup["external_wiring"].is_array();
    if packed || mixed {
        let mut bom = setup["devices"]
            .as_object()
            .ok_or("missing devices")?
            .clone();
        let add =
            |bom: &mut serde_json::Map<String, Value>, part: &str, count: u64| -> Result<()> {
                let previous = bom.get(part).and_then(Value::as_u64).unwrap_or(0);
                bom.insert(
                    part.into(),
                    json!(previous.checked_add(count).ok_or("BOM count overflow")?),
                );
                Ok(())
            };
        let mut bypass_count = 0u64;
        for (name, n) in setup["devices"].as_object().unwrap() {
            let count = n.as_u64().ok_or("missing chip count")?;
            let chip = parts
                .iter()
                .find(|p| p["part"] == name.as_str())
                .ok_or("unknown chip")?;
            if let Some(support) = chip["minimum_board"]["parts"].as_object() {
                for (part, per_chip) in support {
                    add(
                        &mut bom,
                        part,
                        count
                            .checked_mul(per_chip.as_u64().ok_or("invalid board profile")?)
                            .ok_or("BOM count overflow")?,
                    )?;
                }
            } else {
                bypass_count = bypass_count
                    .checked_add(count)
                    .ok_or("BOM count overflow")?;
            }
        }
        let bypass = parts
            .iter()
            .find(|p| p["passive"]["capacitance_nf"] == 100)
            .ok_or("unknown bypass part")?;
        add(&mut bom, bypass["part"].as_str().unwrap(), bypass_count)?;
        if packed {
            let clock = setup["assignments"]
                .as_array()
                .and_then(|a| a.iter().find(|a| a["role"] == "sample timebase"));
            let resistor = clock.and_then(|a| a["settings"]["SET_to_Vplus_ohm"].as_u64());
            if let Some(resistor) =
                resistor.and_then(|v| parts.iter().find(|p| p["passive"]["resistance_ohm"] == v))
            {
                add(&mut bom, resistor["part"].as_str().unwrap(), 1)?;
            } else {
                return Ok(());
            }
        }
        let scope = "ICs, local supply bypass and clock components. An external initialization/reset source and its routing are still required.";
        setup["board_parts"] = bom.into();
        setup["board_parts_scope"] = scope.into();
    }
    if let Some(items) = setup["external_components"]
        .as_array()
        .filter(|v| !v.is_empty())
    {
        let mut bom = setup["devices"].as_object().unwrap().clone();
        let mut complete = true;
        for item in items {
            let key = if item["part"] == "RSET" {
                "resistance_ohm"
            } else if item["capacitance_pf"].is_u64() {
                "capacitance_pf"
            } else {
                "capacitance_nf"
            };
            let value = if key == "resistance_ohm" {
                &item["ohms"]
            } else {
                &item[key]
            };
            if let Some(p) = parts
                .iter()
                .find(|p| value.is_u64() && &p["passive"][key] == value)
            {
                let part = p["part"].as_str().unwrap();
                let count = item["quantity"]
                    .as_u64()
                    .ok_or("invalid passive quantity")?;
                let previous = bom.get(part).and_then(Value::as_u64).unwrap_or(0);
                bom.insert(
                    part.into(),
                    json!(previous.checked_add(count).ok_or("BOM quantity overflow")?),
                );
            } else {
                complete = false;
            }
        }
        if complete {
            setup["board_parts"] = bom.into();
        }
    }
    Ok(())
}
