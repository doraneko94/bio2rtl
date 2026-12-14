//! Product screening over the functional graph, existing allocations and catalog.
//! A conditional design has an identified implementation and explicit open checks.
mod directional;
use super::*;

fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn requirements(r: &Value) -> Value {
    let g = &r["functions"];
    let event = &g["evidence"]["event_relation"];
    let c = g
        .get("circuits")
        .unwrap_or(&g["evidence"]["retired_read_circuits"]);
    let mut inputs: BTreeSet<u64> = rows(&r["sampled_gpio"]["inputs"])
        .filter_map(Value::as_u64)
        .collect();
    let mut outputs: BTreeSet<u64> = rows(&r["sampled_gpio"]["outputs"])
        .filter_map(Value::as_u64)
        .collect();
    if r["sampled_gpio"].is_null() {
        // Retired-read transfers may have a well-defined pad cone even when
        // the next Quantum boundary cannot be reached at a fixed cadence.
        for net in c["nets"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .filter(|n| n["op"] == "sample")
        {
            if let Some(mask) = net["variable_mask"].as_u64() {
                inputs.extend((0..32).filter(|b| mask & (1 << b) != 0));
            }
        }
        if let Some(mask) = c["pad_enable"].as_u64() {
            outputs.extend((0..32).filter(|b| mask & (1 << b) != 0));
        }
    }
    for edge in rows(&event["detectors"]) {
        inputs.extend(edge["input_bit"].as_u64());
        inputs.extend(rows(&edge["qualifiers"]).filter_map(|q| q["bit"].as_u64()));
    }
    for f in g["features"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        inputs.extend(f["input"].as_u64());
        inputs.extend(
            rows(&f["evidence"]["external_input_trials"])
                .filter_map(|p| p["released_gpio"].as_u64()),
        );
        outputs.extend(
            f["outputs"]
                .as_object()
                .into_iter()
                .flat_map(|o| o.keys())
                .filter_map(|k| k.parse::<u64>().ok()),
        );
    }
    let pads: Vec<_> = rows(&r["allocation"]["event_pad_interface"]["pads"])
        .filter(|p| p["driver"] != "input only")
        .collect();
    outputs.extend(pads.iter().filter_map(|p| p["bit"].as_u64()));
    let directional = directional::interface(r, &inputs).map(|(pins, modes)| {
        outputs.extend(pins);
        modes
    });
    let mut internal = 0u64;
    let mut state = Vec::new();
    let masks = g["features"]
        .as_object()
        .filter(|f| f.len() == 1)
        .and_then(|f| f.values().next()?["evidence"]["variable_masks"].as_object());
    let mut raw_internal = 0;
    let mut bounded = true;
    let mut operations = BTreeMap::<String, usize>::new();
    if let Some(nets) = c["nets"].as_object() {
        for n in nets.values() {
            *operations
                .entry(n["op"].as_str().unwrap_or("unknown").into())
                .or_default() += 1;
        }
        for s in rows(&c["storage"]) {
            let n = &c["nets"][s["d"].to_string()];
            let raw_kept = (s["retained_mask"].as_u64().unwrap_or(0)
                & s["variable_mask"].as_u64().unwrap_or(0))
            .count_ones();
            let bound = rows(&g["evidence"]["word_transfer"]["initialized_state_bounds"])
                .find(|b| b["word"] == s["word"]);
            let kept = bound
                .and_then(|b| b["maximum"].as_u64())
                .map_or(raw_kept, |hi| raw_kept.min(64 - hi.leading_zeros()));
            let span = 64
                - (n["variable_mask"].as_u64().unwrap_or(0)
                    | n["fixed_ones"].as_u64().unwrap_or(0))
                .leading_zeros();
            if s["role"] == "internal" {
                internal += u64::from(kept);
            }
            state.push(json!({"word":s["word"],"role":s["role"],"retained_bits":kept,"observable_variable_bits":raw_kept,"initialized_bound":bound,"d_expression_span_bits":span,"initial":s["initial"]}));
        }
    } else if let Some(regs) = r["architecture"]["fsmd"]["registers"].as_object() {
        for (id, s) in regs {
            let kept = masks.and_then(|m| m.get(id)?.as_u64()).map(u64::count_ones);
            if !matches!(id.as_str(), "G_DATA" | "G_DIR") {
                raw_internal += s["width"].as_u64().unwrap_or(0);
                bounded &= kept.is_some();
                internal += u64::from(kept.unwrap_or(0));
            }
            state.push(json!({"register":id,"architectural_bits":s["width"],"retained_bits":kept,"reset":s["reset"]}));
        }
        for n in rows(&r["architecture"]["fsmd"]["words"]) {
            if let Some(op) = n.get(1).and_then(Value::as_str).filter(|_| n[0] == "OP") {
                *operations.entry(op.into()).or_default() += 1;
            }
        }
    }
    json!({"input_pins":inputs,"output_pins":outputs,"known_gpio_count":inputs.union(&outputs).count(),
        "gpio_scope":if r["sampled_gpio"].is_object(){"fixed-direction observable cone"}else{"observed event, data and enable ports; additional unobserved inputs are open"},
        "directional_pads":directional,"driven_pad_modes":pads,"bio_image_bytes":r["bio_image_bytes"],"state":state,"packed_snapshot_bytes":{"input_once":inputs.len().div_ceil(8),"output_data_once":outputs.len().div_ceil(8),"scope":"One packed snapshot of each observed direction. Native alignment, output enable, double buffering and stack depend on the design."},
        "event_architectural_internal_width":(raw_internal>0).then_some(raw_internal),
        "event_variable_bits_including_gpio_and_history":masks.map(|m|m.values().filter_map(Value::as_u64).map(u64::count_ones).sum::<u32>()),
        "event_variable_masks":masks,"internal_state_bits":(!state.is_empty() && bounded).then_some(internal),"operations":operations,
        "storage_scope":"Retained variable bits of the recovered representation. GPIO publication registers are listed separately. D-expression span includes current input and fixed high bits; native MCU storage includes temporaries.",
        "timebase":r["architecture"]["sample_contract"],"event_classes":r["architecture"]["fsmd"]["classes"].as_object().map(|o|o.len())})
}

/// Evaluate the service schedule separately from routing and integer timer membership.
fn budget_screen(model: &Value, period: &Value) -> Value {
    let cycles = model["estimated_period_cycles"].as_u64();
    let hz = model["clock_hz"].as_u64().filter(|v| *v > 0);
    let timing = period["denominator"]
        .as_u64()
        .filter(|v| *v > 0)
        .zip(period["numerator"].as_u64().filter(|v| *v > 0));
    let budget = cycles.zip(hz).zip(timing);
    let fits = |cycles: u64, hz: u64, (rate, duration): (u64, u64)| {
        u128::from(cycles) * u128::from(rate) <= u128::from(hz) * u128::from(duration)
    };
    let status = match budget {
        Some(((_, hz), rate)) if !fits(1, hz, rate) => "INSUFFICIENT_FOR_THIS_CPU_SERVICE",
        Some(((cost, hz), rate)) if !fits(cost, hz, rate) => "EXCEEDS_ESTIMATED_BUDGET",
        Some(((_, hz), rate))
            if model["conservative"]["estimated_period_cycles"]
                .as_u64()
                .is_some_and(|v| !fits(v, hz, rate)) =>
        {
            "VERIFY_OPTIMIZED_SCHEDULE"
        }
        Some(_) => "MEETS_ESTIMATE",
        None => "UNDETERMINED",
    };
    let fraction = budget
        .map(|((c, hz), (rate, duration))| c as f64 * rate as f64 / (hz as f64 * duration as f64));
    json!({"status":status,"service_fraction":fraction,"spare_fraction":fraction.map(|v|1.-v),
        "memory_reservation_fits":model["worker_memory_fits"],"conservative_cycles":model["conservative"]["estimated_period_cycles"],
        "conservative_sample_hz":model["conservative"]["maximum_estimated_sampling_hz"],
        "electrical_timing":"UNVERIFIED","hardware":"NOT_TESTED"})
}

fn product(r: &Value, req: &Value, d: &Value) -> Value {
    let a = &r["allocation"];
    let part = d["part"].as_str().unwrap();
    let ram = d["silicon"]["sram_bytes"].as_u64();
    let pins = req["known_gpio_count"].as_u64();
    let mut attempts = Vec::new();
    let mut partition_bindings = BTreeSet::new();
    let reference = rows(&a["configurations"])
        .find(|c| {
            c["devices"].get(part).is_some()
                && c["internal_cpu_model"]["estimated_period_cycles"].is_number()
        })
        .map(|c| &c["internal_cpu_model"]);
    for entry in rows(&r["placements"]["microcontrollers"]) {
        let i = entry["configuration"].as_u64().unwrap() as usize;
        let c = &a["configurations"][i];
        if !c["devices"]
            .as_object()
            .is_some_and(|v| v.contains_key(part))
        {
            continue;
        }
        let model = &c["internal_cpu_model"];
        let choice = rows(&a["prototype_choices"])
            .find(|p| p["configuration_index"].as_u64() == Some(i as u64));
        let rate = choice.and_then(|p| p["modeled_sample_ceiling_hz"].as_u64());
        let reason = if model["worker_memory_fits"] == false
            || model["worker_ram_reservation_bytes"]
                .as_u64()
                .zip(ram)
                .is_some_and(|(used, capacity)| used >= capacity)
        {
            Some("Worker reservation exceeds the modeled memory budget")
        } else if c["status"] == "NO MATCH"
            || choice.is_some_and(|p| {
                p["configured_period_meets_conditional_budget"] == false
                    || p["selection_basis"] == "Recovered period cannot be set on this timer grid"
            })
        {
            Some("The modeled implementation misses a source timing or functional requirement")
        } else if c["assessment"]["initialized_output_coverage"] != true
            || c["assessment"]["resources_assigned"] != true
        {
            Some("Required behavior or a resource remains unassigned")
        } else {
            None
        };
        let configured = &a["frequency_selection"]["configured_source"];
        let exact_setting = !configured.is_object()
            || rows(&configured["eligible"])
                .filter_map(Value::as_u64)
                .any(|j| {
                    a["prototype_choices"][j as usize]["configuration_index"].as_u64()
                        == Some(i as u64)
                });
        let acceptable = reason.is_none()
            && exact_setting
            && (rate.is_some() && c["assessment"]["throughput_screen_eligible"] == true
                || r["functions"]["model"] == "Recovered digital event relation"
                    && rows(&c["assignments"]).next().is_some());
        if c["partition_mode"].is_string()
            && !partition_bindings.insert((c["devices"].to_string(), c["assignments"].to_string()))
        {
            continue;
        }
        let priced = &c["partition_estimate"];
        let autonomous = c["cpu_interventions_after_start"] == 0
            || rows(&c["assignments"]).next().is_some()
                && rows(&c["assignments"]).all(|v| v["cpu_interventions_after_start"] == 0);
        let execution = if !c["partition_mode"].is_null() {
            "PERIPHERAL_AND_CPU"
        } else if autonomous
            && c["assessment"]["initialized_output_coverage"] == true
            && c["assessment"]["resources_assigned"] == true
        {
            "PERIPHERAL_ONLY"
        } else if model["estimated_period_cycles"].is_number() {
            "CPU_DATAPATH"
        } else {
            "UNEVALUATED"
        };
        let method = c["implementation"]
            .as_str()
            .unwrap_or("Allocated peripheral channels");
        let method = c["partition_mode"]
            .as_str()
            .map_or_else(|| method.to_string(), |mode| format!("{method} ({mode})"));
        let source_period = &r["functions"]["evidence"]["sample_contract"]["sample_period_seconds"];
        let deadline_ok = source_period.is_null()
            || priced["clock_hz"]
                .as_u64()
                .and_then(|hz| super::pico_service::sample_counts(source_period, hz).ok())
                .zip(priced["estimated_period_cycles"].as_u64())
                .is_some_and(|((clocks, _), cost)| cost < clocks);
        let partition_feasible = deadline_ok
            && priced["worker_memory_fits"] == true
            && c["assessment"]["resources_assigned"] == true
            && c["assessment"]["initialized_output_coverage"] == true
            && c["status"] != "NO MATCH";
        let budget = if priced["estimated_period_cycles"].is_number() {
            priced
        } else {
            model
        };
        let linked = &c["linked_port"]["conditional"];
        let linked_budget = json!({"estimated_period_cycles":linked["minimum_period_clocks"],"clock_hz":c["timing"]["clock_hz"],"worker_memory_fits":model["worker_memory_fits"]});
        let budget = if linked["minimum_period_clocks"].is_number() {
            &linked_budget
        } else {
            budget
        };
        let screen = budget_screen(budget, source_period);
        let review = screen["status"] == "EXCEEDS_ESTIMATED_BUDGET"
            && c["assessment"]["initialized_output_coverage"] == true
            && c["assessment"]["resources_assigned"] == true
            && budget["worker_ram_reservation_bytes"]
                .as_u64()
                .zip(ram)
                .is_none_or(|(size, cap)| size < cap)
            && budget["worker_memory_fits"] == true
            && c["assessment"]["throughput_screen_eligible"] == true
            && !acceptable;
        attempts.push(json!({"configuration_index":i,"execution":execution,"partition_budget":priced,"cpu_only_reference_cycles":reference.map(|m| &m["estimated_period_cycles"]),
            "cpu_role":match execution {"PERIPHERAL_ONLY"=>"Initialization only under the stated input contract","PERIPHERAL_AND_CPU"=>"Evaluate the residual state and GPIO publication; service each bound hardware call","CPU_DATAPATH"=>"Compute all state transitions and publish the staged GPIO word",_=>"See resource bindings and remaining functions"},
            "offload":c["work"],"design_candidate":partition_feasible && exact_setting || review,
            "service_screen":screen,
            "cpu_service_fraction_per_hz":budget["estimated_period_cycles"].as_f64().zip(budget["clock_hz"].as_f64()).and_then(|(c,h)|(h>0.0).then_some(c/h)),"method":method,"conditional":acceptable,
            "reason":if partition_feasible && exact_setting {"The bound residual DAG fits the modeled memory and service budget. FIFO stalls, publication timing and startup remain open."}else{reason.unwrap_or(if acceptable {"Assigned channels or scheduled update equations under the listed operating conditions"}else{"Service rate or sampling boundary is unresolved"})},
            "sample_ceiling_hz":rate,"cycles":choice.map(|p|&p["estimated_period_cycles"]).filter(|v|v.is_number()).unwrap_or(&budget["estimated_period_cycles"]),"clock_hz":choice.map(|p|&p["performance"]["sample_clock_hz"]).filter(|v|v.is_number()).unwrap_or(&budget["clock_hz"]),"workspace_bytes":model["workspace_bytes"],
            "word_schedule_peak_temp_bytes":model["live_word_temporary_bytes"],"word_bank_bytes":model["native_word_bank_bytes"],
            "memory_access_costs":model["memory_access_costs"],"external_flash_execution":model["external_flash_execution"],
            "stack_bytes":null,"worker_code_reservation_bytes":model["worker_code_reservation_bytes"],"ram_reservation_bytes":model["worker_ram_reservation_bytes"],
            "unassigned":c["unassigned"],"conditions":model.get("conditions").unwrap_or(&c["conditions"]),"performance_basis":choice.map(|p|&p["timing_basis"])}));
    }
    // The optional SDK pass evaluates a different pacing resource (SysTick).
    // Keep its exact count grid and ELF identity with the implementation.
    for choice in rows(&a["prototype_choices"]).filter(|p| {
        p["configuration_index"].is_null()
            && p["devices"].get(part).is_some()
            && p["performance"]["evidence"] == "LINKED_CONDITIONAL_ESTIMATE"
    }) {
        let perf = &choice["performance"];
        let period = &req["timebase"]["sample_period_seconds"];
        let clock = &perf["sample_clock_hz"];
        let cost = &choice["estimated_period_cycles"];
        let eligible = choice["assessment"]["throughput_screen_eligible"] == true
            && (period.is_null() || choice["configured_period_meets_conditional_budget"] != false);
        attempts.push(json!({"method":choice["method"],"execution":"CPU_DATAPATH","conditional":eligible,
            "design_candidate":!eligible,"performance_basis":choice["timing_basis"],"clock_hz":clock,"cycles":cost,
            "sample_ceiling_hz":choice["modeled_sample_ceiling_hz"],"service_screen":budget_screen(&json!({"clock_hz":clock,"estimated_period_cycles":cost}),period),
            "cpu_service_fraction_per_hz":cost.as_f64().zip(clock.as_f64()).map(|(n,hz)|n/hz),
            "cpu_role":"Poll SysTick, acquire GPIO, publish DATA/OE and compute the next state.",
            "conditions":choice["model_conditions"],"firmware":choice["firmware"]}));
    }
    if let (Some(port), Some(banks), Some(count)) = (
        d["modeled_gpio_port_pins"].as_array(),
        d["gpio_banks"].as_object(),
        pins,
    ) && count > port.len() as u64
        && r["sampled_gpio"].is_object()
        && r["functions"]["circuits"]["nets"].is_object()
    {
        let pads = (0..port.len())
            .map(|i| format!("PA{i}"))
            .chain(banks.iter().flat_map(|(bank, bits)| {
                rows(bits)
                    .filter_map(Value::as_u64)
                    .map(move |i| format!("{bank}{i}"))
            }))
            .collect::<Vec<_>>();
        let required: BTreeSet<_> = rows(&req["input_pins"])
            .chain(rows(&req["output_pins"]))
            .filter_map(Value::as_u64)
            .collect();
        if required.len() == count as usize && required.len() <= pads.len() {
            let used: BTreeSet<_> = pads
                .iter()
                .take(required.len())
                .map(|pad| pad.trim_end_matches(|c: char| c.is_ascii_digit()))
                .collect();
            let multi = used.len() > 1;
            attempts.push(json!({"method":if multi {"CPU on multiple GPIO banks"}else{"CPU using additional pins on the same GPIO bank"},
                "gpio_banks_used":used,"conditional":false,"design_candidate":true,
                "pin_assignment":required.iter().zip(&pads).map(|(bio,pin)|json!({"bio":bio,"pad":pin})).collect::<Vec<_>>(),
                "reason":if multi {"Take one snapshot per input bank and publish one masked update per output bank. Validate inter-bank skew, RAM, service deadline and timer grid."}else{"Extend the existing pin mask to the listed pins on one GPIO bank. Validate the wider port access, worker size, service deadline and timer grid."},"sample_ceiling_hz":null}));
        }
    }
    if let Some(v) = directional::candidate(req, d) {
        attempts.push(v);
    }
    attempts.extend(rows(&a["mcu_peripheral_plans"][part]).cloned());
    let bus = &d["target_bus"];
    if let Some(features) = r["functions"]["features"].as_object()
        && features.len() == 1
        && bus["protocol"] == "i2c_target"
        && let Some(f) = features.values().find(|f| f["kind"] == "i2c_target")
        && let Some(addr) = f["evidence"]["properties"]["address_7bit"].as_u64()
        && bus["address_bits"]
            .as_u64()
            .is_some_and(|bits| bits == 7 && addr < 128)
        && f["evidence"]["register_probes"].is_array()
    {
        let mut assigned = BTreeMap::new();
        for (signal, pad) in [("scl_gpio", "scl_pad"), ("sda_gpio", "sda_pad")] {
            if let (Some(bit), Some(pin)) = (f["evidence"][signal].as_u64(), bus[pad].as_str()) {
                assigned.insert(bit, pin);
            }
        }
        let other: BTreeSet<_> = rows(&req["input_pins"])
            .chain(rows(&req["output_pins"]))
            .filter_map(Value::as_u64)
            .filter(|bit| !assigned.contains_key(bit))
            .collect();
        let mut occupied = assigned.values().copied().collect::<BTreeSet<_>>();
        let bus_pins_distinct = assigned.len() == 2 && occupied.len() == 2;
        let pads = rows(&bus["data_pad_options"])
            .filter_map(Value::as_str)
            .filter(|pin| occupied.insert(pin));
        assigned.extend(other.iter().copied().zip(pads));
        let all_wired = bus_pins_distinct && other.iter().all(|p| assigned.contains_key(p));
        attempts.push(json!({"pin_assignment":assigned,"routing_complete_for_observed_pads":all_wired,
            "interrupts":["target address, RX/TX byte service, STOP, NACK and bus error"],"method":"Hardware I2C target with CPU register service","conditional":false,"design_candidate":true,
            "execution":"PERIPHERAL_AND_CPU","cpu_role":"Service target byte and address interrupts, implement the register and GPIO response; check START/STOP and error flags.","byte_service_estimate":d["byte_service"],"unit":bus["unit"],"route":bus["pin_route"],"properties":f["evidence"]["properties"],"source":bus["source"],
            "reason":"Programmable 7-bit target address. The CPU must implement selector retention across repeated START, reset values, input reads, output data and direction. Verify ACK/NACK sequence, interrupt latency, clock stretching and pull-ups at the required bus rate."}));
    }
    for attempt in &mut attempts {
        if attempt["execution"].is_null() {
            attempt["execution"] = "CPU_DATAPATH".into();
        }
        if attempt["design_candidate"] == true
            && (r["functions"]["evidence"]["sample_entry_reachability"]["status"] == "UNKNOWN"
                || r["clock"]["equivalence"] == "cycle-equivalent"
                || r["clock"]["equivalence"] == "timing-equivalent")
        {
            attempt["open_source_contract"] = json!({"startup":r["source_assessment"]["startup"],"strict_pin_timing":"UNVERIFIED","scope":"Resource design only. Reaching the first sample and the requested pin times require separate checks."});
        }
    }
    let limits = &d["io_mv"];
    let voltage = r["io_supply_mv"].as_u64().unwrap_or(3300);
    let fail = if pins
        .zip(d["max_gpio"].as_u64())
        .is_some_and(|(n, max)| n > max)
    {
        Some("Required pads exceed the package GPIO count")
    } else if d["max_gpio"].as_u64().is_some_and(|total| {
        rows(&req["output_pins"]).count() as u64
            > total.saturating_sub(rows(&d["input_only_gpio"]).count() as u64)
    }) {
        Some("Required outputs exceed the output-capable package pads")
    } else if limits[0]
        .as_u64()
        .zip(limits[1].as_u64())
        .is_some_and(|(lo, hi)| voltage < lo || voltage > hi)
    {
        Some("I/O supply is outside the published range")
    } else {
        None
    };
    let best = attempts.iter().position(|v| v["conditional"] == true);
    let design = attempts.iter().position(|v| v["design_candidate"] == true);
    let status = if fail.is_some() {
        "INSUFFICIENT"
    } else if best.is_some() {
        "CONDITIONAL"
    } else if design.is_some() {
        "DESIGN_CANDIDATE"
    } else {
        "UNDETERMINED"
    };
    json!({"part":part,"specifications":d["silicon"],"gpio_capacity":d["max_gpio"],"gpio_capacity_source":d.get("max_gpio_source").filter(|v|!v.is_null()).unwrap_or(&d["source"]),"input_only_gpio":d["input_only_gpio"],"modeled_port_pins":d["modeled_gpio_port_pins"],
        "peripheral_specifications":d["peripheral_profile"],"io_mv":limits,"source":d["source"],"ram_bytes":ram,"status":status,"reason":fail,
        "compiled_services":rows(&a["linked_services"]).filter(|v|v["devices"].get(part).is_some()).map(|v|json!({"clock_hz":v["settings"]["clock_hz"],"elf":v["elf"],"board":v["board"],"analysis":v["path_analysis"],"hardware":v["hardware"]})).collect::<Vec<_>>(),
        "preferred":if fail.is_none(){best.or(design)}else{None},"attempts":attempts,
        "qualification":"Physical service timing, reset-to-first-operation behavior and electrical performance require separate checks."})
}

pub(super) fn evaluate(r: &Value) -> Value {
    let req = requirements(r);
    let mut products: Vec<_> = rows(&r["allocation"]["catalog_profiles"])
        .filter(|d| d["silicon"].is_object())
        .map(|d| product(r, &req, d))
        .collect();
    products.sort_by_key(|d| {
        (
            match d["status"].as_str() {
                Some("CONDITIONAL") => 0,
                Some("DESIGN_CANDIDATE") => 1,
                Some("UNDETERMINED") => 2,
                _ => 3,
            },
            d["ram_bytes"].as_u64(),
        )
    });
    let profiles = &r["allocation"]["catalog_profiles"];
    let mut discrete = Vec::new();
    for placement in rows(&r["placements"]["discrete"]) {
        let Some(index) = placement["configuration"].as_u64() else {
            continue;
        };
        let configuration = &r["allocation"]["configurations"][index as usize];
        let count = configuration["chip_count"].as_u64().unwrap_or(0);
        if !(1..=allocation::MAX_DISCRETE_PACKAGES).contains(&count) {
            continue;
        }
        let Some(devices) = configuration["devices"].as_object() else {
            continue;
        };
        if !devices.keys().all(|part| {
            rows(profiles).any(|device| {
                device["part"] == part.as_str()
                    && device["class"].as_str().is_some_and(|class| {
                        !class.starts_with("FPGA") && !class.starts_with("MCU")
                    })
            })
        }) || rows(&configuration["assignments"]).next().is_none()
        {
            continue;
        }
        let complete = configuration["assessment"]["initialized_output_coverage"] == true
            && configuration["assessment"]["resources_assigned"] == true
            && configuration["status"] != "NO MATCH"
            && configuration["package_paths"]["zero_skew_hold_closed"] != false;
        let auxiliary = rows(&configuration["assignments"])
            .all(|binding| binding["matched_truth_table"].is_number());
        let mut item = json!({"configuration_index":index,"devices":devices,"packages":count,
            "classification":if complete && count==1 {"FULL_FUNCTION_MATCH"}else if complete {"ASSISTED_MATCH"}else{"PARTIAL_IMPLEMENTATION"},
            "coverage":if complete{"CONDITIONAL_WHOLE"}else{"PARTIAL"},
            "auxiliary_logic_only":auxiliary,"method":configuration["implementation"],
            "outstanding":configuration["unassigned"],"scope":placement["scope"]});
        if !configuration["conditions"].is_null() {
            item["operating_conditions"] = configuration["conditions"].clone();
        }
        let external_controls = if let Some(control) = configuration["phase_control"].as_object() {
            item["phase_control"] = control.clone().into();
            rows(&configuration["required_external_clock_signals"]).count()
        } else {
            0
        };
        discrete.push(((!complete, auxiliary, external_controls, count), item));
    }
    discrete.sort_by_key(|(priority, _)| *priority);
    let discrete: Vec<_> = discrete.into_iter().map(|(_, item)| item).collect();
    let measures: Value =
        serde_json::from_str(include_str!("../../docs/baseline/selection-targets.json"))
            .expect("validated target observations");
    json!({"requirements":req,"specialist_ics":discrete,"functional_substitutions":r["allocation"]["specialist_checks"],"direct_product_checks":r["allocation"]["direct_comparisons"],"microcontrollers":products,"fpga_asic":{
        "command":"bio2rtl deploy program.dis -o build/deployment","scope":"Generate portable RTL and evaluate FPGA or TR-1um mappings using a matching hardware contract.",
        "recorded_result":rows(&measures).find(|row|row["machine_sha256"]==r["machine_sha256"])},"startup":r["source_assessment"]["startup"],"hardware":r["physical_test"]})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_budget_preserves_uncertainty_and_exact_boundary() {
        let model = json!({"estimated_period_cycles":25,"clock_hz":1000,"conservative":{"estimated_period_cycles":50}});
        let screen = |hz| budget_screen(&model, &json!({"numerator":1,"denominator":hz}));
        assert_eq!(screen(20)["status"], "MEETS_ESTIMATE");
        assert_eq!(screen(21)["status"], "VERIFY_OPTIMIZED_SCHEDULE");
        assert_eq!(screen(40)["service_fraction"], 1.);
        assert_eq!(screen(1001)["status"], "INSUFFICIENT_FOR_THIS_CPU_SERVICE");
        assert_eq!(screen(41)["status"], "EXCEEDS_ESTIMATED_BUDGET");
        assert_eq!(
            budget_screen(&Value::Null, &json!({"numerator":1,"denominator":1}))["status"],
            "UNDETERMINED"
        );
        assert_eq!(
            budget_screen(&model, &Value::Null)["hardware"],
            "NOT_TESTED"
        );
    }
    #[test]
    fn chip_screen_requires_capacity_coverage_and_an_exact_known_period() {
        let d = json!({"part":"candidate","max_gpio":4,"io_mv":[1800,3300],"silicon":{"sram_bytes":1024}});
        let req = json!({"known_gpio_count":4});
        let mut r = json!({"placements":{"microcontrollers":[{"configuration":0}]},"allocation":{
            "prototype_choices":[{"configuration_index":0,"modeled_sample_ceiling_hz":10000}],
            "configurations":[{"devices":{"candidate":1},"assessment":{"throughput_screen_eligible":true,"initialized_output_coverage":true,"resources_assigned":true},
                "internal_cpu_model":{"worker_memory_fits":true,"worker_ram_reservation_bytes":480}}]}});
        let assess = |r: &Value| product(r, &req, &d)["status"].clone();
        assert_eq!(assess(&r), "CONDITIONAL");
        assert_eq!(
            product(&r, &json!({"known_gpio_count":5}), &d)["status"],
            "INSUFFICIENT"
        );
        let mut input_only = d.clone();
        input_only["input_only_gpio"] = json!(["RESET"]);
        assert_eq!(
            product(
                &r,
                &json!({"known_gpio_count":4, "output_pins":[0,1,2,3]}),
                &input_only
            )["status"],
            "INSUFFICIENT"
        );
        for (pointer, value) in [
            (
                "/allocation/configurations/0/internal_cpu_model/worker_ram_reservation_bytes",
                json!(1200),
            ),
            (
                "/allocation/configurations/0/assessment/resources_assigned",
                json!(false),
            ),
            (
                "/allocation/configurations/0/assessment/initialized_output_coverage",
                json!(false),
            ),
        ] {
            let mut broken = r.clone();
            *broken.pointer_mut(pointer).unwrap() = value;
            assert_eq!(assess(&broken), "UNDETERMINED");
        }
        r["allocation"]["prototype_choices"][0]["configured_period_meets_conditional_budget"] =
            json!(false);
        assert_eq!(assess(&r), "UNDETERMINED");
        r["allocation"]["prototype_choices"][0]["configured_period_meets_conditional_budget"] =
            json!(true);
        r["allocation"]["frequency_selection"]["configured_source"] = json!({"eligible":[]});
        assert_eq!(assess(&r), "UNDETERMINED");
        let f = json!({"kind":"i2c_target","evidence":{"properties":{"address_7bit":66},"register_probes":[{}]}});
        r["functions"]["features"] = json!({"bus":f});
        let mut with_bus = d.clone();
        with_bus["target_bus"] = json!({"protocol":"i2c_target","address_bits":7});
        assert_eq!(product(&r, &req, &with_bus)["status"], "DESIGN_CANDIDATE");
        r["functions"]["features"]["bus"]["evidence"]["properties"]["address_7bit"] = json!(128);
        assert_eq!(product(&r, &req, &with_bus)["status"], "UNDETERMINED");
    }
}
