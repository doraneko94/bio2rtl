//! Allocate a single physical up-counter. Compare channels share TOP and phase.
use super::*;

pub(super) const MODEL_CLOCK_HZ: u64 = 1_000_000;
pub(super) fn assign(g: &FunctionGraph, clock: &Value, d: &Value) -> Value {
    model(g, clock, d, &d["pwm_timer"], &BTreeSet::new())
}
pub(super) fn model(
    g: &FunctionGraph,
    clock: &Value,
    d: &Value,
    t: &Value,
    skip: &BTreeSet<String>,
) -> Value {
    let pins = t["pins"].as_array().unwrap();
    let (b, q) = (
        clock["bio_clock_hz"].as_u64(),
        clock["quantum_divider_raw"].as_u64(),
    );
    let rate = MODEL_CLOCK_HZ;
    let counts = match (b, q) {
        (None, None) => Some(1),
        (Some(b), Some(q)) if b > 0 && q & 65535 == 0 => rate
            .checked_mul(q >> 16)
            .filter(|n| *n > 0 && n % b == 0)
            .map(|n| n / b),
        _ => None,
    };
    let mut missing = g.residual.clone();
    let mut base = None;
    let mut rows = Vec::new();
    for (id, f) in &g.features {
        if skip.contains(id) {
            continue;
        }
        // PWM features store the initialized pin. A periodic feature stores the
        // initialized counter word and identifies its exposed bit separately.
        if f.kind == Kind::ConfiguredPwm {
            let period = f.evidence["period_ticks"].as_u64().unwrap();
            let capacity = 1u64 << t["bits"].as_u64().unwrap();
            let Some(k) = counts.filter(|k| *k <= capacity / period) else {
                missing.push(format!("{id}: timer period does not fit"));
                continue;
            };
            let first = (f.evidence["phase_initial"].as_u64().unwrap()
                + u64::from(f.evidence["comparison_phase"] == "post-increment"))
                % period
                * k;
            let top = period * k - 1;
            if rows.len() == pins.len() || base.is_some_and(|v| v != (top, first)) {
                missing.push(format!("{id}: shared phase or compare channel unavailable"));
                continue;
            }
            let reg = &t["compare_registers"][rows.len()];
            let max_setting = f.evidence["setting_range"][1].as_u64().unwrap();
            rows.push(json!({"function":id,"timer":t["name"],"pin":pins[rows.len()],"BIO_output":f.outputs.keys().next(),
                "timer_clock_hz":rate,"settings":{t["period_register"].as_str().unwrap():top},
                "compare_register":reg,"compare_ticks_per_setting_unit":k,"supported_static_setting":[0,max_setting.min(period).min((capacity-1)/k)],
                "source_gpio_lsb_first":f.evidence["setting_gpio_lsb_first"],"counter_at_first_published_sample":first,
                "timer_mode":t["mode"],"output_period_seconds":{"numerator":top+1,"denominator":rate},
                "sample_rate_hz_discrete":{"numerator":rate,"denominator_integer_range":[1,capacity/period]},
                "update_condition":"Validated conversion covers constant duty intervals. Live pad acquisition, compare-write latency and first publication require a service implementation."}));
            base = Some((top, first));
            missing.push(format!("{id}: live duty may change each Quantum; compare update and GPIO sampling schedule unverified"));
            continue;
        }
        let waveform = match f.kind {
            Kind::Pwm => f.evidence["sampled_output_after_each_tick"]
                .as_array()
                .and_then(|w| w.iter().map(Value::as_u64).collect::<Option<Vec<_>>>())
                .zip(f.initial.parse::<u64>().ok()),
            Kind::Periodic if f.quantum_periodic() && f.width <= 8 && f.outputs.len() == 1 => {
                usize::from_str_radix(&f.initial, 2).ok().and_then(|seed| {
                    let tap = *f.outputs.values().next()?;
                    if tap >= f.width {
                        return None;
                    }
                    let period = 1usize << (tap + 1);
                    let wave = (1..=period)
                        .map(|tick| ((seed + tick) >> tap & 1) as u64)
                        .collect();
                    Some((wave, (seed >> tap & 1) as u64))
                })
            }
            _ => None,
        };
        let Some((w, initialized)) = waveform else {
            missing.push(format!("{id}: no static compare waveform"));
            continue;
        };
        let Some(k) = counts else {
            missing.push(format!(
                "{id}: sample period cannot be set exactly with the proposed timer clock"
            ));
            continue;
        };
        let n = w.len();
        let rise = (0..n)
            .find(|&i| w[i] == 1 && w[(i + n - 1) % n] == 0)
            .unwrap();
        let capacity = 1u64 << t["bits"].as_u64().unwrap();
        if k > capacity / n as u64 {
            missing.push(format!("{id}: period exceeds counter capacity"));
            continue;
        }
        let top = n as u64 * k - 1;
        let first = (2 * n - rise - 1) as u64 % n as u64 * k;
        if top >= (1 << t["bits"].as_u64().unwrap())
            || rows.len() == pins.len()
            || base.is_some_and(|b| b != (top, first))
        {
            missing.push(format!(
                "{id}: channel, counter width or shared period/phase conflict"
            ));
            continue;
        }
        base = Some((top, first));
        let name = t["compare_registers"][rows.len()].as_str().unwrap();
        rows.push(json!({"function":id,"timer":t["name"],"pin":pins[rows.len()],"BIO_output":f.outputs.keys().next(),
            "timer_clock_hz":rate,"sample_rate_hz_discrete":{"numerator":rate,"denominator_integer_range":[1,capacity/n as u64]},"period_samples":n,"high_samples":w.iter().sum::<u64>(),"initialized_output_matches":initialized == w[n-1],"settings":{t["period_register"].as_str().unwrap():top,name:w.iter().sum::<u64>()*k},"mode":t["mode"],"counter_at_first_published_sample":first}));
        if initialized != w[n - 1] {
            missing.push(format!(
                "{id}: first output-enable transition from reset needs an initialization circuit"
            ));
        }
    }
    let status = if rows.is_empty() {
        "UNSUPPORTED"
    } else if missing.is_empty() {
        "CONDITIONAL MATCH"
    } else {
        "PARTIAL MATCH"
    };
    json!({"devices":{d["part"].as_str().unwrap():1},"status":status,"assignments":rows,"unassigned":missing,
        "timer_tick_hz_proposed":rate,"timer_ticks_per_sample":counts,"clock_setup":t["clock_setup"],
        "remaining_modeled_channels":pins.len()-rows.len(),"source":t["source"],"qualification":"NOT_TESTED",
        "conditions":"Align counter phase to the initialized sample boundary. Proposed clock and mux must be configured before enabling outputs. Pad timing and board clock tolerance require verification."})
}

