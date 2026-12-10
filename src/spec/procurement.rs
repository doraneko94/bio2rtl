//! Prototype comparisons retain the scope and units of each timing and cost model.
use super::*;

fn integer_rate(rate: &Value) -> Option<u64> {
    rate["numerator"]
        .as_u64()?
        .checked_div(rate["denominator"].as_u64()?)
}

pub(super) fn assess(solutions: &mut Value, graph: &FunctionGraph, source: &Value) {
    for field in ["configurations", "linked_services"] {
        for c in solutions
            .get_mut(field)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            // Residual high-level features can coexist with a complete independently
            // extracted update cone. Feature-only placements need every output covered.
            let full_cone = graph.kernel.is_some()
                && (c["internal_cpu_model"].is_object()
                    || c["elf"].is_object()
                    || c["implementation"] == partition::METHOD
                    || c["logical_scope"].is_string()
                    || c["assignments"][0]["capture"].is_object());
            let covered = (source["sampled_semantics_available"] == true && full_cone)
                || source["all_outputs_recognized"] == true;
            let assigned =
                c["unassigned"].as_array().is_some_and(Vec::is_empty) || c["elf"].is_object();
            let screen = assigned
                && covered
                && source["sample_contract_applicable"] == true
                && c["status"] != "NO MATCH"
                && c["package_paths"]["zero_skew_hold_closed"] != false;
            c["assessment"] = json!({"semantic_scope":source["semantic_scope"],"sampled_semantics":source["sampled_semantics_available"],
                "startup":source["startup"],"initialized_output_coverage":covered && assigned,"resources_assigned":assigned,
                "throughput_screen_eligible":screen,"period_setting":"See frequency_selection.configured_source for the exact divider test",
                "electrical":"NOT_TESTED","comparable_priced_bom":c["assembly_components_price"][0]["comparable_basket"].is_string()});
        }
    }
    solutions["best_observed"] =
        pricing::shortlist(solutions["configurations"].as_array().unwrap()).into();
}

