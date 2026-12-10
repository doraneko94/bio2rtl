//! Subtotals for catalog chips quoted on identical commercial terms. External
//! passives, PCB assembly and software are outside the subtotal.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Quote {
    currency: String,
    basis: String,
    unit_price_micros: u64,
    quantity: u64,
    date: String,
    source: String,
    package: String,
    order_code: String,
    #[serde(default)]
    seller: Option<String>,
    #[serde(default)]
    price_type: Option<String>,
    #[serde(default)]
    minimum_order_quantity: Option<u64>,
}
pub(super) fn quotes(bom: &Value, parts: &[Value]) -> Result<Value> {
    let devices = bom.as_object().ok_or("missing BOM")?;
    let mut groups = BTreeMap::<(String, u64, String), Vec<Value>>::new();
    for (name, units) in devices {
        let part = parts
            .iter()
            .find(|d| d["part"] == name.as_str())
            .ok_or("BOM part absent from catalog")?;
        let units = units.as_u64().ok_or("invalid BOM count")?;
        if let Some(offers) = part.get("price_quotes") {
            let mut seen = BTreeSet::new();
            for q in serde_json::from_value::<Vec<Quote>>(offers.clone())? {
                let key = (q.currency.clone(), q.quantity, q.date.clone());
                if q.quantity == 0
                    || q.minimum_order_quantity
                        .is_some_and(|n| n == 0 || n > q.quantity)
                    || q.unit_price_micros == 0
                    || q.currency.len() != 3
                    || !q.currency.bytes().all(|v| v.is_ascii_uppercase())
                    || q.package.is_empty()
                    || q.order_code.is_empty()
                    || q.source.is_empty()
                    || q.basis.is_empty()
                    || q.date.len() != 10
                    || !seen.insert(key.clone())
                {
                    return Err(format!("Incomplete or ambiguous price quote for {name}").into());
                }
                let subtotal = units
                    .checked_mul(q.unit_price_micros)
                    .ok_or("price overflow")?;
                groups.entry(key).or_default().push(json!({"part":name,"units":units,"package":q.package,"basis":q.basis,"seller":q.seller,"price_type":q.price_type,"minimum_order_quantity":q.minimum_order_quantity,"order_code":q.order_code,"unit_price_micros":q.unit_price_micros,"subtotal_micros":subtotal,"source":q.source}));
            }
        }
    }
    let mut results = Vec::new();
    for ((currency, quantity, date), lines) in groups {
        if lines.len() != devices.len() {
            continue;
        }
        let total = lines
            .iter()
            .try_fold(0u64, |acc, l| {
                acc.checked_add(l["subtotal_micros"].as_u64()?)
            })
            .ok_or("BOM price overflow")?;
        let bases = lines
            .iter()
            .filter_map(|l| l["basis"].as_str())
            .collect::<BTreeSet<_>>();
        let basis = if bases.len() == 1 {
            *bases.first().unwrap()
        } else {
            "Mixed purchasing terms; see each line"
        };
        // Cut tape and tubes can be bought at the same per-SKU tier. Keep the
        // packaging on each line and require the same seller and price class.
        let basket = lines.first().and_then(|first| {
            let seller = first["seller"].as_str()?;
            let class = first["price_type"].as_str()?;
            lines
                .iter()
                .all(|l| {
                    l["seller"] == seller
                        && l["price_type"] == class
                        && l["minimum_order_quantity"] == 1
                })
                .then(|| format!("{seller}, {class}, MOQ 1, quote quantity per SKU"))
        });
        results.push(json!({"currency":currency,"purchase_quantity_per_part":quantity,"retrieved":date,"basis":basis,"comparable_basket":basket,"chips_per_assembly_micros":total,"lines":lines,
            "scope":"Chip subtotal. External components, assembly and firmware are unpriced."}));
    }
    Ok(if results.is_empty() {
        Value::Null
    } else {
        json!(results)
    })
}
/// Compare the observed configurations on independent procurement axes. Quotes
/// with mixed source terms stay separate from all-distributor or reel offers.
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
        for quote in setup["price"].as_array().into_iter().flatten() {
            if quote["basis"] == "Mixed purchasing terms; see each line" {
                continue;
            }
            let terms = format!(
                "{} per part, {}, {}, micro-{}",
                quote["purchase_quantity_per_part"],
                quote["basis"].as_str().unwrap(),
                quote["retrieved"].as_str().unwrap(),
                quote["currency"].as_str().unwrap()
            );
            record(
                format!("Lowest quoted chip subtotal ({terms})"),
                quote["chips_per_assembly_micros"].as_u64().unwrap(),
                index,
            );
        }
    }
    lowest
        .into_iter()
        .map(|(axis, (value, ids))| json!({"axis":axis,"value":value,"configuration_indices":ids}))
        .collect()
}

