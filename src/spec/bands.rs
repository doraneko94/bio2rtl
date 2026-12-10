//! Screen throughput first, retaining the exact timer grid (or fitted oscillator
//! resistor) as a predicate on each choice. Indices refer to prototype_choices.
use super::*;

#[derive(Clone, Copy)]
struct Grid {
    clock: u64,
    counts: (u64, u64),
    div: (u64, u64),
}
impl Grid {
    fn exact(&self, period_num: u64, period_den: u64) -> Option<(u64, u64)> {
        if period_den == 0 {
            return None;
        }
        let ticks = u128::from(self.clock) * u128::from(period_num);
        (self.div.0..=self.div.1).find_map(|div| {
            let scale = u128::from(period_den) * u128::from(div);
            let count = ticks / scale;
            (ticks.is_multiple_of(scale)
                && (u128::from(self.counts.0)..=u128::from(self.counts.1)).contains(&count))
            .then_some((div, count as u64))
        })
    }
}
fn pair(v: &Value) -> Option<(u64, u64)> {
    let (lo, hi) = (v[0].as_u64()?, v[1].as_u64()?);
    (lo > 0 && hi >= lo).then_some((lo, hi))
}
#[derive(Clone, Copy)]
struct Choice {
    row: usize,
    grid: Grid,
    ceiling: u64,
    resistor_clock: bool,
}
impl Choice {
    fn bounds(self) -> (u64, u64) {
        (
            self.grid
                .clock
                .div_ceil(self.grid.counts.1 * self.grid.div.1),
            self.ceiling
                .min(self.grid.clock / (self.grid.counts.0 * self.grid.div.0)),
        )
    }
}
fn domains(rows: &[Value]) -> Vec<Choice> {
    let mut options = Vec::new();
    for (row, r) in rows.iter().enumerate() {
        let p = &r["performance"];
        let Some(ceiling) = r["modeled_sample_ceiling_hz"].as_u64() else {
            continue;
        };
        if r["assessment"]["throughput_screen_eligible"] == false
            || r["package_paths"]["zero_skew_hold_closed"] == false
            || r["configuration_status"] == "NO MATCH"
            || r["source_period_fit"] == "UNMODELED_QUANTUM"
        {
            continue;
        }
        let package = &r["package_paths"];
        let oscillator = &package["oscillator_settings"];
        if let (Some(clock), Some(resistor)) = (
            oscillator["K"].as_u64(),
            package["installed_rset_ohm"].as_u64().filter(|v| *v > 0),
        ) {
            for phase in package["oscillator_phase_checks"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some((div, phase_limit)) = phase["divider"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .zip(phase["pulse_limited_max_hz"].as_u64())
                else {
                    continue;
                };
                options.push(Choice {
                    row,
                    grid: Grid {
                        clock,
                        counts: (resistor, resistor),
                        div: (div, div),
                    },
                    ceiling: ceiling.min(phase_limit),
                    resistor_clock: true,
                });
            }
        } else if let (Some(clock), Some(counts)) = (
            p["sample_clock_hz"].as_u64(),
            pair(&p["period_counts"]).or_else(|| pair(&p["hardware_period_counts_range"])),
        ) {
            options.push(Choice {
                row,
                grid: Grid {
                    clock,
                    counts,
                    div: pair(&p["hardware_divider_range"]).unwrap_or((1, 1)),
                },
                ceiling,
                resistor_clock: false,
            });
        }
    }
    options
}
fn axes(rows: &[Value], eligible: &BTreeSet<usize>) -> Value {
    let mut costs: BTreeMap<String, Vec<(u64, usize)>> = BTreeMap::new();
    let mut counts = Vec::new();
    for &id in eligible {
        let q = &rows[id]["prices"]["production_bom"];
        if let Some(lines) = q["lines"].as_array()
            && let Some(total) = lines
                .iter()
                .map(|v| v["units"].as_u64())
                .sum::<Option<u64>>()
        {
            counts.push((total, id));
        }
        if let (Some(terms), Some(price)) = (
            q["comparable_basket"].as_str(),
            q["component_subtotal_micros"].as_u64(),
        ) {
            costs
                .entry(format!(
                    "{} / {} / {} / {}",
                    terms,
                    q["currency"].as_str().unwrap_or(""),
                    q["purchase_quantity_per_part"],
                    q["retrieved"].as_str().unwrap_or("")
                ))
                .or_default()
                .push((price, id));
        }
    }
    let cheapest=costs.into_iter().map(|(terms,mut group)|{
        group.sort(); let price=group[0].0;
        json!({"terms":terms,"micros":price,"choices":group.iter().take_while(|x|x.0==price).map(|x|x.1).collect::<Vec<_>>(),
        "price_order_subject_to_exact_setting":group.iter().map(|x|x.1).collect::<Vec<_>>()})
    }).collect::<Vec<_>>();
    let least = counts.iter().map(|x| x.0).min();
    let fastest = eligible
        .iter()
        .filter_map(|i| rows[*i]["modeled_sample_ceiling_hz"].as_u64())
        .max();
    // Only compare like endpoints: this delta is relative to the source's
    // synchronized sample/publication event, before electrical pad delays.
    let deltas: Vec<_> = eligible
        .iter()
        .filter_map(|id| {
            let d = &rows[*id]["digital_publication_delta_ps"];
            Some((
                *id,
                u128::from(d["numerator"].as_u64()?),
                u128::from(d["denominator"].as_u64().filter(|d| *d > 0)?),
            ))
        })
        .collect();
    let closest = deltas
        .iter()
        .min_by(|(_, a, b), (_, c, d)| (a * d).cmp(&(c * b)));
    let closest_ids: Vec<_> = deltas
        .iter()
        .filter(|(_, a, b)| closest.is_some_and(|(_, c, d)| a * d == c * b))
        .map(|(id, _, _)| id)
        .collect();
    json!({"eligible":eligible,"cheapest_complete_bom":cheapest,"fewest_parts":counts.iter().filter(|x|Some(x.0)==least).map(|x|x.1).collect::<Vec<_>>(),"fewest_parts_count":least,
    "fastest":eligible.iter().filter(|i|rows[**i]["modeled_sample_ceiling_hz"].as_u64()==fastest).collect::<Vec<_>>(),
    "closest_modeled_publication":closest_ids,
    "autonomous":eligible.iter().filter(|i|rows[**i]["cpu_service_per_sample"]==0).collect::<Vec<_>>()})
}

pub(super) fn selection(choices: &Value, contract: &Value, startup_discrepancy: bool) -> Value {
    let rows = choices.as_array().map_or(&[][..], Vec::as_slice);
    let domains = domains(rows);
    let raw = contract["quantum_divider_raw"].as_u64();
    let q = raw
        .filter(|v| *v >= 65536 && v.is_multiple_of(65536))
        .map(|v| v / 65536);
    let source = &contract["sample_period_seconds"];
    let host = source["numerator"]
        .as_u64()
        .zip(source["denominator"].as_u64())
        .filter(|(n, d)| *n > 0 && *d > 0);
    let in_scope = contract["gpio_and_state_update_interval_quantum_ticks"] == 1
        && (raw.is_none() || q.is_some());
    let mut cuts = BTreeSet::from([1]);
    let mut settings = Vec::new();
    let mut retuned = Vec::new();
    let mut configured = BTreeSet::new();
    let mut exact_settings = Vec::new();
    for d in domains.iter().filter(|_| in_scope) {
        let (min, max) = d.bounds();
        if min <= max {
            cuts.insert(min);
            cuts.insert(max + 1);
        }
        if d.resistor_clock {
            let path = &rows[d.row]["package_paths"];
            if let Some((low, high)) = pair(&path["oscillator_settings"]["R_ohm"])
                && let Some(limit) = path["oscillator_phase_checks"]
                    .as_array()
                    .and_then(|ws| ws.iter().find(|w| w["divider"] == d.grid.div.0))
                    .and_then(|w| w["pulse_limited_max_hz"].as_u64())
            {
                let lower = d.grid.clock.div_ceil(high * d.grid.div.0);
                let upper = (d.grid.clock / (low * d.grid.div.0))
                    .min(d.ceiling)
                    .min(limit);
                if lower <= upper {
                    cuts.insert(lower);
                    cuts.insert(upper + 1);
                    retuned.push(json!({"choice":d.row,"divider":d.grid.div.0,"K":d.grid.clock,"sample_hz_min":lower,"sample_hz_max":upper,
                      "rset_ohms":"K / (divider * requested sample rate)","assembly_price":null}));
                }
            }
        }
        if let Some((num, den)) = host
            && let Some((div, count)) = d.grid.exact(num, den)
            && rows[d.row]["configured_period_meets_conditional_budget"] != false
            && (u128::from(den) <= u128::from(d.ceiling) * u128::from(num)
                || (!d.resistor_clock
                    && rows[d.row]["estimated_period_cycles"]
                        .as_u64()
                        .is_some_and(|cycles| {
                            u128::from(num) * u128::from(d.grid.clock)
                                >= u128::from(cycles) * u128::from(den)
                        })))
        {
            configured.insert(d.row);
            exact_settings.push(json!({"choice":d.row,"divider":div,"count":count,"unit":if d.resistor_clock {"ohms"} else {"timer ticks"}}));
        }
        if min > max {
            continue;
        }
        settings.push(json!({"choice":d.row,"formula":if d.resistor_clock {"K / (installed R * DIV), nominal"}else{"target clock / (integer DIV * integer counts)"},"numerator":d.grid.clock,"counts_or_fitted_ohms":[d.grid.counts.0,d.grid.counts.1],"divider":[d.grid.div.0,d.grid.div.1],"integer_sample_hz_envelope":[min,max]}));
    }
    let starts = cuts.into_iter().collect::<Vec<_>>();
    let mut bands = Vec::new();
    for (i, lo) in starts.iter().enumerate() {
        let hi = starts.get(i + 1).map(|v| v - 1);
        let ids = domains
            .iter()
            .filter(|d| {
                in_scope && {
                    let (a, b) = d.bounds();
                    a <= *lo && *lo <= b
                }
            })
            .map(|d| d.row)
            .collect();
        let retuning: BTreeSet<_> = retuned
            .iter()
            .filter(|r| {
                r["sample_hz_min"].as_u64().unwrap() <= *lo
                    && *lo <= r["sample_hz_max"].as_u64().unwrap()
            })
            .map(|r| r["choice"].as_u64().unwrap())
            .collect();
        bands.push(json!({"unpriced_resistor_retuning":retuning,"sample_hz_min":lo,"sample_hz_max":hi,"bio_clock_hz_at_integer_sample_rates":q.map(|q|json!({"min":lo.checked_mul(q),"max":hi.and_then(|v|v.checked_mul(q)),"step":q})), "objectives":axes(rows,&ids)}));
    }
    json!({"configured_settings":exact_settings,"configured_source":host.map(|_|axes(rows,&configured)),"configured_sample_period_seconds":source,"quantum_clocks":q,"timebase_in_scope":in_scope,"source_startup_discrepancy":startup_discrepancy,"settings":settings,"resistor_tuning_families":retuned,"bands":bands,
    "scope":"Integer requested samples/s. Each band lists candidates subject to their exact setting formula. At a known source period the timer divisor is checked exactly. Check initial phase, source retirement, input aperture, output skew and tolerance separately. Oscillator prices cover the fitted resistor. All rates are models; board qualification is NOT_TESTED.",
    "source_clock_rule":"For a single sample per integer Quantum, BIO clock = Q times sample rate. With unknown Q this relation is symbolic."})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranking_tracks_cost_deadlines_and_exact_reload() {
        let mut rows = json!([]);
        for (hz, cycles, cost) in [(1000, 10, 20), (1000, 2, 30), (1000, 1, 1)] {
            rows.as_array_mut().unwrap().push(json!({"modeled_sample_ceiling_hz":hz/cycles,"performance":{"sample_clock_hz":hz,"period_counts":[cycles,1000]},"prices":{"production_bom":{"comparable_basket":"same","component_subtotal_micros":cost}}}));
        }
        rows[2]["package_paths"] = json!({"zero_skew_hold_closed":false});
        let contract = json!({"gpio_and_state_update_interval_quantum_ticks":1,"sample_period_seconds":{"numerator":1,"denominator":125}});
        let check = |r: &Value| selection(r, &contract, false);
        let result = check(&rows);
        assert_eq!(result["configured_source"]["eligible"], json!([1]));
        let best =
            |r: Value| r["bands"][0]["objectives"]["cheapest_complete_bom"][0]["choices"].clone();
        assert_eq!(best(result), json!([0]));
        rows[1]["prices"]["production_bom"]["component_subtotal_micros"] = json!(9);
        assert_eq!(best(check(&rows)), json!([1]));
        rows[1]["prices"]["production_bom"] = Value::Null;
        assert_eq!(best(check(&rows)), json!([0]));
        rows[1]["assessment"]["throughput_screen_eligible"] = json!(false);
        assert_eq!(check(&rows)["configured_source"]["eligible"], json!([]));
        assert!(
            Grid {
                clock: 1000,
                counts: (2, 65536),
                div: (1, 1)
            }
            .exact(1, 123)
            .is_none()
        );
    }
}