pub(super) fn choices(solutions: &Value, contract: &Value, graph: &FunctionGraph) -> Vec<Value> {
    let features = &graph.features;
    let mut rows = Vec::new();
    let configs = solutions["configurations"].as_array().into_iter().flatten();
    for c in solutions["linked_services"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(configs)
    {
        if c["unassigned"].as_array().is_some_and(|v| !v.is_empty()) {
            continue;
        }
        let mode = &c["implementation"];
        let path = c
            .pointer("/linked_port/conditional")
            .unwrap_or(&c["path_analysis"]["conditional"]);
        let model = &c["internal_cpu_model"];
        let internal = model["maximum_estimated_sampling_hz"].is_u64()
            && !path["maximum_estimated_sampling_hz"].is_u64();
        let package = &c["package_paths"];
        let timing = &c["timing"];
        let (rate, timing_basis) = if c["elf"].is_object() {
            (
                path["maximum_estimated_sampling_hz"].as_u64(),
                "Linked SRAM service, GPIO and SysTick",
            )
        } else if internal {
            (
                model["maximum_estimated_sampling_hz"].as_u64(),
                "SDK-free CPU operation estimate: scheduled work, GPIO and timer polling",
            )
        } else if mode == "Timer-paced CPU on a single GPIO port" {
            (
                path["maximum_estimated_sampling_hz"].as_u64(),
                "Linked timer-flag, GPIO and worker when port packs are supplied",
            )
        } else if c["status"] == "CONDITIONAL MATCH" && timing["ticks_per_sample_range"].is_array()
        {
            (
                timing["timer_tick_hz"]
                    .as_u64()
                    .and_then(|v| v.checked_div(timing["ticks_per_sample_range"][0].as_u64()?)),
                "Hardware PWM timers with common enable and integer ticks per BIO sample",
            )
        } else if package.is_object() {
            (
                package["maximum_estimated_sampling_hz"].as_u64(),
                if package["zero_skew_hold_closed"] == false {
                    "Hold margin below zero; lowering the sample clock cannot close this path"
                } else if package["status"] == "UNKNOWN" {
                    "Package path data incomplete"
                } else if package["pwm_pio_ceiling_hz"].is_u64() {
                    "PWM and PIO ceiling checked against the external sample and publication paths"
                } else {
                    "Pin-path setup, hold and oscillator tuning under stated loads"
                },
            )
        } else if c["status"] == "CONDITIONAL MATCH" && timing["rate_max_hz"].is_object() {
            (
                integer_rate(&timing["rate_max_hz"]),
                "Discrete hardware settings; synchronized inputs, ideal clock",
            )
        } else if mode == partition::METHOD || mode == "CPU sampled transfer with PWM wrap polling"
        {
            (None, "PWM flag polling; full service deadline open")
        } else {
            continue;
        };
        let bytes = c["payload_to_accelerators_bytes"]
            .as_u64()
            .or(c["service_path"]["interprocessor_or_accelerator_payload_bytes"].as_u64());
        let cpu = if c["elf"].is_object() || mode == "Timer-paced CPU on a single GPIO port" {
            Some(1)
        } else {
            c["cpu_calls_per_sample"]
                .as_u64()
                .or(c["cpu_interventions_after_start"].as_u64())
                .or_else(|| c["package_conditions"].is_object().then_some(0))
        };
        let terms = c["assembly_components_price"]
            .as_array()
            .and_then(|v| v.first());
        let module = &c["module_offer"];
        let partial_cost = c["listed_board_items_price"]
            .as_array()
            .and_then(|v| v.first());
        let quote = if let Some(q) = terms {
            json!({"scope":"ICs and passives","micros":q["component_subtotal_micros"],"quantity_per_sku":q["purchase_quantity_per_part"],"basis":q["basis"],"basket":q["comparable_basket"],"retrieved":q["retrieved"],"currency":q["currency"]})
        } else if let Some(q) = partial_cost {
            json!({"scope":"Listed parts excluding reset source","micros":q["component_subtotal_micros"],"quantity_per_sku":q["purchase_quantity_per_part"],"basis":q["basis"],"basket":q["comparable_basket"],"retrieved":q["retrieved"],"currency":q["currency"]})
        } else if module.is_object() {
            json!({"scope":"Assembled module","micros":module["unit_price_micros"],"quantity_per_sku":module["quantity"],"basis":module["basis"],"retrieved":module["retrieved"],"currency":module["currency"]})
        } else {
            Value::Null
        };
        let q = contract["quantum_divider_raw"]
            .as_u64()
            .filter(|n| *n >= 65536 && n % 65536 == 0)
            .map(|n| n / 65536);
        let origin = contract["instruction_clock_hz"].as_u64();
        let bio_limit = rate.and_then(|r| r.checked_mul(q?));
        let rate_fit = path["under_budget_at_configured_period"]
            .as_bool()
            .filter(|_| origin.is_some() && q.is_some())
            .or_else(|| {
                if internal {
                    let cycles = model["estimated_period_cycles"].as_u64()?;
                    Some(
                        u128::from(q?) * u128::from(model["clock_hz"].as_u64()?)
                            >= u128::from(origin?) * u128::from(cycles),
                    )
                } else {
                    Some(bio_limit? >= origin?)
                }
            });
        let assessment = &c["assessment"];
        let screen = assessment["throughput_screen_eligible"] == true;
        let (position, priority) = match (rate_fit, rate) {
            _ if package["zero_skew_hold_closed"] == false => {
                (4, "Hold closure requires a board change or measured delay")
            }
            _ if !screen => (5, "Source scope or implementation constraints unresolved"),
            _ if timing["source_setting_exact"] == false => {
                (3, "Recovered period cannot be set on this timer grid")
            }
            (Some(false), _) => (3, "Configured sample rate exceeds modeled capacity"),
            (Some(true), Some(_)) => (0, "Source sample throughput covered"),
            (_, Some(_)) => (1, "Quantified prototype"),
            _ => (2, "Service timing open"),
        };
        let advice = if package["zero_skew_hold_closed"] == false {
            "Correct the limiting hold path before prototyping at this clock skew"
        } else if !screen {
            "Inspect unresolved source coverage, resources and sampling conditions"
        } else if timing["source_setting_exact"] == false {
            "Consider a different timebase for the recovered host period"
        } else if rate_fit == Some(false) {
            "This service would miss the configured deadline; inspect faster implementations"
        } else if rate_fit == Some(true) && bytes == Some(0) {
            "Prototype for the specified sample throughput; dedicated CPU, no accelerator exchange"
        } else if cpu == Some(0) && rate.is_some() {
            "Autonomous after setup; candidate when CPU availability matters"
        } else if c["elf"].is_object() && rate.is_some() {
            "Prototype for sampled logic within the modeled CPU rate"
        } else if mode == partition::METHOD {
            "Consider for resource tradeoffs; FIFO and service time open"
        } else {
            "Compare the listed resources and outstanding timing conditions"
        };
        let nominal = [
            &timing["nominal_hz"],
            &package["nominal_installed_rate_hz"],
            &timing["sample_rate"],
            &c["settings"]["configured_sample_hz"],
        ]
        .into_iter()
        .find(|r| integer_rate(r).is_some());
        let outputs:Vec<_>=features.iter().filter_map(|(id,f)|{
            let ev=&f.evidence;
            let ticks=ev["period_ticks"].as_u64().or_else(||ev["quantum_period_ticks"].as_str()?.parse::<u64>().ok()).filter(|n|*n>0)?;
            Some(json!({"function":id,"period_samples":ticks,"frequency_at_capacity_hz":rate.map(|r|json!({"numerator":r,"denominator":ticks})),
            "configured_hz":nominal.map(|n|json!({"numerator":n["numerator"],"denominator":u128::from(n["denominator"].as_u64().unwrap())*u128::from(ticks)})),
            "duty_step_if_pwm": (f.kind==Kind::ConfiguredPwm).then_some(json!({"numerator":1,"denominator":ticks}))}))
        }).collect();
        rows.push((position, json!({"devices":c["devices"],"architecture":if c["external_wiring"].is_array() {"MCU and external logic"} else if package.is_object() {"Discrete packages"} else {"MCU"},"method":mode,"advice":advice,"variant":c.get("timing_variant").unwrap_or(&c["partition_mode"]),"selection_basis":priority,
            "modeled_sample_ceiling_hz":rate,"timing_basis":timing_basis,
            "configured_period_counts":c["settings"]["reload"].as_u64().map(|r|r+1).or(timing["counts"].as_u64()),
            "nominal_timebase_hz":nominal,
            "source_throughput_ceiling_hz_per_quantum_clock":rate,
            "source_clock_ceiling_hz":bio_limit,"throughput_margin_ratio":origin.zip(bio_limit).filter(|(hz,_)|*hz>0)
                .map(|(hz,lim)|json!({"numerator":lim,"denominator":hz})),
            "component_quote":quote,"prices":{"ic_subtotals":c["price"],"production_bom":terms,"partial_board_subtotal":partial_cost,"partial_board_scope":c["listed_board_items_scope"],"prototype_module":c["module_offer"],"outstanding_components":c["production_bom_requirements"]},
            "package_paths":package,"performance":{
                "sampling_hz":rate,"periodic_outputs":outputs,"evidence":if rate.is_none(){"UNEVALUATED"}else if internal{"OPERATION_ESTIMATE"}else if path.is_object(){"LINKED_CONDITIONAL_ESTIMATE"}else if package.is_object(){"CONDITIONAL_ESTIMATE"}else{"IMPLEMENTATION_MODEL"},
                "same_polarity_event_hz_ideal_upper":rate.map(|v|v/2),
                "event_limit_scope":"One high and one low observation per cycle. Asynchronous pulses require an aperture and jitter budget.",
                "configured_max_observation_gap_ticks":c.pointer("/path_analysis/sampling_window/configured_max_input_detection_gap_ticks").cloned().or_else(||Some(json!(timing["counts"].as_u64()?.checked_add(path["minimum_period_clocks"].as_u64()?-1)?))).filter(|_|path["under_budget_at_configured_period"]==true),
                "wrap_to_work_complete_ns_upper":path["work_and_dispatch_ns_ceiling"],"sample_clock_hz":timing["timer_tick_hz"].as_u64().or(c["settings"]["clock_hz"].as_u64().or(timing["clock_hz"].as_u64()).or(timing["clk_sys_hz"].as_u64())),
                "digital_sample_to_publication_ps":timing["logical_sample_to_publication_ps"],"publication_skew_instruction_cycles":timing["output_skew_instruction_cycles"],
                "oscillator_or_timer_step":timing["sample_rate_hz"],"hardware_period_counts_range":timing.get("period_counts_range").unwrap_or(&timing["ticks_per_sample_range"]),"hardware_divider_range":timing["integer_div_range"],
                "external_sample_aperture":{"setup_ps":package["input_setup_ps"],"hold_ps":package["input_hold_ps"]},
                "published_pad_from_clock_max_ps_under_load":package["clock_to_published_pad_max_ps"],
                "period_counts":path["discrete_period_counts"],"sample_period_step_ticks":path["discrete_period_counts"].is_array().then_some(1),
                "guaranteed_pad_event_hz":null,"output_skew_measured_ns":null,"minimum_high_low_at_pads_ns":null
            },"cpu_payload_bytes_per_update":bytes,
            "cpu_service_per_sample":cpu,"logic_scope":"Initialized sampled recurrence or declared hardware template",
            "resource_scope":c["resources"].as_str().unwrap_or("See assignments and pin map"),
            "absolute_pad_equivalence":"UNKNOWN","electrical_qualification":"NOT_TESTED","hardware":"NOT_TESTED",
            "firmware":c["uf2"].get("path").or(c.pointer("/linked_port/elf")).or(c.get("program")).or(c.get("pico_sdk_startup_c")),
            "configured_period_meets_conditional_budget":path["under_budget_at_configured_period"]})));
        let row = &mut rows.last_mut().unwrap().1;
        if package.is_null() && timing["output_skew_instruction_cycles"] == 0 {
            row["digital_publication_delta_ps"] =
                timing["digital_publication_delta_from_simultaneous_BIO_sample_ps"].clone();
        }
        if internal {
            row["configured_period_meets_conditional_budget"] = json!(rate_fit);
            row["performance"]["period_counts"] = model["counts_range"].clone();
            row["performance"]["hardware_divider_range"] = model["divider_range"].clone();
        }
        row["estimated_period_cycles"] = if internal {
            model["estimated_period_cycles"].clone()
        } else {
            path["minimum_period_clocks"].clone()
        };
        row["assessment"] = assessment.clone();
        row["assessment"]["speed_evidence"] = row["performance"]["evidence"].clone();
        row["assessment"]["speed_at_source_period"] = json!(rate_fit);
        row["configuration_status"] = c["status"].clone();
        row["source_period_fit"] = timing["uniform_period_match"].clone();
        row["nearest_inexact_setting"] = timing["nearest_inexact_setting"].clone();
        row["model_conditions"] = if internal {
            model["conditions"].clone()
        } else {
            path["conditions"].clone()
        };
    }
    // Distinct tiers first; within a tier prefer fewer ICs, then the larger
    // modeled sample capacity. Cost comparisons retain their purchasing terms.
    rows.sort_by_key(|(position, row)| {
        (
            *position,
            row["devices"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(_, v)| v.as_u64())
                .sum::<u64>(),
            std::cmp::Reverse(row["modeled_sample_ceiling_hz"].as_u64()),
        )
    });

    let mut rows: Vec<_> = rows.into_iter().map(|(_, row)| row).collect();
    // Compare throughput only within the same device set and observation unit.
    // Preserve ties and retain alternatives with uncharacterized FIFO or MMIO waits.
    let mut best = BTreeMap::<String, u64>::new();
    for r in &rows {
        if let Some(rate) = r["modeled_sample_ceiling_hz"].as_u64() {
            let old = best.entry(r["devices"].to_string()).or_default();
            *old = (*old).max(rate);
        }
    }
    let mut terms_count = BTreeMap::new();
    let mut lowest = BTreeMap::<(String, String, String, String, String), u64>::new();
    let cost_key = |q: &Value| {
        (
            q["scope"].to_string(),
            q["currency"].to_string(),
            q["quantity_per_sku"].to_string(),
            q.get("basket")
                .filter(|v| v.is_string())
                .unwrap_or(&q["basis"])
                .to_string(),
            q["retrieved"].to_string(),
        )
    };
    // Among deadline-qualified alternatives with the same chip count and
    // purchasing basis, prefer lower component spend. Preserve ordering across
    // incomparable scopes, including modules and incomplete reset circuits.
    let mut cohorts = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        let q = &r["component_quote"];
        if r["selection_basis"] == "Source sample throughput covered"
            && q["scope"] == "ICs and passives"
            && (q["basket"].is_string() || q["basis"] != "Mixed purchasing terms; see each line")
            && q["micros"].is_u64()
        {
            let count = r["devices"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(Value::as_u64)
                .sum::<u64>();
            cohorts
                .entry((count, cost_key(q)))
                .or_insert_with(Vec::new)
                .push(i);
        }
    }
    for indices in cohorts.values().filter(|v| v.len() > 1) {
        let mut offers: Vec<_> = indices.iter().map(|i| rows[*i].clone()).collect();
        offers.sort_by_key(|r| {
            (
                r["component_quote"]["micros"].as_u64(),
                std::cmp::Reverse(r["modeled_sample_ceiling_hz"].as_u64()),
            )
        });
        for (i, offer) in indices.iter().zip(offers) {
            rows[*i] = offer;
        }
    }
    for r in &rows {
        let q = &r["component_quote"];
        if let Some(n) = q["micros"].as_u64() {
            terms_count
                .entry(cost_key(q))
                .or_insert_with(BTreeSet::new)
                .insert(r["devices"].to_string());
            let v = lowest.entry(cost_key(q)).or_insert(n);
            *v = (*v).min(n);
        }
    }
    for r in &mut rows {
        let q = &r["component_quote"];
        r["lowest_listed_cost_on_same_terms"] = json!(
            terms_count.get(&cost_key(q)).is_some_and(|g| g.len() > 1)
                && (q["basket"].is_string()
                    || q["basis"] != "Mixed purchasing terms; see each line")
                && q["micros"]
                    .as_u64()
                    .is_some_and(|n| Some(&n) == lowest.get(&cost_key(q)))
        );
        let rate = r["modeled_sample_ceiling_hz"].as_u64();
        r["highest_modeled_sample_ceiling_on_this_device"] =
            json!(rate.is_some_and(|n| Some(&n) == best.get(&r["devices"].to_string())));
    }
    rows
}
