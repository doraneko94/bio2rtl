use super::*;

fn bullets(h: &mut String, v: &Value) {
    let values = list(v);
    if !values.is_empty() {
        h.push_str("<ul>");
        for text in values {
            write!(h, "<li>{}</li>", esc(&text)).unwrap();
        }
        h.push_str("</ul>");
    }
}
fn datasheet(v: &Value) -> String {
    v.as_str()
        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        .map_or(String::new(), |s| {
            format!(" <a href='{}' rel='noreferrer'>Datasheet</a>", esc(s))
        })
}
fn configuration<'a>(r: &'a Value, index: &Value) -> &'a Value {
    index
        .as_u64()
        .and_then(|i| r["allocation"]["configurations"].get(i as usize))
        .unwrap_or(&Value::Null)
}
fn candidate(h: &mut String, r: &Value, item: &Value, first: bool) -> Result<()> {
    let c = configuration(r, &item["configuration_index"]);
    write!(
        h,
        "<details class='solution' data-configuration='{}' {}><summary><b>{}</b> <span>{} ICs · {}</span></summary><div class='inset'><p>{} &nbsp; {}</p>",
        item["configuration_index"].as_u64().unwrap_or_default(),
        if first { "open" } else { "" },
        esc(&parts(item)),
        esc(&label(&item["packages"])),
        esc(&label(&item["coverage"])),
        badge(&item["classification"]),
        esc(&label(&item["method"]))
    )?;
    table(h, &["Part", "Qty", "Role and function", "Source"]);
    for (part, count) in objects(&item["devices"]) {
        let chips: Vec<_> = rows(&c["assignments"])
            .filter(|a| a["device"] == *part || a["part"] == *part)
            .collect();
        let mut roles = BTreeSet::new();
        for chip in &chips {
            let role = if chip["function"] == chip["role"] {
                label(&chip["role"])
            } else {
                [chip["function"].as_str(), chip["role"].as_str()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            if !role.is_empty() {
                roles.insert(role);
            }
        }
        let src = chips
            .iter()
            .find_map(|a| a["source"].as_str())
            .map(Value::from)
            .unwrap_or_else(|| {
                rows(&r["allocation"]["catalog_profiles"])
                    .find(|d| d["part"] == *part)
                    .map_or(Value::Null, |d| d["source"].clone())
            });
        write!(
            h,
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(part),
            esc(&label(count)),
            esc(&roles.into_iter().collect::<Vec<_>>().join(" · ")),
            datasheet(&src)
        )?;
    }
    end_table(h);
    let conditions = item.get("operating_conditions").unwrap_or(&c["conditions"]);
    h.push_str("<h4>Operating conditions</h4>");
    if list(conditions).is_empty() {
        h.push_str("<p>Timing and electrical suitability require qualification.</p>");
    } else {
        bullets(h, conditions);
    }
    bullets(h, &item["outstanding"]);
    if let Some(scope) = c["logical_scope"].as_str() {
        write!(h, "<p>{}</p>", esc(scope))?;
    }
    for part in rows(&c["external_components"]) {
        write!(h, "<p>External component · {}</p>", esc(&display(part)))?;
    }
    if let Some(nets) = c["package_nets"].as_object().filter(|n| !n.is_empty()) {
        h.push_str("<details class='wiring'><summary>Physical wiring diagram</summary><p>Matching net labels are connected. Each NC terminal is open. Check the manufacturer’s package drawing for orientation.</p><div class='wiring-scroll'>");
        h.push_str(&package_diagram(nets, &c["assignments"]));
        h.push_str(
            "</div></details><details><summary>Package connections · numbered pins</summary>",
        );
        table(h, &["Signal", "Physical terminals"]);
        for (net, pins) in nets {
            row(h, &[net.clone(), list(pins).join(" · ")]);
        }
        end_table(h);
        h.push_str("</details>");
    }
    h.push_str("</div></details>");
    Ok(())
}
pub(super) fn discrete(h: &mut String, r: &Value) -> Result<()> {
    let s = &r["semiconductor_selection"];
    let ic = || rows(&s["specialist_ics"]).filter(|c| objects(&c["devices"]).next().is_some());
    let mut whole: Vec<_> = ic()
        .filter(|c| c["coverage"] == "CONDITIONAL_WHOLE")
        .collect();
    whole.sort_by_key(|c| c["packages"].as_u64());
    if whole.is_empty() {
        h.push_str(
            "<p>No complete discrete IC solution was identified under the modeled conditions.</p>",
        );
    } else {
        h.push_str("<p>Whole-circuit candidates cover the modeled outputs under the conditions listed for each assembly. Board timing and electrical qualification remain open.</p>");
    }
    for (i, item) in whole.iter().enumerate() {
        candidate(h, r, item, i == 0)?;
    }
    let partial: Vec<_> = ic()
        .filter(|c| c["coverage"] != "CONDITIONAL_WHOLE")
        .collect();
    if !partial.is_empty() {
        write!(
            h,
            "<details><summary>Partial implementations ({})</summary>",
            partial.len()
        )?;
        for item in partial {
            candidate(h, r, item, false)?;
        }
        h.push_str("</details>");
    }
    if rows(&s["functional_substitutions"])
        .chain(rows(&s["direct_product_checks"]))
        .next()
        .is_some()
    {
        h.push_str("<details><summary>Function-level alternatives and device mismatches</summary>");
        for item in rows(&s["functional_substitutions"]).chain(rows(&s["direct_product_checks"])) {
            let part = item["part"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| list(&item["devices"]).join(" + "));
            if part.is_empty() {
                continue;
            }
            write!(
                h,
                "<h4>{} {}</h4>",
                esc(&part),
                badge(item.get("classification").unwrap_or(&item["status"]))
            )?;
            bullets(h, &item["conditions"]);
            bullets(h, &item["host_changes"]);
            let cmp = &item["compared"];
            if item["count_or_capture_edge_differs"].is_boolean() || cmp.is_array() {
                table(h, &["Property", "BIO requirement", "Device"]);
                for (name, req, have) in [
                    ("Count edge", "required_count_edge", "count_edge"),
                    ("Capture edge", "required_capture_edge", "capture_edge"),
                ] {
                    if !item[req].is_null() {
                        row(h, &[name.into(), label(&item[req]), label(&cmp[have])]);
                    }
                }
                if item["missing_storage_clear"] == true {
                    row(
                        h,
                        &[
                            "Clear captured value".into(),
                            "Required".into(),
                            "No independent clear".into(),
                        ],
                    );
                }
                for check in rows(cmp) {
                    row(
                        h,
                        &[
                            label(&check["parameter"]),
                            display(&check["required"]),
                            display(&check["device"]),
                        ],
                    );
                }
                end_table(h);
            }
            h.push_str(&datasheet(&item["source"]));
        }
        h.push_str("</details>");
    }
    Ok(())
}
fn peripherals(a: &Value, c: &Value) -> String {
    let mut names = BTreeSet::new();
    for chip in rows(&c["assignments"]) {
        for k in ["peripheral", "instance", "timer", "resource"] {
            if let Some(s) = chip[k].as_str() {
                names.insert(s);
            }
        }
    }
    if let Some(s) = a["offload"].as_str() {
        names.insert(s);
    }
    if names.is_empty() {
        a["method"].as_str().unwrap_or("Unknown").to_owned()
    } else {
        names.into_iter().collect::<Vec<_>>().join(", ")
    }
}
fn clock_rate(v: &Value) -> String {
    let Some(hz) = v.as_u64() else {
        return unit(v, "Hz");
    };
    let (scale, suffix, places) = match hz {
        1_000_000.. => (1_000_000, "MHz", 6),
        1_000.. => (1_000, "kHz", 3),
        _ => return unit(v, "Hz"),
    };
    let fraction = format!("{:0places$}", hz % scale);
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        format!("{} {suffix}", hz / scale)
    } else {
        format!("{}.{fraction} {suffix}", hz / scale)
    }
}

#[derive(Default)]
struct PinBinding {
    target: Option<String>,
    board: Option<String>,
    physical: Option<String>,
}

fn pin_map(h: &mut String, config: &Value) {
    let mut pins = BTreeMap::<u64, PinBinding>::new();
    for assignment in rows(&config["assignments"]) {
        for pin in rows(&assignment["pin_bindings"]) {
            if let Some(n) = pin["bio_gpio"].as_u64() {
                let row = pins.entry(n).or_default();
                row.target = pin["port"].as_str().map(str::to_owned);
                row.physical = pin.get("physical_pin").filter(|v| !v.is_null()).map(label);
            }
        }
        for key in ["gpio_bio_to_package", "gpio_bio_to_pico"] {
            for (bio, mapped) in objects(&assignment[key]) {
                if let (Ok(n), Some(gpio)) = (bio.parse(), mapped.as_u64()) {
                    let row = pins.entry(n).or_default();
                    if key == "gpio_bio_to_package" {
                        row.target.get_or_insert_with(|| format!("GPIO{gpio}"));
                    } else {
                        row.board = Some(format!("GP{gpio}"));
                    }
                }
            }
        }
    }
    if pins.is_empty() {
        return;
    }
    h.push_str("<div class='pin-map'><h4>GPIO assignment</h4>");
    table(
        h,
        &[
            "BIO GPIO",
            "MCU GPIO / port",
            "Pico board GPIO",
            "Physical package pin",
        ],
    );
    for (n, p) in pins {
        row(
            h,
            &[
                format!("GPIO{n}"),
                p.target.unwrap_or("Unknown".into()),
                p.board.unwrap_or("—".into()),
                p.physical.unwrap_or("Unknown".into()),
            ],
        );
    }
    end_table(h);
    h.push_str("</div>");
}
pub(super) fn mcus(h: &mut String, r: &Value) -> Result<()> {
    let r = r.get("mcu_reassessment").unwrap_or(r);
    let s = &r["semiconductor_selection"];
    let allocation = &r["allocation"];
    let rate = source_rate(&s["requirements"]);
    write!(
        h,
        "<div class='rate'><label for='rate-input'>Required sampling rate</label> <input id='rate-input' type='number' min='0' step='any' placeholder='Unspecified' value='{}'> <select aria-label='Sample rate unit' id='rate-unit'><option value='1'>Hz</option><option value='1000'>kHz</option><option value='1000000'>MHz</option></select> <button id='rate-reset'>Reset</button> <label><input type='checkbox' id='rate-only'> Show only devices within modeled throughput</label><p id='rate-note' aria-live='polite'>{}</p></div>",
        rate.map_or(String::new(), |v| v.to_string()),
        if rate.is_some() {
            "Initial value from the source timing contract."
        } else {
            "Source sampling rate unknown. Enter a design assumption to screen candidates."
        }
    )?;
    h.push_str("<p>Cycle counts and ceiling describe the preferred implementation. CPU service is the fraction of the requested period spent servicing a sample; a busy-polling implementation reserves its core. These are model estimates. Hardware measurement: NOT_TESTED. The rate check considers all conditional implementations for that device. Rates are samples per second. Timer settings, phase, service latency and pin timing require separate checks.</p>");
    table(
        h,
        &[
            "Device / CPU",
            "Clock",
            "RAM / internal flash",
            "GPIO needed / available",
            "Preferred resources",
            "Cycles / sample",
            "Estimated samples/s",
            "CPU service / spare time",
            "Assessment at requested rate",
        ],
    );
    for (i, m) in rows(&s["microcontrollers"]).enumerate() {
        let a = m["preferred"]
            .as_u64()
            .and_then(|i| m["attempts"].get(i as usize))
            .unwrap_or(&Value::Null);
        let c = configuration(r, &a["configuration_index"]);
        let part = label(&m["part"]);
        let spec = &m["specifications"];
        // Match timer domains to a qualified attempt of this product and configuration.
        let mut grids = Vec::new();
        let mut clocks = Vec::new();
        let mut ceilings = BTreeSet::new();
        for attempt in rows(&m["attempts"]).filter(|a| a["conditional"] == true) {
            clocks.push(attempt["clock_hz"].as_u64());
            if let Some(v) = attempt["sample_ceiling_hz"].as_u64() {
                ceilings.insert(v);
            }
            for set in rows(&allocation["frequency_selection"]["settings"]) {
                let Some(choice) = set["choice"]
                    .as_u64()
                    .and_then(|i| allocation["prototype_choices"].get(i as usize))
                else {
                    continue;
                };
                if set["formula"] == "target clock / (integer DIV * integer counts)"
                    && choice["configuration_index"] == attempt["configuration_index"]
                    && choice["devices"].get(&part).is_some()
                {
                    grids.push(json!([
                        set["numerator"],
                        set["divider"],
                        set["counts_or_fitted_ohms"],
                        set["integer_sample_hz_envelope"],
                        attempt["sample_ceiling_hz"]
                    ]));
                }
            }
        }
        write!(
            h,
            "<tr class='mcu-row' data-status='{}' data-service-clock='{}' data-grids='{}' data-fraction='{}' data-preferred-ceiling='{}' data-conservative='{}' data-ceiling='{}'><td><a href='#mcu-{i}' class='product'><code>{}</code></a><small>{}</small></td>",
            esc(&label(&m["status"])),
            if clocks.iter().all(Option::is_some) {
                clocks
                    .into_iter()
                    .flatten()
                    .max()
                    .map_or(String::new(), |v| v.to_string())
            } else {
                String::new()
            },
            esc(&json!(grids).to_string()),
            a["cpu_service_fraction_per_hz"]
                .as_f64()
                .map_or(String::new(), |v| v.to_string()),
            a["sample_ceiling_hz"]
                .as_u64()
                .map_or(String::new(), |v| v.to_string()),
            a["service_screen"]["conservative_sample_hz"]
                .as_u64()
                .map_or(String::new(), |v| v.to_string()),
            ceilings.last().map_or(String::new(), u64::to_string),
            esc(&part),
            esc(&label(&spec["architecture"]))
        )?;
        cells(
            h,
            &[
                clock_rate(&a["clock_hz"]),
                format!(
                    "{} / {}",
                    unit(&spec["sram_bytes"], "B"),
                    unit(&spec["internal_flash_bytes"], "B")
                ),
                format!(
                    "{} / {}",
                    label(&s["requirements"]["known_gpio_count"]),
                    label(&m["gpio_capacity"])
                ),
                peripherals(a, c),
                label(&a["cycles"]),
                format!(
                    "{} · {}",
                    unit(&a["sample_ceiling_hz"], "samples/s"),
                    a["performance_basis"].as_str().unwrap_or("Timing open")
                ),
            ],
        );
        write!(
            h,
            "<td class='rate-load'>—</td><td>{}<small class='rate-result' aria-live='polite'></small></td></tr>",
            badge(&m["status"])
        )?;
    }
    end_table(h);
    for (i, m) in rows(&s["microcontrollers"]).enumerate() {
        write!(
            h,
            "<details id='mcu-{i}' class='device'><summary><code>{}</code> · implementation options</summary><div class='inset'><p>{} {}</p>",
            esc(&label(&m["part"])),
            esc(m["reason"].as_str().unwrap_or("")),
            esc(&label(&m["qualification"]))
        )?;
        for (idx, a) in rows(&m["attempts"]).enumerate() {
            let c = configuration(r, &a["configuration_index"]);
            write!(
                h,
                "<details {}><summary>{} · {}</summary>",
                if Some(idx as u64) == m["preferred"].as_u64() {
                    "open"
                } else {
                    ""
                },
                esc(&label(&a["method"])),
                if a["conditional"] == true {
                    "Conditional"
                } else if a["design_candidate"] == true {
                    "Design candidate"
                } else {
                    "Incomplete"
                }
            )?;
            table(h, &["Implementation", "Model"]);
            for (k, v) in [
                ("CPU work", display(&a["cpu_role"])),
                ("Peripheral work", peripherals(a, c)),
                ("CPU clocks per sample", label(&a["cycles"])),
                (
                    "Estimated worker code",
                    unit(&a["worker_code_reservation_bytes"], "B"),
                ),
                ("RAM reservation", unit(&a["ram_reservation_bytes"], "B")),
                (
                    "CPU fraction per Hz of sample rate",
                    label(&a["cpu_service_fraction_per_hz"]),
                ),
                ("Performance basis", display(&a["performance_basis"])),
                (
                    "CPU budget at source rate",
                    match a["service_screen"]["status"].as_str() {
                        Some("MEETS_ESTIMATE") => "Within the estimated service budget",
                        Some("VERIFY_OPTIMIZED_SCHEDULE") => {
                            "Fits the register schedule. Verify the compiled implementation"
                        }
                        Some("EXCEEDS_ESTIMATED_BUDGET") => {
                            "The evaluated schedule exceeds the available CPU cycles"
                        }
                        Some("INSUFFICIENT_FOR_THIS_CPU_SERVICE") => {
                            "Less than one CPU clock per sample at this clock setting"
                        }
                        _ => "Unknown",
                    }
                    .into(),
                ),
                ("Selection reason", display(&a["reason"])),
                ("Conditions", display(&a["conditions"])),
                ("Remaining work", display(&a["unassigned"])),
            ] {
                row(h, &[k.into(), v]);
            }
            end_table(h);
            let model = if c["partition_estimate"]["cycles"].is_object() {
                &c["partition_estimate"]
            } else {
                &c["internal_cpu_model"]
            };
            if model["cycles"].is_object() {
                table(
                    h,
                    &[
                        "Offline full service (cycles)",
                        "Register schedule",
                        "SRAM-slot schedule",
                    ],
                );
                for (key, name) in [
                    ("operators_and_masks", "Operations and masks"),
                    (
                        "operand_state_and_temporary_access",
                        "State and temporaries",
                    ),
                    ("pin_mapping", "Pin mapping"),
                    ("gpio_and_publication", "GPIO and publication"),
                    ("timer_poll_clear_and_rearm", "Timer and rearm"),
                    ("accelerator_service", "Accelerator service"),
                ] {
                    row(
                        h,
                        &[
                            name.into(),
                            label(&model["cycles"][key]),
                            label(&model["conservative"]["cycles"][key]),
                        ],
                    );
                }
                end_table(h);
                write!(
                    h,
                    "<p>{} {} {}</p>",
                    esc(&label(&model["instruction_fetch_scenario"])),
                    esc(&label(&model["conditions"])),
                    datasheet(&model["instruction_timing_source"])
                )?;
                for scenario in rows(&model["clock_comparison"]) {
                    write!(
                        h,
                        "<p>{} · {} · {}. {}</p>",
                        match scenario["basis"].as_str() {
                            Some("common_hz") => "Equal-clock comparison",
                            Some("standard_hz") => "Standard service clock",
                            Some("rated_hz") => "Rated clock at specified supply",
                            Some("elevated_hz") => "Rated clock at elevated supply",
                            _ => "Clock scenario",
                        },
                        clock_rate(&scenario["clock_hz"]),
                        unit(&scenario["estimated_samples_per_second"], "samples/s"),
                        esc(&label(&scenario["conditions"]))
                    )?;
                }
            }
            pin_map(h, c);
            h.push_str("</details>");
        }
        for compiled in rows(&m["compiled_services"]) {
            let estimate = &compiled["analysis"]["conditional"];
            write!(
                h,
                "<p>Linked SRAM worker and SysTick dispatch · {} · {} · {}. {}</p>",
                clock_rate(&compiled["clock_hz"]),
                unit(&estimate["minimum_period_clocks"], "cycles/sample"),
                unit(&estimate["maximum_estimated_sampling_hz"], "samples/s"),
                esc(&label(&estimate["conditions"]))
            )?;
        }
        h.push_str(&datasheet(&m["source"]));
        h.push_str("</div></details>");
    }
    let bands = &allocation["frequency_selection"]["bands"];
    if rows(bands).next().is_some() {
        h.push_str("<details><summary>Operating frequency bands</summary>");
        table(
            h,
            &[
                "Requested samples/s (inclusive)",
                "Eligible products before exact timer checks",
            ],
        );
        for b in rows(bands) {
            let devices = rows(&b["objectives"]["eligible"])
                .filter_map(Value::as_u64)
                .flat_map(|i| {
                    objects(&allocation["prototype_choices"][i as usize]["devices"])
                        .map(|(p, _)| p.clone())
                })
                .collect::<BTreeSet<_>>();
            row(
                h,
                &[
                    format!(
                        "{} – {}",
                        label(&b["sample_hz_min"]),
                        b["sample_hz_max"]
                            .as_u64()
                            .map_or("∞".into(), |n| n.to_string())
                    ),
                    if devices.is_empty() {
                        "None".into()
                    } else {
                        devices.into_iter().collect::<Vec<_>>().join(", ")
                    },
                ],
            );
        }
        end_table(h);
        h.push_str("</details>");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_exact_clock_units_without_rounding() {
        for (hz, text) in [
            (999, "999 Hz"),
            (1000, "1 kHz"),
            (32768, "32.768 kHz"),
            (120000000, "120 MHz"),
            (120000001, "120.000001 MHz"),
        ] {
            assert_eq!(clock_rate(&json!(hz)), text);
        }
        assert_eq!(clock_rate(&Value::Null), "Unknown");
    }

    #[test]
    fn keeps_board_gp_separate_from_chip_gpio_and_pin_number() {
        let mut html = String::new();
        pin_map(
            &mut html,
            &json!({"assignments":[{"gpio_bio_to_package":{"7":24,"9":25},"gpio_bio_to_pico":{"7":26,"10":27}}]}),
        );
        assert!(html.contains("<td>GPIO7</td><td>GPIO24</td><td>GP26</td><td>Unknown</td>"));
        assert!(html.contains("<td>GPIO9</td><td>GPIO25</td><td>—</td><td>Unknown</td>"));
        assert!(html.contains("<td>GPIO10</td><td>Unknown</td><td>GP27</td><td>Unknown</td>"));
    }
}
