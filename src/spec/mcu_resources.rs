//! Resource-checked MCU routes attached to the existing product screen.
use super::*;

#[derive(Default)]
struct Claims {
    pads: BTreeMap<String, String>,
    timers: BTreeMap<String, (String, BTreeSet<usize>)>,
}

impl Claims {
    fn pad(&mut self, pin: &str, signal: &str) -> bool {
        match self.pads.entry(pin.into()) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(signal.into());
                true
            }
            std::collections::btree_map::Entry::Occupied(e) => e.get() == signal,
        }
    }

    fn timer(&mut self, name: &str, channel: usize, capacity: u64, setting: &str) -> bool {
        if channel == 0 || channel as u64 > capacity {
            return false;
        }
        let entry = self
            .timers
            .entry(name.into())
            .or_insert_with(|| (setting.into(), BTreeSet::new()));
        entry.0 == setting && entry.1.insert(channel)
    }
}

fn clock_setting(contract: &Value, hz: u64) -> Option<(u64, &'static str)> {
    if contract["quantum_divider_raw"]
        .as_u64()
        .is_some_and(|q| q < 65536 || q & 65535 != 0)
    {
        return None;
    }
    super::pico_service::sample_counts(&contract["sample_period_seconds"], hz).ok()
}

fn plan(method: &str, resources: Value, remaining: &str) -> Value {
    json!({"method":method,"execution":"PERIPHERAL_AND_CPU","conditional":false,"design_candidate":true,
           "resources":resources,"cpu_role":remaining,"guaranteed_sample_hz":null,"hardware":"NOT_TESTED"})
}

fn sampled_dma(g: &FunctionGraph, d: &Value, base: &Value) -> Option<Value> {
    let k = g.kernel.as_ref()?;
    if k.inputs.is_empty() || !k.inputs.is_disjoint(&k.outputs) {
        return None;
    }
    let r = &d["resource"];
    let profile = &d["peripheral_profile"];
    // A one-word program, one unjoined RX FIFO and one request-paced DMA channel.
    let program = ".program sampler\n.wrap_target\nin pins, 32\n.wrap\n";
    let words = strobe::words(program);
    if r["blocks"].as_u64()? == 0
        || r["sm_per_block"].as_u64()? == 0
        || (words as u64) > r["words_per_block"].as_u64()?
        || profile["fifo_words_per_direction"].as_u64()? < 1
        || profile["dma_channels"].as_u64()? < 1
        || profile["dma_endpoint"] != "PIO0.RXF0"
        || profile["dma_request"] != "DREQ_PIO0_RX0"
    {
        return None;
    }
    let cost = workload::dma_sample_budget(d, base)?;
    let hz = cost["clock_hz"].as_u64()?;
    let period = &g.evidence["sample_contract"];
    let timing = clock_setting(period, hz);
    let grid = timing.and_then(|(cycles, _)| {
        (1..=32u64)
            .find(|n| cycles.is_multiple_of(*n) && (1..=65536).contains(&(cycles / n)))
            .map(|n| (cycles / n, n - 1))
    });
    let mut candidate = plan(
        "PIO snapshot with request-paced DMA",
        json!({
        "block":0,"sm":0,"instruction_offset":0,"instruction_words":words,"program":"wrap: IN PINS, 32 [delay]; wrap to first instruction",
        "in_base":0,"input_synchronizers":"enabled","autopush_bits":32,"rx_fifo_capacity_words":profile["fifo_words_per_direction"],"rx_words_per_sample":1,
        "sm_clock_divider":grid.map(|v|v.0),"instruction_delay":grid.map(|v|v.1),
        "gpio_bio_to_gp":k.mapping(0..d["max_gpio"].as_u64()? as usize)?,"gpio_function":"Input pads enabled, PIO observes synchronized pads. Fixed-direction outputs stay with SIO.",
        "dma_channel":0,"dreq":profile["dma_request"],"dreq_number":profile["dreq_number"],"from":profile["dma_endpoint"],"to":"aligned SRAM snapshot word","transfer":"32-bit, count=1, no address increment, no chaining. Arm before enabling SM; CPU acknowledges DMA and reloads count/trigger after consuming each word.",
        "interrupts":[]}),
        "Poll DMA completion, publish the previous staged word via SIO, evaluate the original state transfer on the mailbox value and rearm before the next acquisition.",
    );
    candidate["budget"] = cost;
    candidate["configured_cpu_clocks_per_sample"] = json!(timing.map(|v| v.0));
    candidate["setting_origin"] = json!(timing.map(|v| v.1));
    candidate["peripheral_rate_hz"] =
        json!(grid.map(|(div, delay)| hz as f64 / (div * (delay + 1)) as f64));
    candidate["reason"] = json!(
        "PIO fixes the input aperture; the CPU must service each transfer before the next sample. FIFO stalls, DMA arbitration, reset priming and variable SIO publication latency require verification. Strict pad timing remains open."
    );
    if grid.is_none()
        || candidate["budget"]["memory_fits"] != true
        || timing.is_some_and(|(cycles, _)| {
            cycles
                <= candidate["budget"]["service_cycles"]
                    .as_u64()
                    .unwrap_or(u64::MAX)
        })
    {
        candidate["design_candidate"] = false.into();
        candidate["reason"] =
            "This schedule does not fit the clock grid, CPU deadline or SRAM reservation.".into();
    }
    Some(candidate)
}

