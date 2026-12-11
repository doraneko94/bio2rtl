//! Bind the selected Boolean cuts to independent package channels or MCU LUTs.
//! Site pin order is also the LUT address bit order. The residual circuit owns
//! all sequential behavior, including sampling and publication.
use super::*;
use crate::word_updates::gpio::cuts::{Circuits, Replacement};

pub(super) fn configurations(c: &Circuits, db: &[Value]) -> Vec<Value> {
    let mut setups = Vec::new();
    let events: BTreeSet<_> = c
        .groups
        .iter()
        .filter(|g| g["parameters"]["selected"] == true)
        .filter_map(|g| g["parameters"]["bindings"]["event"].as_u64())
        .collect();
    for device in db
        .iter()
        .filter(|d| d["logic_sites"].is_object() && allocation::supply(d))
    {
        for functional_ports in [false, true] {
            if functional_ports && events.is_empty() {
                continue;
            }
            let model = &device["logic_sites"];
            let sites = model["sites"].as_array().unwrap();
            // A programmable LUT can absorb a larger cone than a fixed gate.
            // Cover the same word graph again using only this product's offers.
            let mut offers = c
                .groups
                .iter()
                .filter(|g| {
                    let p = &g["parameters"];
                    let Some(truth) = p["truth_table"].as_u64() else {
                        return false;
                    };
                    let arity = p["truth_ports_lsb_first"].as_array().unwrap().len();
                    let pins = sites[0]["inputs"].as_array().unwrap().len();
                    arity <= pins
                        && model["fixed_truth"]
                            .as_u64()
                            .is_none_or(|t| truth == t && arity == pins)
                })
                .cloned()
                .collect::<Vec<_>>();
            if functional_ports {
                offers.retain(|g| g["parameters"]["selected"] == true);
                offers.sort_by_key(|g| !events.contains(&g["root"].as_u64().unwrap()));
                if !offers
                    .iter()
                    .any(|g| events.contains(&g["root"].as_u64().unwrap()))
                {
                    continue;
                }
            } else {
                super::functional::select_cover(c, &mut offers, false);
            }
            let mut rows = Vec::new();
            for g in &offers {
                let p = &g["parameters"];
                let Some(table) = p["truth_table"].as_u64() else {
                    continue;
                };
                if p["selected"] != true {
                    continue;
                }
                let site_index = rows.len() % sites.len();
                // Expose one auxiliary package or one MCU block. Other cuts stay explicit.
                if rows.len() >= sites.len() {
                    break;
                }
                let site = &sites[site_index];
                let pins = site["inputs"].as_array().unwrap();
                let names = p["truth_ports_lsb_first"].as_array().unwrap();

                let nets:Vec<_>=names.iter().zip(pins).map(|(name,pin)|json!({"pin":pin,"port":name,"net":p["bindings"][name.as_str().unwrap()]})).collect();
                let bits = 1 << names.len();
                let programmed =
                    (0..1 << pins.len()).fold(0u64, |v, i| v | (((table >> (i % bits)) & 1) << i));
                let mut row = json!({"cell":p["cell"],"root":g["root"],"inputs":nets,"output_pin":site["output"],
                "matched_truth_table":table,"package":1+rows.len()/sites.len(),"site":site["name"],"package_type":model["package"],"member_nets":g["member_nets"],
                "setting":model["setting"],"source":model.get("source").unwrap_or(&device["source"])});
                let mut connections = nets
                    .iter()
                    .map(|p| (p["pin"].to_string(), format!("n{}", p["net"])))
                    .collect::<BTreeMap<_, _>>();
                connections.insert(site["output"].to_string(), format!("n{}", g["root"]));
                if let Some(fixed) = model["fixed_pins"].as_object() {
                    for (pin, net) in fixed {
                        connections.insert(pin.clone(), net.as_str().unwrap().to_owned());
                    }
                }
                row["pins"] = json!(connections);
                row["unit"] = format!("U{}", row["package"]).into();
                if model["fixed_truth"].is_null() {
                    row["peripheral"] = site["name"].clone();
                    row["TRUTH"] = programmed.into();
                }
                rows.push(row);
            }
            if rows.is_empty() {
                continue;
            }
            let assigned: BTreeSet<_> = rows
                .iter()
                .map(|r| r["root"].as_u64().unwrap() as usize)
                .collect();
            let mut replacements: BTreeMap<usize, Replacement> = rows
                .iter()
                .map(|r| {
                    let sources = r["inputs"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|p| p["net"].as_u64().unwrap() as usize)
                        .collect();
                    (
                        r["root"].as_u64().unwrap() as usize,
                        crate::word_updates::gpio::cuts::Replacement {
                            sources,
                            expression: String::new(),
                        },
                    )
                })
                .collect();
            if functional_ports {
                for g in c
                    .groups
                    .iter()
                    .filter(|g| g["parameters"]["selected"] == true)
                {
                    replacements
                        .entry(g["root"].as_u64().unwrap() as usize)
                        .or_insert_with(|| Replacement {
                            expression: String::new(),
                            sources: g["boundary_nets"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|v| v.as_u64().unwrap() as usize)
                                .collect(),
                        });
                }
            }
            let residual = c.needed_from(c.register_inputs(functional_ports), &replacements);
            setups.push(json!({"implementation":"Functional cell pin mapping","devices":{device["part"].as_str().unwrap():rows.len().div_ceil(sites.len())},"assignments":rows,
            "connection_view":if functional_ports {"functional_netlist"} else {"logic"},"status":"PARTIAL MATCH","residual_nets":residual.into_iter().filter(|k|!assigned.contains(k)).collect::<Vec<_>>(),
            "unassigned":["Implement the residual word nets and register bank; route cut pins and verify sample setup, hold and publication timing."],
            "qualification":"NOT_TESTED"}));
        }
    }
    setups
}