/// Allocate previously unserved independent waveform groups onto distinct
/// timer instances. Never assign two channels with different TOP/phase to one CNT.
pub(super) fn multiple(g: &FunctionGraph, clock: &Value, d: &Value) -> Option<Value> {
    let extra = d["additional_pwm_timers"].as_array()?;
    let timers = std::iter::once(&d["pwm_timer"]).chain(extra);
    allocate_counters(g, clock, d, timers)
        .filter(|c| c["timers"].as_array().is_some_and(|s| s.len() >= 2))
}

fn allocate_counters<'a>(
    g: &FunctionGraph,
    clock: &Value,
    d: &Value,
    available: impl Iterator<Item = &'a Value>,
) -> Option<Value> {
    let mut assigned = BTreeSet::new();
    let mut rows = Vec::new();
    let mut missing = g.residual.clone();
    let mut timers = Vec::new();
    for t in available {
        let choice = model(g, clock, d, t, &assigned);
        let channels = choice["assignments"].as_array()?;
        for row in channels {
            let id = row["function"].as_str()?;
            if row["initialized_output_matches"] == false {
                missing.push(format!(
                    "{id}: first output-enable transition requires initialization"
                ));
            }
            assigned.insert(id.to_string());
            rows.push(row.clone());
        }
        if !channels.is_empty() {
            timers.push(json!({"timer":t["name"],"clock":t["clock_setup"],"remaining_channels":choice["remaining_modeled_channels"]}));
        }
    }
    if timers.is_empty() {
        return None;
    }
    missing.extend(
        g.features
            .keys()
            .filter(|id| !assigned.contains(*id))
            .map(|id| format!("{id}: no remaining routable compare channel")),
    );
    Some(
        json!({"implementation":"Separate hardware timer counters","devices":{d["part"].as_str()?:1},"assignments":rows,"timers":timers,"status":"PARTIAL MATCH","unassigned":missing,"qualification":"NOT_TESTED","conditions":"Each timer realizes the reported waveform from its stated CNT. Synchronous cross-timer launch and pad phase have not been qualified."}),
    )
}

