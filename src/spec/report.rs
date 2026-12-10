use super::*;
use std::fmt::Write as _;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn data(s: &Value) -> String {
    esc(&serde_json::to_string_pretty(s).unwrap())
}
fn choice_label(rows: &Value, id: &Value) -> String {
    let Some(i) = id.as_u64() else {
        return String::new();
    };
    let row = &rows[i as usize];
    let parts = row["devices"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(p, n)| format!("{p} × {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let variant = row["variant"]
        .as_str()
        .map_or(String::new(), |v| format!(" ({v})"));
    format!(
        "#{} {} · {}{}",
        i + 1,
        parts,
        row["method"].as_str().unwrap_or("allocated hardware"),
        variant
    )
}
fn recommendations(html: &mut String, r: &Value) -> Result<()> {
    let allocation = &r["allocation"];
    let selection = &allocation["frequency_selection"];
    let rows = &allocation["prototype_choices"];
    let labels = |ids: &Value| {
        let list = ids
            .as_array()
            .into_iter()
            .flatten()
            .map(|id| esc(&choice_label(rows, id)))
            .collect::<Vec<_>>();
        if list.is_empty() {
            "—".to_owned()
        } else {
            list.join("<br>")
        }
    };
    html.push_str("<h2>Recommended implementations</h2>");
    if selection["source_startup_discrepancy"] == true {
        html.push_str("<p>The original startup trace diverged. These placements cover initialized behavior only.</p>");
    }
    if let Some(scope) = r["source_assessment"]["startup"].as_str() {
        write!(
            html,
            "<p>Reachability from BIO startup: {}. Frequency choices refer to the initialized sampling boundary.</p>",
            esc(scope)
        )?;
    }
    let known = selection["configured_source"].is_object();
    let groups: Vec<_> = if known {
        vec![&selection["configured_source"]]
    } else {
        selection["bands"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|b| &b["objectives"])
            .collect()
    };
    let mut leads = Vec::new();
    let mut reasons = BTreeMap::<usize, BTreeSet<&str>>::new();
    for g in groups {
        for (ids, reason) in g["cheapest_complete_bom"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| {
                (
                    &v["choices"],
                    "Lowest priced complete BOM on matching terms",
                )
            })
            .chain([
                (&g["fewest_parts"], "Fewest BOM components"),
                (&g["fastest"], "Highest modeled throughput"),
                (&g["autonomous"], "Autonomous after setup"),
                (
                    &g["closest_modeled_publication"],
                    "Smallest quantified digital publication difference",
                ),
            ])
        {
            if let Some(id) = ids[0].as_u64() {
                let id = id as usize;
                if !reasons.contains_key(&id) {
                    leads.push(id);
                }
                reasons.entry(id).or_default().insert(reason);
            }
        }
    }
    if leads.is_empty() {
        html.push_str("<p>No complete placement with an applicable quantified operating point. Partial placements, unpriced alternatives and missing evidence appear below.</p>");
    } else {
        html.push_str(if known {
            "<p>Prototypes with a setting for the recovered host period.</p>"
        } else {
            "<p>Prototype options for the modeled rates below. The source clock is unresolved.</p>"
        });
        html.push_str("<table><tr><th>Parts and implementation</th><th>Modeled samples/s ceiling</th><th>Required parts cost per assembly</th><th>Reason at eligible rates</th><th>Verification</th></tr>");
        for i in leads {
            let row = &rows[i];
            let q = &row["prices"]["production_bom"];
            let cost =
                q["component_subtotal_micros"]
                    .as_u64()
                    .map_or("Incomplete BOM".into(), |p| {
                        format!(
                            "{} {:.5} at {} per SKU",
                            q["currency"].as_str().unwrap_or(""),
                            p as f64 / 1e6,
                            q["purchase_quantity_per_part"]
                        )
                    });
            write!(
                html,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{} · board NOT_TESTED</td></tr>",
                esc(&choice_label(rows, &json!(i))),
                row["modeled_sample_ceiling_hz"],
                esc(&cost),
                reasons[&i].iter().copied().collect::<Vec<_>>().join("<br>"),
                esc(row["timing_basis"].as_str().unwrap_or(""))
            )?;
        }
        html.push_str("</table>");
    }
    html.push_str("<h2>Selection by operating frequency</h2>");
    if let Some(scope) = selection["scope"].as_str() {
        write!(html, "<p>{}</p>", esc(scope))?;
    }
    html.push_str("<table><tr><th>Samples/s (inclusive)</th><th>Source clock for this throughput</th><th>Lowest complete BOM if setting exists</th><th>Fewest components</th><th>Autonomous after setup</th><th>Retuned oscillator, resistor unpriced</th></tr>");
    for b in selection["bands"].as_array().into_iter().flatten() {
        let a = &b["objectives"];
        let best = a["cheapest_complete_bom"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| labels(&g["choices"]))
            .collect::<Vec<_>>()
            .join("<br>");
        // The detailed JSON retains every tie and the price-ordered alternatives.
        let first = |key: &str| {
            a[key]
                .as_array()
                .and_then(|v| v.first())
                .map(|i| esc(&choice_label(rows, i)))
                .unwrap_or_else(|| "—".into())
        };
        let hi = b["sample_hz_max"]
            .as_u64()
            .map_or("and above".into(), |v| format!("– {v}"));
        let clock = &b["bio_clock_hz_at_integer_sample_rates"];
        let clock_text = if let Some(lo) = clock["min"].as_u64() {
            clock["max"]
                .as_u64()
                .map_or_else(|| format!("≥ {lo} Hz"), |hi| format!("{lo}–{hi} Hz"))
        } else if selection["timebase_in_scope"] == true {
            "Q × samples/s".into()
        } else {
            "Unresolved timebase".into()
        };
        write!(
            html,
            "<tr><td>{} {}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            b["sample_hz_min"],
            hi,
            clock_text,
            if best.is_empty() { "—" } else { &best },
            first("fewest_parts"),
            first("autonomous"),
            labels(&b["unpriced_resistor_retuning"])
        )?;
    }
    html.push_str("</table><details><summary>Exact operating settings</summary><table><tr><th>Choice</th><th>Sample-rate formula</th><th>Numerator</th><th>Counts or fitted Ω</th><th>Divider</th></tr>");
    for set in selection["settings"].as_array().into_iter().flatten() {
        write!(
            html,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&choice_label(rows, &set["choice"])),
            esc(set["formula"].as_str().unwrap_or("")),
            set["numerator"],
            set["counts_or_fitted_ohms"],
            set["divider"]
        )?;
    }
    html.push_str("</table></details>");
    write!(
        html,
        "<p>{}</p>",
        esc(selection["source_clock_rule"].as_str().unwrap_or(""))
    )?;
    for setting in selection["configured_settings"]
        .as_array()
        .into_iter()
        .flatten()
    {
        write!(
            html,
            "<p>{} at the recovered source period: divider {}, {} {}.</p>",
            esc(&choice_label(rows, &setting["choice"])),
            setting["divider"],
            setting["count"],
            esc(setting["unit"].as_str().unwrap_or(""))
        )?;
    }
    if let Some(q) = selection["quantum_clocks"].as_u64() {
        write!(html, "<p>Recovered divider Q = {q}.</p>")?;
    }
    if let Some(period) = selection["configured_sample_period_seconds"].as_object() {
        write!(
            html,
            "<p>Recovered source sample period {}/{} s.</p>",
            period["numerator"], period["denominator"]
        )?;
    }
    Ok(())
}
pub(super) fn write(dir: &Path, mut r: Value, inline: Option<&Path>) -> Result<()> {
    let href = |name: &str| {
        let name = esc(name).replace('\'', "&#39;");
        if inline.is_some() {
            format!("#model-{name}")
        } else {
            name
        }
    };
    let mut html = String::from(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width, initial-scale=1'><title>BIO chip allocation</title><style>body{font:16px/1.5 system-ui;margin:auto;max-width:75rem;padding:2rem;color:#162c36}table{border-collapse:collapse;width:100%}th,td{padding:.55rem;text-align:left;border-bottom:1px solid #bbcbd2}th{background:#eef3f4}pre{white-space:pre-wrap;overflow-wrap:anywhere}summary{cursor:pointer}small{color:#41575f}</style><main><h1>BIO chip allocation</h1>",
    );
    recommendations(&mut html, &r)?;
    let startup = &r["historical_source_startup"];
    if startup.is_object() {
        write!(
            html,
            "<p><b>Historical source startup discrepancy in the recorded fixture</b> · Q={} · {}. Prototype comparisons below cover initialized behavior.</p>",
            startup["quantum_clocks"],
            esc(startup["first_difference"].as_str().unwrap_or(""))
        )?;
    }
    if let Some(b) = r["instrumented_bench"].as_object() {
        let o = &b["record"];
        write!(
            html,
            "<p><b>Instrumented bench test</b> · {} · {} · {} samples, {} mismatches · {}. Firmware SHA-256 <code>{}</code>.</p>",
            esc(b["board"].as_str().unwrap_or("")),
            esc(b["method"].as_str().unwrap_or("")),
            o["samples"],
            o["mismatches"],
            esc(o["status"].as_str().unwrap_or("")),
            esc(o["firmware_sha256"].as_str().unwrap_or(""))
        )?;
    }
    let configs = r["allocation"]["configurations"]
        .as_array()
        .ok_or("missing configurations")?;
    html.push_str("<h2>Extracted BIO functions</h2><table><tr><th>ID</th><th>Function</th><th>Bits</th><th>Trigger</th><th>Sample-domain parameters</th><th>BIO output taps</th></tr>");
    for (id, f) in r["functions"]["features"]
        .as_object()
        .ok_or("missing graph")?
    {
        let width = f["width"]
            .as_u64()
            .filter(|n| *n > 0)
            .map_or("unknown".into(), |n| n.to_string());
        let mut specs = Vec::new();
        for key in [
            "period_ticks",
            "high_ticks",
            "threshold",
            "pulse_sample_ticks",
            "setting_range",
            "max_count",
            "truth_table",
            "setting_gpio_lsb_first",
            "phase_b",
        ] {
            if let Some(value) = f["evidence"].get(key) {
                specs.push(format!("{} {value}", key.replace('_', " ")));
            }
        }
        if let Some(addr) = f["evidence"]["properties"]["address_7bit"].as_u64() {
            specs.push(format!("address 0x{addr:02X}"));
        }
        write!(
            html,
            "<tr><td>{}</td><td>{}</td><td>{width}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(id),
            esc(f["kind"].as_str().unwrap_or("")),
            esc(f["edge"].as_str().unwrap_or("")),
            esc(&specs.join(", ")),
            data(&f["outputs"])
        )?;
    }
    html.push_str("</table>");
    if let Some(cap) = r["functions"]["circuits"]["parallel_capture"].as_object() {
        write!(
            html,
            "<p>Enabled data register × 1 · {} bits · GPIO{} {} edge · previous value published at the next sample.</p>",
            cap["bits"].as_array().map_or(0, Vec::len),
            cap["trigger"],
            esc(cap["edge"].as_str().unwrap_or(""))
        )?;
    }
    let contract = &r["functions"]["evidence"]["sample_contract"];
    if contract.is_object() {
        let period = &contract["sample_period_seconds"];
        if period.is_object() {
            write!(
                html,
                "<p>Host BIO clock {} Hz. One sample per {} BIO clocks.</p>",
                contract["instruction_clock_hz"], period["numerator"]
            )?;
        } else {
            html.push_str("<p>Absolute sample rate unknown. For one sample every Q BIO clocks, the throughput ceiling on the source clock is Q × the target sample ceiling. Exact period, source retirement and pad timing require separate checks.</p>");
        }
    }
    html.push_str("<h2>Implementation details</h2>");
    if let Some(rows) = r["allocation"]["prototype_choices"]
        .as_array()
        .filter(|r| !r.is_empty())
    {
        html.push_str("<h3>Prototype selection</h3><table><tr><th>Parts</th><th>Implementation</th><th>Modeled samples/s</th><th>Accelerator traffic / update</th><th>Component cost (scope / purchase tier)</th></tr>");
        // Leave alternatives available without burying the first priced and timed options.
        let summary_header = "<tr><th>Parts</th><th>Implementation</th><th>Modeled samples/s</th><th>Accelerator traffic / update</th><th>Component cost (scope / purchase tier)</th></tr>";
        let mut headline: BTreeSet<usize> = (0..rows.len().min(4)).collect();
        let mut families = BTreeSet::new();
        for (i, row) in rows.iter().enumerate() {
            let key = if row["architecture"] == "MCU" {
                row["devices"].to_string()
            } else {
                row["architecture"].to_string()
            };
            if families.insert(key) {
                headline.insert(i);
            }
        }
        let visible = headline.len();
        for (i, row) in headline
            .iter()
            .copied()
            .chain((0..rows.len()).filter(|i| !headline.contains(i)))
            .map(|i| &rows[i])
            .enumerate()
        {
            if i == visible {
                write!(
                    html,
                    "</table><details><summary>All other configurations ({})</summary><table>{summary_header}",
                    rows.len() - i
                )?;
            }
            let parts = row["devices"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, n)| format!("{} × {n}", esc(k)))
                .collect::<Vec<_>>()
                .join(", ");
            let method = esc(row["variant"]
                .as_str()
                .or(row["method"].as_str())
                .unwrap_or(""));
            let quote = &row["component_quote"];
            let mut cost = quote["micros"].as_u64().map_or_else(
                || "Unquoted".into(),
                |v| {
                    format!(
                        "{} {}.{:05} · {} @ {}",
                        esc(quote["currency"].as_str().unwrap_or("")),
                        v / 1_000_000,
                        (v % 1_000_000) / 10,
                        esc(quote["scope"].as_str().unwrap_or("")),
                        quote["quantity_per_sku"]
                    )
                },
            );
            if row["lowest_listed_cost_on_same_terms"] == true {
                cost.push_str(" · lowest on these terms");
            }
            if let Some(module) = row["prices"]["prototype_module"]["unit_price_micros"].as_u64()
                && quote["scope"] != "Assembled module"
            {
                write!(
                    cost,
                    "<br><small>Prototype module {:.5} USD @ {}</small>",
                    module as f64 / 1e6,
                    row["prices"]["prototype_module"]["quantity"]
                )?;
            }
            let mut speed = row["modeled_sample_ceiling_hz"]
                .as_u64()
                .map_or_else(|| "Open".into(), |v| v.to_string());
            let setting = &row["nominal_timebase_hz"];
            if let (Some(n), Some(d)) = (
                setting["numerator"].as_u64(),
                setting["denominator"].as_u64(),
            ) && d != 0
            {
                if n.is_multiple_of(d) {
                    write!(speed, " · configured {} Hz (nominal)", n / d)?;
                } else {
                    write!(speed, " · configured {n}/{d} Hz (nominal)")?;
                }
            }
            let paths = &row["package_paths"];
            if let Some(limit) = paths["setup_ceiling_hz"].as_u64() {
                write!(speed, " · setup ceiling {limit} Hz")?;
                if let Some(skew) = paths["max_capture_minus_launch_skew_ps_for_hold"].as_i64() {
                    write!(speed, " · hold skew ≤ {skew} ps")?;
                }
                if let Some(hz) = paths["counter_device_input_ceiling_hz"].as_u64() {
                    write!(speed, " · counter clock rating {hz} Hz")?;
                }
                for (field, setting) in [
                    ("async_input_at_installed_nominal", "installed clock"),
                    ("async_input_at_modeled_ceiling", "modeled ceiling"),
                ] {
                    if let Some(ps) = paths[field]["high_low_strictly_longer_than_ps"].as_u64() {
                        write!(
                            speed,
                            " · input high and low &gt; {ps} ps at {setting} before jitter"
                        )?;
                    }
                }
            }
            for output in row["performance"]["periodic_outputs"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let (Some(n), Some(d)) = (
                    output["frequency_at_capacity_hz"]["numerator"].as_u64(),
                    output["period_samples"].as_u64(),
                ) {
                    write!(
                        speed,
                        " · output ≤ {:.2} Hz ({} samples/period)",
                        n as f64 / d as f64,
                        d
                    )?;
                }
            }
            let perf = &row["performance"];
            if let Some(ns) = perf["wrap_to_work_complete_ns_upper"].as_u64() {
                write!(speed, " · wrap through service ≤ {ns} ns (model)")?;
            }
            if let (Some(gap), Some(clock)) = (
                perf["configured_max_observation_gap_ticks"].as_u64(),
                perf["sample_clock_hz"].as_u64(),
            ) && clock > 0
            {
                write!(
                    speed,
                    " · configured read gap ≤ {:.3} µs plus pad uncertainty",
                    gap as f64 * 1e6 / clock as f64
                )?;
            }
            let traffic = row["cpu_payload_bytes_per_update"]
                .as_u64()
                .map_or_else(|| "—".into(), |v| format!("{v} B"));
            let best = if row["highest_modeled_sample_ceiling_on_this_device"] == true {
                " · highest modeled here"
            } else {
                ""
            };
            let program = row["firmware"].as_str().map_or_else(String::new, |name| {
                if name.ends_with(".uf2") || name.ends_with(".elf") {
                    format!(" · locally analyzed image <code>{}</code>", esc(name))
                } else {
                    format!(" · <a href='{}'>implementation model</a>", href(name))
                }
            });
            let comparison =
                row["throughput_margin_ratio"]
                    .as_object()
                    .map_or_else(String::new, |v| {
                        format!(
                            " · {:.2}× source throughput",
                            v["numerator"].as_u64().unwrap() as f64
                                / v["denominator"].as_u64().unwrap() as f64
                        )
                    });
            write!(
                html,
                "<tr><td>{parts}</td><td>{method}{program}<br><small>{}</small></td><td><b>{speed}</b>{best}{comparison}<br><small>{}</small></td><td>{traffic}</td><td>{cost}</td></tr>",
                esc(row["advice"].as_str().unwrap_or("")),
                esc(row["timing_basis"].as_str().unwrap_or(""))
            )?;
        }
        html.push_str("</table>");
        if rows.len() > visible {
            html.push_str("</details>");
        }
        html.push_str("<p>Prototype estimates cover initialized operation. Product speed, pin timing and electrical qualification remain open. Hardware: NOT_TESTED. Prices exclude the carrier, assembly and development.</p>");
    }
    if let Some(fabric) = configs
        .iter()
        .find(|c| c["implementation"] == "Sampled RTL on programmable fabric")
    {
        let template = &fabric["assignments"][0];
        write!(
            html,
            "<p>Programmable logic alternative: <a href='{}'>{}</a>. Required board work: {}. ASIC area and cost require a technology mapping run.</p>",
            href(template["rtl"].as_str().unwrap()),
            esc(template["module"].as_str().unwrap()),
            esc(fabric["unassigned"][0].as_str().unwrap())
        )?;
    }
    html.push_str("<h2>Implementation choices</h2><table><tr><th>ICs per assembly</th><th>Implementation</th><th>Scope</th><th>Transfers per update</th><th>IC subtotal</th></tr>");
    for c in configs.iter().filter(|c| {
        c["service_path"].is_object()
            || c["implementation"] == "Catalog subgraph cover"
            || c["status"] == "CONDITIONAL MATCH"
    }) {
        let parts = c["devices"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(p, n)| format!("{} × {n}", esc(p)))
            .collect::<Vec<_>>()
            .join(", ");
        let mut name = c["partition_mode"]
            .as_str()
            .or(c["implementation"].as_str())
            .unwrap_or("Discrete channels")
            .to_owned();
        if c["implementation"] == "Catalog subgraph cover" {
            name = c["assignments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["timer"].as_str().or(a["method"].as_str()))
                .collect::<Vec<_>>()
                .join(" + ");
        }
        let bytes = c["service_path"]["interprocessor_or_accelerator_payload_bytes"]
            .as_u64()
            .map_or("—".into(), |b| format!("{b} B"));
        let quote = c["price"].as_array().and_then(|a| a.first());
        let price = quote
            .and_then(|q| {
                Some(format!(
                    "{} {}.{:06} at {}",
                    q["currency"].as_str()?,
                    q["chips_per_assembly_micros"].as_u64()? / 1_000_000,
                    q["chips_per_assembly_micros"].as_u64()? % 1_000_000,
                    q["purchase_quantity_per_part"]
                ))
            })
            .unwrap_or("Unquoted".into());
        let scope = if c["service_path"].is_object() {
            "Initialized update; deadline open"
        } else {
            c["status"].as_str().unwrap_or("")
        };
        write!(
            html,
            "<tr><td>{parts}</td><td>{}</td><td>{}</td><td>{bytes}</td><td>{}</td></tr>",
            esc(&name),
            esc(scope),
            esc(&price)
        )?;
    }
    html.push_str("</table>");
    let groups = r["functions"]["circuits"]
        .get("groups")
        .or_else(|| r["functions"]["evidence"]["retired_read_circuits"].get("groups"));
    if let Some(groups) = groups.and_then(Value::as_array).filter(|g| !g.is_empty()) {
        html.push_str("<h2>Connected circuits</h2><table><tr><th>Function</th><th>Root net</th><th>Bits</th><th>Controls and limits</th></tr>");
        for g in groups {
            write!(
                html,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td><details><summary>Connections and settings</summary><pre>{}</pre></details></td></tr>",
                esc(g["kind"].as_str().unwrap()),
                g["root"],
                g["width_bits"],
                data(&g["parameters"])
            )?;
        }
        html.push_str("</table>");
    }
    if let Some(c) = r["functions"]["circuits"].as_object() {
        let mut counts = BTreeMap::<&str, usize>::new();
        for n in c["nets"].as_object().into_iter().flatten().map(|(_, v)| v) {
            if let Some(k) = n["kind"].as_str().filter(|k| *k != "wire") {
                *counts.entry(k).or_default() += 1;
            }
        }
        html.push_str("<h2>Circuits per sample</h2><p>");
        for (kind, count) in counts {
            write!(html, "{} × {count} &nbsp; ", esc(kind))?;
        }
        html.push_str("</p><table><tr><th>Register</th><th>Variable bits</th><th>Update</th><th>Write condition</th><th>Priority clear</th><th>Data net</th></tr>");
        for s in c["storage"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| s["variable_mask"] != 0)
        {
            let guards = s["write_when"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| {
                    let id = p[0].to_string();
                    let edge = &c["sample_edges"][&id];
                    let label = if let Some(e) = edge[1].as_str() {
                        format!("GPIO{} {e}", edge[0])
                    } else {
                        format!("net {id}")
                    };
                    if p[1] == false {
                        format!("!({label})")
                    } else {
                        label
                    }
                })
                .collect::<Vec<_>>();
            let clear = &s["priority_clear"];
            write!(
                html,
                "<tr><td>{} · {}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                s["word"],
                esc(s["role"].as_str().unwrap()),
                s["variable_mask"].as_u64().unwrap().count_ones(),
                esc(s["feedback"].as_str().unwrap_or(if guards.is_empty() {
                    "register"
                } else {
                    "enabled register"
                })),
                if guards.is_empty() {
                    "every sample".into()
                } else {
                    esc(&guards.join(" AND "))
                },
                if clear.is_null() {
                    "—".into()
                } else {
                    format!("net {} = {}", clear[0], clear[1])
                },
                s["write_data"]
            )?;
        }
        write!(
            html,
            "</table><p><a href='{}'>Reconnected sample RTL</a> · All D inputs use the previous state bank. Outputs publish at the next sample. Absolute pad timing is unmeasured.</p>",
            href("sampled-circuits.sv")
        )?;
    }
    if let Some(entry) = r["functions"]["evidence"].get("sample_entry_reachability") {
        write!(
            html,
            "<p>Hardware start to first sample: {}. Implicit Quantum wait at byte address {}.</p>",
            esc(entry["status"].as_str().unwrap_or("UNKNOWN")),
            data(&entry["implicit_wait_pcs"])
        )?;
    }
    if let Some(cores) = r["functions"]["evidence"]["cores"].as_object() {
        html.push_str("<h2>Loaded cores</h2><ul>");
        for (id, core) in cores {
            write!(
                html,
                "<li>Core {} · {} bytes · <a href='core-{}/report.html'>core report</a> · {}</li>",
                esc(id),
                data(&core["bytes"]),
                esc(id),
                data(&core["model"])
            )?;
        }
        html.push_str("</ul>");
        for condition in r["functions"]["residual"].as_array().into_iter().flatten() {
            write!(html, "<p>{}</p>", esc(condition.as_str().unwrap_or("")))?;
        }
    }
    html.push_str("<h2>Candidate comparison</h2>");
    if r["allocation"]["best_observed"]
        .as_array()
        .is_none_or(Vec::is_empty)
    {
        html.push_str("<p>No conditional configuration qualified for cost ranking.</p>");
    }
    for row in r["allocation"]["best_observed"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(first) = row["configuration_indices"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_u64)
        {
            let c = &r["allocation"]["configurations"][first as usize];
            let parts = c["devices"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(p, n)| format!("{} × {n}", esc(p)))
                .collect::<Vec<_>>()
                .join(", ");
            let axis = row["axis"].as_str().unwrap();
            let value = row["value"].as_u64().unwrap();
            let (label, amount) = if let Some((label, currency)) = axis.split_once("micro-") {
                (
                    label.trim_end_matches(", ").to_owned() + ")",
                    format!(
                        "{} {}.{:06}",
                        currency.trim_end_matches(')'),
                        value / 1_000_000,
                        value % 1_000_000
                    ),
                )
            } else {
                (axis.to_owned(), value.to_string())
            };
            write!(
                html,
                "<p>{} · <b>{}</b> · {parts}</p>",
                esc(&label),
                esc(&amount)
            )?;
        }
    }
    for c in r["allocation"]["configurations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["cpu_calls_per_sample"] == 0 && c["assignments"][0]["capture"].is_object())
    {
        let a = &c["assignments"][0];
        write!(
            html,
            "<p><b>{} × 1</b> · PWM0A and PIO0 SM0 · {}-bit {}-edge register · {} instruction words · zero CPU calls/sample · <a href='{}'>SDK startup</a> · {}</p>",
            esc(c["devices"].as_object().unwrap().keys().next().unwrap()),
            a["out_count"],
            esc(a["capture"]["edge"].as_str().unwrap()),
            c["used_words"],
            href(c["pico_sdk_startup_c"].as_str().unwrap()),
            esc(c["status"].as_str().unwrap())
        )?;
    }
    for c in r["allocation"]["configurations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["implementation"] == super::partition::METHOD)
    {
        let part = c["devices"].as_object().unwrap().keys().next().unwrap();
        write!(
            html,
            "<p><b>{} × 1</b> · {} · CPU word operations {} → {} · {} hardware calls/sample · <a href='{}'>SDK source</a> · service deadline open.</p>",
            esc(part),
            esc(c["partition_mode"].as_str().unwrap()),
            c["work"]["unpartitioned_word_operators"],
            c["work"]["residual_word_operators"],
            c["work"]["peripheral_calls"],
            href(c["pico_sdk_startup_c"].as_str().unwrap())
        )?;
    }
    for c in configs
        .iter()
        .filter(|c| c["internal_cpu_model"].is_object())
    {
        let model = &c["internal_cpu_model"];
        let part = esc(c["devices"].as_object().unwrap().keys().next().unwrap());
        if model["evidence"] == "UNEVALUATED" {
            write!(
                html,
                "<p>{part} CPU estimate unavailable. {}</p>",
                esc(model["reason"].as_str().unwrap_or(""))
            )?;
            continue;
        }
        write!(
            html,
            "<details><summary>{part} CPU operation estimate · {} cycles/sample at {} Hz</summary><p>{} {}</p><pre>{}</pre><p>Temporary and state storage: {} bytes. Guaranteed and measured rates are unknown.</p></details>",
            model["estimated_period_cycles"],
            model["clock_hz"],
            esc(model["instruction_fetch_scenario"].as_str().unwrap_or("")),
            esc(model["conditions"].as_str().unwrap_or("")),
            data(&model["cycles"]),
            model["workspace_bytes"]
        )?;
    }
    for c in r["allocation"]["configurations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| {
            c["implementation"] == "CPU sampled transfer with PWM wrap polling"
                || c["periodic_output"].is_object()
                || c["implementation"] == "Synchronized hardware PWM slices"
        })
    {
        let parts = c["devices"]
            .as_object()
            .unwrap()
            .keys()
            .map(|p| esc(p))
            .collect::<Vec<_>>()
            .join(", ");
        let timing = &c["timing"];
        let summary = if c["periodic_output"].is_object() {
            let sm: u64 = c["blocks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|b| b["sms"].as_u64())
                .sum();
            format!(
                "2 PWM slices and {sm} SM. Sample Hz = {} / (DIV × N), DIV {}–{}, N {}–{}. Periodic edge leads strobe by DIV system ticks.",
                timing["clk_sys_hz"],
                timing["integer_div_range"][0],
                timing["integer_div_range"][1],
                timing["period_counts_range"][0],
                timing["period_counts_range"][1]
            )
        } else if c["implementation"] == "Synchronized hardware PWM slices" {
            format!(
                "{} PWM slices, 0 SM. Sample Hz = {} / K, integer K from 1 to {}. One common start. Pad skew unmeasured.",
                c["timers"].as_array().map_or(0, Vec::len),
                timing["timer_tick_hz"],
                timing["ticks_per_sample_range"][1]
            )
        } else {
            let a = &c["assignments"][0];
            let work = if let Some(n) = a["boolean_decisions"].as_u64() {
                format!("{n} Boolean decisions")
            } else {
                format!("{} word operators", a["word_operations"])
            };
            let bounds = &timing["compiled_update"]["cfg_instruction_slots"];
            let path = if bounds.is_object() {
                format!(
                    " {}–{} compiled instruction slots.",
                    bounds["lower"], bounds["upper"]
                )
            } else {
                String::new()
            };
            format!("1 CPU update per sample, {work}.{path} Guaranteed sampling rate unknown.")
        };
        write!(
            html,
            "<p><b>{parts} × 1</b> · {} · {}. {}</p>",
            esc(c["implementation"].as_str().unwrap()),
            esc(c["status"].as_str().unwrap()),
            esc(&summary)
        )?;
    }
    html.push_str("<p>Prices cover quoted ICs. Passives, power, clock and external boot flash are outside the subtotal. Board qualification: NOT_TESTED.</p><details><summary>Implementation options and wiring</summary><table><tr><th>Parts × quantity</th><th>Allocation</th><th>Resources and wiring</th></tr>");
    let mut configs = r["allocation"]["configurations"]
        .as_array()
        .ok_or("missing configurations")?
        .iter()
        .collect::<Vec<_>>();
    configs.sort_by_key(|v| {
        (
            v["status"] != "CONDITIONAL MATCH",
            v["devices"]
                .as_object()
                .map(|d| d.values().filter_map(Value::as_u64).sum::<u64>()),
        )
    });
    let mut programs = BTreeMap::<String, String>::new();
    for c in configs {
        let parts = c["devices"]
            .as_object()
            .ok_or("missing BOM")?
            .iter()
            .map(|(p, n)| format!("{} × {}", esc(p), n))
            .collect::<Vec<_>>()
            .join(", ");
        let mut summary = format!(
            "{} assignments",
            c["assignments"].as_array().map_or(0, Vec::len)
        );
        if let Some(strategy) = c["implementation"].as_str() {
            summary = format!("{}, {summary}", esc(strategy));
        }
        if let Some(blocks) = c["blocks"].as_array() {
            let resources = blocks
                .iter()
                .enumerate()
                .filter(|(_, b)| b["sms"] != 0)
                .map(|(i, b)| format!("PIO{i} {} SM / {} words", b["sms"], b["words"]))
                .collect::<Vec<_>>()
                .join(", ");
            write!(summary, ", PWM0A + {resources}")?;
            if let Some(hz) = c["timing"]["clk_sys_hz"].as_u64() {
                write!(
                    summary,
                    ", {} ns modeled PIO instruction interval",
                    format_args!("{:.2}", 1e9 / hz as f64)
                )?;
            }
        }
        if let Some(timer) = c["assignments"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|a| a["timer"].as_str())
        {
            write!(summary, ", {}", esc(timer))?;
        }
        if let Some(words) = c["block_words_used"].as_u64() {
            write!(
                summary,
                ", {words}/{} PIO words",
                c["block_words_available"]
            )?;
            if let Some(hz) = c["required_clkdiv"]["sample_rate_hz"].as_u64() {
                write!(summary, ", {hz} samples/s (proposed)")?;
            }
        }
        if let Some(quote) = c["price"].as_array().and_then(|q| q.first())
            && let (Some(m), Some(currency), Some(qty)) = (
                quote["chips_per_assembly_micros"].as_u64(),
                quote["currency"].as_str(),
                quote["purchase_quantity_per_part"].as_u64(),
            )
        {
            write!(
                summary,
                ", chip subtotal {} {}.{:06} at {qty}/part",
                esc(currency),
                m / 1_000_000,
                m % 1_000_000
            )?;
        }
        write!(
            html,
            "<tr><td>{}</td><td>{}</td><td><details><summary>{summary}</summary><pre>{}</pre></details></td></tr>",
            if parts.is_empty() { "None" } else { &parts },
            esc(c["status"].as_str().unwrap_or("")),
            data(c)
        )?;
        for a in c["assignments"].as_array().into_iter().flatten() {
            if let Some(code) = a["program"].as_str() {
                let name = super::pico::filename(code);
                programs.insert(name, code.into());
            }
        }
    }
    html.push_str("</table></details><p>Product qualification and board measurements: NOT_TESTED. Price entries require complete, comparable quotations.</p><h2>Timing and verification</h2><h3>Direct part comparisons</h3><table><tr><th>Part</th><th>Function</th><th>Decision</th><th>Required / available</th></tr>");
    for c in r["allocation"]["direct_comparisons"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let differences = c["compared"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["equal"] == false)
            .map(|p| {
                format!(
                    "{}: {} / {}",
                    p["parameter"].as_str().unwrap_or(""),
                    p["required"],
                    p["available"]
                )
            })
            .collect::<Vec<_>>();
        write!(
            html,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(c["part"].as_str().unwrap_or("")),
            esc(c["function"].as_str().unwrap_or("")),
            esc(c["status"].as_str().unwrap_or("")),
            esc(&differences.join(", "))
        )?;
    }
    html.push_str("</table><h2>Sources and limitations</h2><h3>Unresolved behavior</h3>");
    write!(
        html,
        "<pre>{}</pre><h2>PIO source</h2>",
        data(&r["functions"]["residual"])
    )?;
    if let Some(root) = inline {
        // Only text models emitted by our allocators. Event-compiler scratch
        // and any external tooling trees are outside the public report schema.
        let mut folders = vec![root.to_path_buf()];
        for entry in fs::read_dir(root)? {
            let path = entry?.path();
            if path.is_dir()
                && path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("port-"))
            {
                folders.push(path);
            }
        }
        for folder in folders {
            for entry in fs::read_dir(folder)? {
                let p = entry?.path();
                if p.is_file()
                    && matches!(
                        p.extension().and_then(|s| s.to_str()),
                        Some("sv" | "c" | "h")
                    )
                {
                    let name = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
                    programs.insert(name, fs::read_to_string(p)?);
                }
            }
        }
        for (name, code) in &programs {
            write!(
                html,
                "<details id='model-{}'><summary>{}</summary><pre>{}</pre></details>",
                esc(name),
                esc(name),
                esc(code)
            )?;
        }
        r["implementation_models"] = json!({"output":"embedded","files":programs});
    } else {
        for (name, code) in programs {
            fs::write(dir.join(&name), code)?;
            write!(html, "<p><a href='{name}'>{name}</a></p>")?;
        }
        r["implementation_models"] = json!({"output":"sidecars"});
    }
    let serialized = serde_json::to_string_pretty(&r)?;
    write!(
        html,
        "<details><summary>Full analysis and evidence</summary><pre>{}</pre></details></main></html>",
        esc(&serialized)
    )?;
    fs::write(dir.join("report.json"), serialized)?;
    fs::write(dir.join("report.html"), html)?;
    Ok(())
}