pub(super) fn component_offers(
    bom: serde_json::Map<String, Value>,
    parts: &[Value],
    scope: &str,
) -> Result<Value> {
    let mut offers = quotes(&Value::Object(bom), parts)?;
    for offer in offers.as_array_mut().into_iter().flatten() {
        offer["component_subtotal_micros"] = offer
            .as_object_mut()
            .unwrap()
            .remove("chips_per_assembly_micros")
            .unwrap();
        offer["scope"] = scope.into();
    }
    Ok(offers)
}

/// Price complete parts lists separately from silicon-only quotations.
pub(super) fn add_assembly_offers(setup: &mut Value, parts: &[Value]) -> Result<()> {
    if setup["devices"].as_object().is_some_and(|d| d.len() == 1) {
        let module = parts.iter().find(|p| {
            setup["devices"][p["part"].as_str().unwrap()] == 1 && p["assembled_module"].is_object()
        });
        if let Some(p) = module {
            if let Some(components) = p["minimum_board"]["parts"].as_object() {
                let mut bom = components.clone();
                bom.insert(p["part"].as_str().unwrap().into(), json!(1));
                let scope = p["minimum_board"]["scope"]
                    .as_str()
                    .ok_or("missing board price scope")?;
                let offers = component_offers(bom, parts, scope)?;
                setup["production_bom_requirements"] = p["minimum_board"].clone();
                setup["assembly_components_price"] = offers;
            }
            setup["module_offer"] = p["assembled_module"].clone();
        }
    }
    // These assemblies use a board-supplied reset sequence. Cost that boundary
    // explicitly rather than treating an unspecified reset circuit as free.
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
        setup["listed_board_items_price"] = component_offers(bom, parts, scope)?;
        setup["listed_board_items_scope"] = scope.into();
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
            setup["assembly_components_price"] = component_offers(
                bom,
                parts,
                "Regulated 3.3 V supplied. ICs and listed passives at common per-SKU purchase tier. Excludes PCB, assembly, taxes and shipping.",
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_unknown_cost_and_compares_only_matching_terms() {
        let q = json!({"currency":"USD","unit_price_micros":123456,"quantity":1000,"date":"2026-12-09","source":"test quote","basis":"test terms","package":"QFN","order_code":"demo"});
        let b = json!({"A":2,"B":1});
        let mut parts = vec![
            json!({"part":"A","price_quotes":[q]}),
            json!({"part":"B","price_quotes":[q]}),
        ];
        assert_eq!(
            quotes(&b, &parts).unwrap()[0]["chips_per_assembly_micros"],
            370368
        );
        parts[1]["price_quotes"][0]["basis"] = json!("full reel");
        assert_eq!(
            quotes(&b, &parts).unwrap()[0]["basis"],
            "Mixed purchasing terms; see each line"
        );
        parts[1]["price_quotes"][0]["quantity"] = json!(100);
        assert!(quotes(&b, &parts).unwrap().is_null());
        parts[1]["price_quotes"][0]["source"] = json!("");
        assert!(quotes(&b, &parts).is_err());
    }
}