fn count_capture(g: &FunctionGraph, d: &Value) -> Option<Value> {
    let profile = &d["peripheral_profile"];
    let pins = &profile["counter_capture"];
    let timer = pins["timer"].as_str()?;
    let (id, hold) = g
        .features
        .iter()
        .find(|(_, f)| f.kind == Kind::DataHold && f.evidence["complete_pads"] == true)?;
    let src = hold.evidence["count_source"].as_str()?;
    let counter = g.features.get(src)?;
    if counter.kind != Kind::Counter
        || counter.evidence["operation"] != "increment on sampled edge"
        || counter.evidence["overflow"] != "wrap"
        || hold.evidence["during_count_reset"] != "clear"
        || hold.evidence["simultaneous_order"] != "count then capture"
        || counter.evidence["clear_active_high"] != true
        || hold.initial != "0"
        || counter.initial != "0"
        || hold.evidence["clear_gpio_active_high"] != counter.evidence["clear_gpio"]
        || !g
            .connections
            .iter()
            .any(|e| e["from"] == src && e["to"] == *id && e["width"] == hold.width)
        || counter.width != hold.width
        || !(1..=32).contains(&hold.width)
        || hold.width as u64 > pins["bits"].as_u64()?
        || ![&hold.edge, &counter.edge]
            .iter()
            .all(|edge| matches!(edge.as_str(), "rising" | "falling"))
        || profile["dma_channels"].as_u64()? == 0
        || profile["dma_endpoint"] != "TIM2.CCR2"
        || profile["dma_request"] != "TIM2_CH2"
    {
        return None;
    }
    let n = profile["timer_channels"][timer].as_u64()?;
    let mut claims = Claims::default();
    let arr = (1u64 << hold.width) - 1;
    let setting = format!("TI1FP1 external clock mode 1; PSC=0, ARR={arr}");
    if !claims.timer(timer, 1, n, &setting) || !claims.timer(timer, 2, n, &setting) {
        return None;
    }
    for (key, bio) in [
        ("count_pin", counter.input? as u64),
        ("capture_pin", hold.input? as u64),
        ("clear_pin", counter.evidence["clear_gpio"].as_u64()?),
    ] {
        if !claims.pad(pins[key].as_str()?, &format!("GPIO{bio}")) {
            return None;
        }
    }
    for (i, pin) in hold.outputs.keys().enumerate() {
        if !claims.pad(
            pins["publication_pins"].get(i)?.as_str()?,
            &format!("GPIO{pin}"),
        ) {
            return None;
        }
    }
    let mut c = plan(
        "Timer external count and independent capture to SRAM",
        json!({"timer":timer,"shared_counter":setting,"width":hold.width,"ch1_count_edge":counter.edge,"ch2_capture_edge":hold.edge,"ccmr":"CH1 direct TI1, CH2 direct TI2, DIV1; enable both, select CC1P and CC2P for listed edges","alternate_function":pins["af"],"output_bit_to_count_bit":hold.outputs,"pads":claims.pads,
        "dma":"DMA1 channel 1, DMAMUX1 channel 0, CC2DE. 32-bit CCR2 to aligned SRAM word, count 1 circular; latest completed capture.","dreq":profile["dma_request"],"from":profile["dma_endpoint"],"to":"SRAM captured count","buffer_bytes":4,"interrupts":["clear-input EXTI or sampled software reset service"],"gpio_publication":"software-masked write on one GPIO bank at the following sample"}),
        "Implement priority reset, exclude stale DMA on restart, stage captured value, and publish on the next BIO-equivalent sample.",
    );
    c["reason"]="Raw clock and capture edges must correspond to observed BIO samples. Hold count/capture inactive across reset service; establish count before capture on coincident requests. Validate atomic DMA handoff, overcapture, publication schedule and IRQ latency. Clock input limit and service ceiling are unqualified.".into();
    Some(c)
}