/// Static, autonomous waveforms have a common Quantum origin. Map disjoint
/// (TOP, initial CNT) groups to real PWM slices with one simultaneous enable.
pub(super) fn synchronized_pwm(g: &FunctionGraph, clock: &Value, d: &Value) -> Option<Value> {
    if g.model != "Quantum sample transfer"
        || !g.residual.is_empty()
        || !g
            .features
            .values()
            .all(|f| matches!(f.kind, Kind::Pwm | Kind::Periodic) && f.outputs.len() == 1)
        || g.connections.iter().any(|e| {
            g.features.contains_key(e["from"].as_str().unwrap_or(""))
                && g.features.contains_key(e["to"].as_str().unwrap_or(""))
        })
    {
        return None;
    }
    let resource = &d["resource"];
    let pairs = resource
        .get("pwm_gpio_pairs_from_gp0")
        .or_else(|| resource.get("pico_pwm_gpio_pairs_from_gp0"))?
        .as_u64()?;
    let sys = resource["pll_clock_hz"].as_u64()?;
    let div = sys / MODEL_CLOCK_HZ;
    if !(1..=255).contains(&div) || div * MODEL_CLOCK_HZ != sys {
        return None;
    }
    let timers = (0..pairs)
        .map(|i| {
            json!({
                "name":i, "bits":16, "pins":[2*i,2*i+1], "compare_registers":["CC_A","CC_B"],
                "period_register":"TOP", "mode":"edge-aligned PWM, compare CNT < CC",
                "clock_setup":{"clk_sys_hz":sys,"integer_divider":div},
                "source":resource["sample_pwm"]["source"]
            })
        })
        .collect::<Vec<_>>();
    let mut c = allocate_counters(g, clock, d, timers.iter())?;
    if !c["unassigned"].as_array()?.is_empty() {
        return None;
    }
    let rows = c["assignments"].as_array()?;
    let k =
        (rows.first()?["settings"]["TOP"].as_u64()? + 1) / rows[0]["period_samples"].as_u64()?;
    let kmax = rows
        .iter()
        .filter_map(|r| r["sample_rate_hz_discrete"]["denominator_integer_range"][1].as_u64())
        .min()?;
    c["implementation"] = json!("Synchronized hardware PWM slices");
    c["status"] = json!("CONDITIONAL MATCH");
    c["cpu_interventions_after_start"] = json!(0);
    c["timing"] = json!({"clk_sys_hz":sys,"pwm_divider":div,"timer_tick_hz":MODEL_CLOCK_HZ,
       "ticks_per_sample":k,"ticks_per_sample_range":[1,kmax],"sample_rate_hz":"timer_tick_hz / integer ticks_per_sample",
       "setting_origin":if clock["bio_clock_hz"].is_null() {"fastest modeled setting; original absolute rate unknown"} else {"matched host Quantum"},
       "logical_channel_skew_timer_ticks":0,"external_pad_delay_ps":null,"physical_time_equivalence":"NOT_TESTED"});
    c["conditions"] = json!(
        "Own the selected PWM slices and pads at reset. Enable all counters with one PWM_EN write. Align that origin to the initialized sample. Each period and compare is an integer multiple of ticks_per_sample. Pad skew, clock tolerance and physical dead time remain unmeasured."
    );
    Some(c)
}

/// Map the measured portion even when a CPU transfer or sampling-equivalence
/// obligation prevents a complete peripheral-only placement.
pub(super) fn capture(g: &FunctionGraph, clock: &Value, d: &Value) -> Vec<Value> {
    let profile = &d["pulse_capture"];
    let Some(kernel) = profile["kernel_hz"].as_u64() else {
        return vec![];
    };
    let max_div = profile["prescaler_modulus"].as_u64().unwrap();
    let mut results = vec![];
    for (id, f) in &g.features {
        if f.kind != Kind::PulseWidth
            || f.width as u64 > profile["counter_bits"].as_u64().unwrap()
            || f.evidence["count_high_ticks"] != true
        {
            continue;
        }
        let mut missing = g.residual.clone();
        missing.extend(g.features.keys().filter(|key| *key != id).cloned());
        let prescale = match (
            clock["bio_clock_hz"].as_u64(),
            clock["quantum_divider_raw"].as_u64(),
        ) {
            (Some(b), Some(q)) if b > 0 && q & 65535 == 0 => kernel
                .checked_mul(q >> 16)
                .filter(|&v| v % b == 0)
                .map(|v| v / b)
                .filter(|n| (1..=max_div).contains(n)),
            (None, None) => Some(kernel / MODEL_CLOCK_HZ),
            _ => None,
        };
        if prescale.is_none() {
            missing.push("No exact capture tick derived from this host clock".into());
        }
        let divisor = prescale.filter(|&n| n > 0);
        missing.extend(["Raw timer edges must correspond to the synchronized BIO samples; asynchronous phase and endpoint rounding are unqualified".into(),
            "Implement and bound GPIO publication, clear priority, overflow/saturation and servicing before capture overwrite".into()]);
        results.push(json!({"implementation":"Timer input capture with pending GPIO service","status":"PARTIAL MATCH","devices":{d["part"].as_str().unwrap():1},"unassigned":missing,"qualification":"NOT_TESTED",
            "assignments":[{"function":id,"peripheral":profile["timer"],"pin":profile["pin"],"BIO_input":f.input,"BIO_output_taps":f.outputs,"capture":profile["mode"],"settings":{"PSC":divisor.map(|n|n-1),"ARR":u32::MAX},"kernel_hz":kernel,"tick_seconds":divisor.map(|n|json!({"numerator":n,"denominator":kernel})),
            "tick_rate_hz_discrete":{"numerator":kernel,"denominator_integer_range":[1,max_div]},"max_ticks_before_wrap":u32::MAX,"sample_origin":if clock.is_null(){"proposed setup; host rate unknown"}else{"checked against associated project"},"source":profile["source"]}]}));
    }
    results
}
