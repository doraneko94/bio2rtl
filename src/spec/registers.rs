//! Bind logical D/Q nets to package pins after allocation. Keep complementary
//! outputs and local feedback on the original parts.
use super::*;
pub(super) fn pack(design: &Value, single: &Value, bank: &Value) -> Option<Value> {
    let name = single["part"].as_str()?;
    let mut result = design.clone();
    let rows = result["assignments"].as_array_mut()?;
    let complemented: BTreeSet<String> = rows
        .iter()
        .filter_map(|r| r["CLK"].as_str()?.strip_suffix(".Q_n").map(str::to_owned))
        .collect();
    let mut groups = BTreeMap::<(String, String), Vec<usize>>::new();
    for (i, r) in rows.iter().enumerate() {
        let Some(unit) = r["unit"].as_str() else {
            continue;
        };
        if unit.split_once('#').map(|x| x.0) == Some(name)
            && !complemented.contains(unit)
            && r["D"] != "Q_n"
            && r["D"].is_string()
            && r["PRE_n"] == "3.3 V"
        {
            groups
                .entry((r["CLK"].as_str()?.into(), r["CLR_n"].as_str()?.into()))
                .or_default()
                .push(i);
        }
    }
    let resource = &bank["resource"];
    let width = resource["lanes"].as_u64()? as usize;
    let mut units = 0;
    let mut packed = 0;
    for indices in groups.values() {
        for group in indices.chunks(width).filter(|g| g.len() > 1) {
            units += 1;
            for (lane, &i) in group.iter().enumerate() {
                packed += 1;
                rows[i]["package_binding"] = json!({"unit":format!("{}#{units}",bank["part"].as_str()?),"lane":lane,"D":resource["pins"]["D"][lane],"Q":resource["pins"]["Q"][lane],"CLK":resource["pins"]["CLK"],"CLR_n":resource["pins"]["CLR_n"],"unused_D":"GND"});
            }
        }
    }
    if units == 0 {
        return None;
    }
    // DC evidence computed for the old part pair cannot qualify new package links.
    for row in rows {
        if let Some(obj) = row.as_object_mut() {
            obj.remove("dc_levels_capture_to_counter_and_back");
            obj.remove("capture_path");
        }
    }
    let devices = result["devices"].as_object_mut()?;
    let remaining = devices.get(name)?.as_u64()?.checked_sub(packed)?;
    if remaining == 0 {
        devices.remove(name);
    } else {
        devices.insert(name.into(), json!(remaining));
    }
    devices.insert(bank["part"].as_str()?.into(), json!(units));
    result["implementation"] = json!("shared-clock register packages");
    result["package_conditions"] = json!({"pins":resource["pins"],"datasheet_timing":resource["timing"],"package":resource["package"],"source":bank["source"],"setup_hold_recovery_load_and_new_dc_links":"NOT_TESTED"});
    Some(result)
}