fn tiny_cpu(g: &FunctionGraph, d: &Value) -> Option<Value> {
    let profile = &d["peripheral_profile"];
    let pads = profile["available_pa"]
        .as_array()?
        .iter()
        .map(|p| p.as_u64().map(|i| i as usize))
        .collect::<Option<Vec<_>>>()?;
    let k = g.kernel.as_ref()?;
    let wiring = k.mapping(pads)?;
    let w = workload::estimate(g, d, &wiring);
    let (cycles, origin) = clock_setting(
        &g.evidence["sample_contract"],
        profile["clock_hz"].as_u64()?,
    )?;
    let ok = w["worker_memory_fits"] == true
        && w["estimated_period_cycles"]
            .as_u64()
            .is_some_and(|c| c < cycles)
        && cycles <= profile["period_counts_max"].as_u64()?;
    Some(
        json!({"method":"Timer-paced CPU on routed PORTA pins","execution":"CPU_DATAPATH","conditional":false,"design_candidate":ok,
        "reason":if ok {"Fits the single-port worker reservation and selected period. Check SRAM headroom for stack, oscillator tolerance and publication latency."}else{"Worker reservation or selected timer/CPU period does not fit this implementation."},
        "cpu_role":"Snapshot PORTA, publish previous outputs, evaluate all state and manage overflow.","resources":{"timer":"TCA0 SINGLE normal, DIV1","PER":cycles-1,"clock":profile["clock_setup"],"setting_origin":origin,"bio_to_porta_bit":wiring,"interrupts":[]},"budget":w}),
    )
}

/// A captured edge replaces only a proven single-bit detector. The tick still
/// drives the CPU recurrence and the previous-state publication.
fn sampled_capture(g: &FunctionGraph, d: &Value) -> Option<Value> {
    let k = g.kernel.as_ref()?;
    let c = g.circuits.as_ref()?;
    let live = c.needed(&BTreeMap::new());
    let (&root, &(input, edge)) = c.sample_edges.iter().find(|(n, (pin, e))| {
        live.contains(n)
            && k.inputs.contains(&(*pin as usize))
            && matches!(*e, "rising" | "falling")
    })?;
    let profile = &d["peripheral_profile"];
    let capture = &profile["edge_capture"];
    let pin = capture["source_pin"].as_str()?;
    let mut claims = Claims::default();
    let pin_bit: usize = pin.strip_prefix("PA")?.parse().ok()?;
    let pa = if let Some(pads) = profile["available_pa"].as_array() {
        pads.iter()
            .filter_map(Value::as_u64)
            .map(|n| n as usize)
            .collect()
    } else {
        (0..d["sample_port"]["pa0_up_pins"].as_array()?.len()).collect::<Vec<_>>()
    };
    let mut free = pa.iter().copied().filter(|i| *i != pin_bit);
    if !claims.pad(pin, &format!("GPIO{input}")) {
        return None;
    }
    for &bit in k.inputs.iter().filter(|&&bit| bit != input as usize) {
        claims.pad(&format!("PA{}", free.next()?), &format!("GPIO{bit}"));
    }
    let free: Vec<_> = free.map(|p| format!("PA{p}")).collect();
    let output_pads = if free.len() >= k.outputs.len() {
        free
    } else {
        d["sample_port"]["additional_gpio_banks"]
            .as_object()?
            .iter()
            .find_map(|(bank, pads)| {
                let pads = pads.as_array()?;
                (bank != "PA" && pads.len() >= k.outputs.len()).then(|| {
                    pads.iter()
                        .filter_map(Value::as_u64)
                        .map(|p| format!("{bank}{p}"))
                        .collect()
                })
            })?
    };
    for (&bit, pad) in k.outputs.iter().zip(output_pads) {
        if !claims.pad(&pad, &format!("GPIO{bit}")) {
            return None;
        }
    }
    let port = if d["sample_port"].is_object() {
        &d["sample_port"]
    } else {
        profile
    };
    let (ticks, origin) =
        clock_setting(&g.evidence["sample_contract"], port["clock_hz"].as_u64()?)?;
    if !(2..=port["period_counts_max"].as_u64()?).contains(&ticks) {
        return None;
    }
    let mut candidate = plan(
        "Periodic CPU publication with edge capture",
        json!({
        "timer":capture["timer"],"capture_bits":capture["bits"],"sample_timer":capture["period_timer"],"sample_top":ticks-1,"sample_timer_hz":port["clock_hz"],"period_origin":origin,"route":capture["route"],"mode":capture["mode"],"edge":edge,"edge_net":root,"bio_gpio":input,"gpio":claims.pads,"dma_channels_used":0,"interrupts":[]}),
        "At each sample poll the capture flag, read its timestamp and acknowledge it. Use this one edge for the named Boolean net. Evaluate the remaining word transfer and publish the previous staged output on one port.",
    );
    candidate["reason"]="Requires one-to-one correspondence between raw and sampled edges, initialized input history, no short missed pulses, and an unambiguous side of each acquisition boundary. Poll and clear before overwrite. Timer wrap, phase, publication latency and the CPU budget for this handler remain open.".into();
    Some(candidate)
}

/// Combine a physically separate static PWM unit with the capture and publication
/// timers. The first staged output may need software control during pin handoff.
fn capture_with_pwm(g: &FunctionGraph, d: &Value, capture: &Value) -> Option<Value> {
    let resources = &capture["resources"];
    let period = &g.evidence["sample_contract"];
    let (clocks, origin) = clock_setting(period, timer::MODEL_CLOCK_HZ)?;
    let clock = json!({"bio_clock_hz":timer::MODEL_CLOCK_HZ,"quantum_divider_raw":clocks.checked_mul(65536)?});
    for unit in d["additional_pwm_timers"].as_array()? {
        if unit["name"] == resources["timer"] || unit["name"] == resources["sample_timer"] {
            continue;
        }
        let placement = timer::model(g, &clock, d, unit, &BTreeSet::new());
        for binding in placement["assignments"].as_array()? {
            let Some(samples) = binding["period_samples"].as_u64() else {
                continue;
            };
            let feature = g.features.get(binding["function"].as_str()?)?;
            if feature.outputs.len() != 1 || !matches!(feature.kind, Kind::Pwm | Kind::Periodic) {
                continue;
            }
            if feature.kind == Kind::Pwm {
                let w = feature.evidence["sampled_output_after_each_tick"].as_array()?;
                if w.len() < 2
                    || (0..w.len())
                        .filter(|&i| w[i] == 1 && w[(i + w.len() - 1) % w.len()] == 0)
                        .count()
                        != 1
                {
                    continue;
                }
            }
            let pin = binding["pin"].as_str()?.split_whitespace().next()?;
            let signal = format!("GPIO{}", binding["BIO_output"].as_u64()?);
            let mut pins = resources["gpio"].as_object()?.clone();
            if pins.get(pin).is_some_and(|v| v != &signal) {
                continue;
            }
            let old = pins.iter().find(|(_, v)| **v == signal)?.0.clone();
            pins.remove(&old);
            pins.insert(pin.to_string(), json!(signal));
            let mut candidate = capture.clone();
            candidate["method"] = "Independent timer PWM, edge capture and CPU publication".into();
            candidate["resources"]["gpio"] = json!(pins);
            candidate["resources"]["pwm"] = binding.clone();
            candidate["resources"]["pwm_clock_setup"] = unit["clock_setup"].clone();
            candidate["resources"]["sample_clock_origin"] = origin.into();
            candidate["resources"]["output_rate_hz"] =
                json!(timer::MODEL_CLOCK_HZ as f64 / (clocks * samples) as f64);
            candidate["cpu_role"]="Service capture, keep any phase value needed by the remaining transfer, and publish residual GPIO. Exclude the PWM bit from CPU GPIO writes after handoff.".into();
            candidate["conditions"] = json!([
                "Use a common tick and align PWM CNT to the first published sample. Keep the pad at its initialized value until that boundary. Switching its alternate function must preserve the first edge and DATA/OE order.",
                "Verify timer launch, CPU handoff and IRQ/bus delays; no physical pin deadline has been proved."
            ]);
            return Some(candidate);
        }
    }
    None
}

pub(super) fn proposals(g: &FunctionGraph, d: &Value, configs: &[Value]) -> Vec<Value> {
    let cpu = configs.iter().find(|c| {
        c["devices"].get(d["part"].as_str().unwrap_or("")).is_some()
            && c["internal_cpu_model"]["estimated_period_cycles"].is_number()
    });
    let capture = sampled_capture(g, d);
    let combined = capture.as_ref().and_then(|c| capture_with_pwm(g, d, c));
    [
        cpu.and_then(|c| sampled_dma(g, d, &c["internal_cpu_model"])),
        count_capture(g, d),
        combined,
        capture,
        tiny_cpu(g, d),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timer_channel_ownership_includes_shared_counter_and_pad_mux() {
        let mut r = Claims::default();
        assert!(r.timer("TIM2", 1, 2, "external; ARR=255"));
        assert!(!r.timer("TIM2", 2, 2, "internal; ARR=63"));
        assert!(r.timer("TIM2", 2, 2, "external; ARR=255"));
        assert!(!r.timer("TIM2", 2, 2, "external; ARR=255"));
        assert!(!r.timer("TIM2", 3, 2, "external; ARR=255"));
        assert!(r.pad("PA1", "TI2"));
        assert!(!r.pad("PA1", "SPI1.SCK"));
    }

    #[test]
    fn pwm_and_capture_need_distinct_counters_and_routable_pads() {
        let mut g = FunctionGraph::new("sampled outputs");
        g.add(Feature {
            kind: Kind::Pwm,
            width: 2,
            input: None,
            edge: "quantum".into(),
            initial: "0".into(),
            history: None,
            outputs: BTreeMap::from([(12, 0)]),
            evidence: json!({"sampled_output_after_each_tick":[1,0,0,0]}),
        });
        let capture = json!({"resources":{"timer":"capture","sample_timer":"tick","gpio":{"PA0":"GPIO2","PA1":"GPIO12"}}});
        let mut device = json!({"part":"timer package","additional_pwm_timers":[{"name":"wave","bits":16,"pins":["PA5 (CH1)"],"period_register":"ARR","compare_registers":["CCR1"]}]});
        let assigned = capture_with_pwm(&g, &device, &capture).unwrap();
        assert_eq!(assigned["resources"]["pwm"]["settings"]["ARR"], 3999);
        assert_eq!(assigned["resources"]["gpio"]["PA5"], "GPIO12");
        assert!(assigned["resources"]["gpio"]["PA1"].is_null());
        device["additional_pwm_timers"][0]["name"] = "tick".into();
        assert!(capture_with_pwm(&g, &device, &capture).is_none());
        device["additional_pwm_timers"][0]["name"] = "wave".into();
        device["additional_pwm_timers"][0]["pins"][0] = "PA0 (CH1)".into();
        assert!(capture_with_pwm(&g, &device, &capture).is_none());
        g.evidence = json!({"sample_contract":{"quantum_divider_raw":98304}});
        assert!(capture_with_pwm(&g, &device, &capture).is_none());
    }

    #[test]
    fn snapshot_dma_requires_a_whole_route_and_enough_service_time() {
        let database: Vec<Value> =
            serde_json::from_str(include_str!("../../technology/deployment/devices.json")).unwrap();
        let chip = database.iter().find(|d| d["part"] == "RP2040").unwrap();
        let mut g = FunctionGraph::new("sample");
        g.kernel = Some(cpu::Kernel::from_words(
            crate::word_updates::gpio::WordKernel {
                body: String::new(),
                inputs: 3,
                outputs: 4,
                operators: 1,
            },
        ));
        let base = json!({"estimated_period_cycles":100,"cycles":{"timer_poll_clear_and_rearm":15},"worker_ram_reservation_bytes":512});
        let route = sampled_dma(&g, chip, &base).unwrap();
        assert_eq!(route["design_candidate"], true);
        assert_eq!(route["resources"]["instruction_words"], 1);
        assert_eq!(route["resources"]["rx_words_per_sample"], 1);
        for (pointer, value) in [
            ("/resource/words_per_block", json!(0)),
            ("/resource/sm_per_block", json!(0)),
            ("/peripheral_profile/dma_channels", json!(0)),
            ("/peripheral_profile/dma_request", json!("DREQ_SPI0_RX")),
            ("/peripheral_profile/fifo_words_per_direction", json!(0)),
        ] {
            let mut unavailable = chip.clone();
            *unavailable.pointer_mut(pointer).unwrap() = value;
            assert!(sampled_dma(&g, &unavailable, &base).is_none(), "{pointer}");
        }
        let mut busy = base.clone();
        busy["estimated_period_cycles"] = json!(1_000_000);
        assert_eq!(
            sampled_dma(&g, chip, &busy).unwrap()["design_candidate"],
            false
        );
    }
}
