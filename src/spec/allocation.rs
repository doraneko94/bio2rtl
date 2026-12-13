//! Enumerate physical counter channels and timing sources. Each allocation owns
//! its channel; auxiliary flip-flops are real BOM items with explicit wiring.
use super::*;
const LIMIT: usize = 256;
#[derive(Clone, Default)]
pub(super) struct Design {
    pub(super) devices: BTreeMap<String, usize>,
    channels: BTreeMap<String, usize>,
    pub(super) assignments: Vec<Value>,
    missing: Vec<String>,
    clock: Option<String>,
}
impl Design {
    pub(super) fn part(&mut self, d: &Value) -> String {
        let name = d["part"].as_str().unwrap();
        let n = self.devices.entry(name.into()).or_default();
        *n += 1;
        format!("{name}#{n}")
    }
    fn channel(&mut self, d: &Value) -> (String, usize) {
        let name = d["part"].as_str().unwrap();
        let used = self.channels.entry(name.into()).or_default();
        let capacity = d["resource"]["lanes"].as_u64().unwrap() as usize;
        let unit = *used / capacity + 1;
        let channel = *used % capacity + 1;
        *used += 1;
        self.devices.insert(name.into(), unit);
        (format!("{name}#{unit}"), channel)
    }
}
pub(super) const MAX_DISCRETE_PACKAGES: u64 = 9;

pub(super) fn supply(d: &Value) -> bool {
    matches!((d["io_mv"][0].as_u64(),d["io_mv"][1].as_u64()),(Some(l),Some(h)) if l<=3300 && 3300<=h)
}
fn dc_link(driver: &Value, receiver: &Value) -> Option<Value> {
    let levels = &driver["output_levels_mv_at_3300"];
    let thresholds = &receiver["threshold_mv_at_3300"];
    let low = thresholds[0].as_i64()? - levels[0].as_i64()?;
    let high = levels[1].as_i64()? - thresholds[1].as_i64()?;
    Some(
        json!({"voltage_mv":3300,"max_dc_load_ua":driver["dc_load_ua"],"low_margin_mv":low,"high_margin_mv":high,"within_dc_levels":low>=0 && high>=0}),
    )
}
fn taps(f: &Feature, width: usize) -> Option<BTreeMap<u8, usize>> {
    if f.outputs.is_empty() {
        return None;
    }
    if f.evidence["family"] == "edge-sequence" {
        let p = &f.evidence["properties"];
        let cycle = p["cycle"].as_str()?;
        if p["reset_output"] != 0 || p["prefix"] != "" {
            return None;
        }
        let tap = (0..width).find(|&bit| {
            let period = 2_usize << bit;
            cycle.len() == period
                && cycle
                    .bytes()
                    .enumerate()
                    .all(|(i, v)| v == b'0' + (((i + 1) >> bit) & 1) as u8)
        })?;
        return Some(BTreeMap::from([(*f.outputs.keys().next()?, tap)]));
    }
    (matches!(f.kind, Kind::Counter | Kind::Divider)
        && f.width <= width
        && f.initial.bytes().all(|v| v == b'0')
        && f.history == Some(0))
    .then(|| f.outputs.clone())
}
struct Catalog<'a> {
    parts: &'a [Value],
    dff: Option<&'a Value>,
    osc: Option<&'a Value>,
    inv: Option<&'a Value>,
    clock: &'a Value,
}
impl Catalog<'_> {
    fn sample_clock(&self, design: &mut Design) -> Option<String> {
        if let Some(source) = &design.clock {
            return Some(source.clone());
        }
        let osc = self.osc?;
        let r = &osc["resource"];
        let (bio, q) = (
            self.clock["bio_clock_hz"].as_u64(),
            self.clock["quantum_divider_raw"].as_u64(),
        );
        let (rate_num, rate_den) = match (bio, q) {
            (None, None) => (r["nominal_hz"].as_u64()?, 1),
            (Some(b), Some(q)) if b > 0 && q >= 65536 && q & 65535 == 0 => (b, q >> 16),
            _ => return None,
        };
        let product = u128::from(r["oscillator_hz_ohm"].as_u64()?) * u128::from(rate_den);
        let low = u128::from(r["rset_range_ohm"][0].as_u64()?);
        let high = u128::from(r["rset_range_ohm"][1].as_u64()?);
        let (div, resistance) = r["div_choices"].as_array()?.iter().find_map(|setting| {
            let denom = u128::from(rate_num) * u128::from(setting["factor"].as_u64()?);
            let ohms = product.checked_div(denom)?;
            (product.is_multiple_of(denom) && (low..=high).contains(&ohms))
                .then_some((setting, ohms as u64))
        })?;
        let u = design.part(osc);
        let source = format!("{u}.OUT");
        design.assignments.push(json!({"role":"sample timebase","unit":u,"nominal_hz":{"numerator":rate_num,"denominator":rate_den},
            "nominal_rate_family":{"formula_hz":"K / (DIV * R_ohm)","K":r["oscillator_hz_ohm"],"dividers":r["div_choices"],"R_ohm":r["rset_range_ohm"],"scope":"Nominal resistor tuning only; downstream setup and propagation further limit the assembly."},"settings":{"DIV":div["pin"],"divider":div["factor"],"SET_to_Vplus_ohm":resistance,"bypass":"V+ to GND per datasheet"},
            "origin":if bio.is_none(){"candidate operating point; original clock unspecified"}else{"configured nominal frequency"},
            "tolerance":"Nominal frequency only; resistor availability, tolerance, oscillator error and startup must meet the application contract."}));
        design.clock = Some(source.clone());
        Some(source)
    }
    fn stage_outputs(
        &self,
        design: &mut Design,
        id: &str,
        source: &str,
        outputs: &BTreeMap<u8, usize>,
    ) -> Option<()> {
        let clock = design.clock.clone()?;
        let dff = self.dff?;
        for (pin, bit) in outputs {
            let unit = design.part(dff);
            design.assignments.push(json!({"role":"publish preceding sample","function":id,"unit":unit,"CLK":clock,"D":format!("{source}[{bit}]"),"Q_to_gpio":pin,"PRE_n":"3.3 V","CLR_n":"active-low initialization"}));
        }
        Some(())
    }
    fn choices(&self, base: &Design, id: &str, f: &Feature) -> Vec<Design> {
        let mut choices = Vec::new();
        if f.kind == Kind::LogicGate
            && f.edge == "level"
            && f.outputs.len() == 1
            && f.evidence["truth_table"] == json!([1, 0])
            && let (Some(d), Some(pin), Some(out)) = (self.inv, f.input, f.outputs.keys().next())
        {
            let mut design = base.clone();
            let unit = design.part(d);
            design.assignments.push(json!({"function":id,"unit":unit,"A":format!("GPIO{pin}"),"Y":format!("GPIO{out}"),"logic":"Inversion after each active input observation","startup_output_by_input":f.evidence["startup_output_by_input"],"condition":"Use after BIO initialization and allow input to settle. The IC immediately follows the pin, while BIO only follows observations. Cold output, minimum dwell and pad latency require qualification.","part_timing":d["resource"]}));
            choices.push(design);
        }
        if f.kind == Kind::Periodic
            && f.width == 1
            && f.initial == "0"
            && let Some(d) = self.dff
        {
            let mut design = base.clone();
            if let Some(clk) = self.sample_clock(&mut design) {
                let u = design.part(d);
                design.assignments.push(json!({"function":id,"unit":u,"CLK":clk,"D":"Q_n","PRE_n":"3.3 V","CLR_n":"active-low initialization","Q":"internal phase","period_sample_ticks":2}));
                if self
                    .stage_outputs(&mut design, id, &format!("{u}.Q"), &f.outputs)
                    .is_some()
                {
                    choices.push(design);
                }
            }
        }
        if f.kind == Kind::ShiftRegister
            && f.initial.bytes().all(|v| v == b'0')
            && let Some(pin) = f.input
        {
            for part in self.parts.iter().filter(|d| {
                d["resource"]["model"] == "shift_with_storage"
                    && supply(d)
                    && d["resource"]["width"]
                        .as_u64()
                        .is_some_and(|n| f.width as u64 <= n)
            }) {
                let mut design = base.clone();
                if let Some(clk) = self.sample_clock(&mut design) {
                    let u = design.part(part);
                    design.assignments.push(json!({"function":id,"unit":u,"SER":format!("GPIO{pin}"),"SRCLK":clk,"RCLK":clk,"bio_gpio_to_Q_bit":f.outputs,
                        "settings":"During initialization hold OE_n high and SRCLR_n low; strobe RCLK to copy zero into storage. Release clear and enable outputs at the initialized boundary.",
                        "part_timing":part["resource"]}));
                    choices.push(design);
                }
            }
        }
        for d in self
            .parts
            .iter()
            .filter(|d| d["resource"]["model"] == "binary_counter" && supply(d))
        {
            let r = &d["resource"];
            let width = r["width"].as_u64().unwrap() as usize;
            let cascade = r["cascade"]["carry_edge"] == r["edge"]
                && r["cascade"]["output_bit"].as_u64() == Some(width as u64 - 1)
                && r["cascade"]["direction"] == "up"
                && r["cascade"]["reset_to"] == 0;
            let Some(outputs) = taps(f, if cascade { width.max(f.width) } else { width }) else {
                continue;
            };
            let Some(pin) = f.input else { continue };
            let mut design = base.clone();
            let invert = r["edge"] != f.edge;
            let signal = if f.evidence["family"] != "edge-sequence" {
                let Some(dff) = self.dff else {
                    continue;
                };
                let Some(clk) = self.sample_clock(&mut design) else {
                    continue;
                };
                let u = design.part(dff);
                design.assignments.push(json!({"role":"input sample","unit":u,"D":format!("GPIO{pin}"),"CLK":clk,"PRE_n":"3.3 V","CLR_n":"active-low initialization"}));
                format!("{u}.{}", if invert { "Q_n" } else { "Q" })
            } else if invert {
                let Some(inv) = self.inv else { continue };
                let u = design.part(inv);
                design
                    .assignments
                    .push(json!({"role":"edge inversion","unit":u,"input":format!("GPIO{pin}")}));
                format!("{u}.Y")
            } else {
                format!("GPIO{pin}")
            };
            let (u, ch) = design.channel(d);
            design.assignments.push(json!({"function":id,"unit":u,"channel":ch,"CLK":signal,"bio_gpio_to_Q_bit":outputs,
                "settings":r["settings"],"reset":r["reset"],"part_timing":r,"level_inverted":invert}));
            if let (Some(limit), Some(source)) = (
                r["max_input_hz"].as_u64(),
                design
                    .assignments
                    .iter()
                    .find(|a| a["role"] == "sample timebase"),
            ) {
                let hz = &source["nominal_hz"];
                if let (Some(n), Some(den)) = (hz["numerator"].as_u64(), hz["denominator"].as_u64())
                {
                    // The same polarity can recur only once per two sampled levels.
                    let available = u128::from(limit) * 2 * u128::from(den);
                    if available < u128::from(n) {
                        continue;
                    }
                    design.assignments.last_mut().unwrap()["counter_frequency_check"] = json!({
                        "max_same_polarity_edges_hz":{"numerator":n,"denominator":2*den},
                        "counter_limit_hz":limit,"headroom_ratio":{"numerator":available.to_string(),"denominator":n},
                        "scope":"Counter alone at nominal sample rate; excludes PCB and complete path timing."});
                }
            }
            if f.evidence["family"] != "edge-sequence"
                && let Some(ff) = self.dff
            {
                let links = [dc_link(&ff["resource"], r), dc_link(r, &ff["resource"])];
                if links
                    .iter()
                    .flatten()
                    .any(|v| v["within_dc_levels"] == false)
                {
                    continue;
                }
                design.assignments.last_mut().unwrap()["dc_levels_capture_to_counter_and_back"] =
                    json!(links);
            }
            if r["max_input_hz"].is_null() {
                design
                    .missing
                    .push(format!("{u}: 3.3 V timing envelope uncharacterized"));
            }
            let stages = outputs.values().max().copied().unwrap_or(0) / width + 1;
            if stages > 1
                && let Some(delay) = r["max_clk_q_ns"].as_f64()
                && let Some(ff) = self.dff
            {
                let ff = &ff["resource"];
                let stages_ps = (delay * 1000.0).ceil() as u64 * stages as u64;
                if let (Some(q), Some(setup)) =
                    (ff["max_clk_q_ps"].as_u64(), ff["min_setup_ps"].as_u64())
                {
                    let path_ps = q + stages_ps + setup;
                    design.assignments.last_mut().unwrap()["capture_path"] = json!({"counter_stages":stages,"cell_path_ps":path_ps,"excludes":"PCB, load in excess of the specified test condition, oscillator jitter and clock skew"});
                    if let Some(hz) = design
                        .assignments
                        .iter()
                        .find(|a| a["role"] == "sample timebase")
                        .map(|a| &a["nominal_hz"])
                        && u128::from(path_ps) * u128::from(hz["numerator"].as_u64().unwrap())
                            >= 1_000_000_000_000 * u128::from(hz["denominator"].as_u64().unwrap())
                    {
                        design.missing.push(format!("{id}: nominal period is too short for the guaranteed cascaded capture path"));
                    }
                }
            }
            let mut source = format!("{u}.channel{ch}.Q");
            let mut complete = true;
            for stage in 0..stages {
                if stage > 0 {
                    let (unit, ch) = design.channel(d);
                    let input = format!("{source}[{}]", width - 1);
                    source = format!("{unit}.channel{ch}.Q");
                    design.assignments.push(json!({"function":id,"role":"carry cascade","unit":unit,"channel":ch,"CLK":input,"reset":r["reset"],"part_timing":r,
                        "stage_lsb":stage*width,"cumulative_counter_delay_ns":r["max_clk_q_ns"].as_f64().map(|delay|delay*(stage+1) as f64),"settling":"Allow cumulative propagation from the first count input through all active ripple stages before capture."}));
                }
                let local = outputs
                    .iter()
                    .filter(|(_, bit)| **bit / width == stage)
                    .map(|(pin, bit)| (*pin, bit % width))
                    .collect();
                if f.evidence["family"] != "edge-sequence"
                    && self
                        .stage_outputs(&mut design, id, &source, &local)
                        .is_none()
                {
                    complete = false;
                    break;
                }
            }
            if !complete {
                continue;
            }
            choices.push(design);
        }
        choices
    }
    // Bind one independent function externally, using the same channel choices,
    // sampling registers and pin-stage rules as a fully discrete assembly.
    // Enumerate each cut, without claiming exhaustiveness for larger partitions.
    fn hybrid(&self, g: &FunctionGraph, clock: &Value, device: &Value) -> Vec<Value> {
        let mut results = Vec::new();
        if g.model != "Quantum sample transfer" || !g.residual.is_empty() {
            return results;
        }
        for (id, f) in &g.features {
            if !matches!(f.kind, Kind::Counter | Kind::Periodic)
                || g.connections.iter().any(|e| {
                    e["from"]
                        .as_str()
                        .is_some_and(|a| g.features.contains_key(a))
                        && e["to"].as_str().is_some_and(|b| g.features.contains_key(b))
                        && (e["from"] == *id || e["to"] == *id)
                })
            {
                continue;
            }
            let external = BTreeSet::from([id.clone()]);
            let Some(mcu) = super::strobe::subset(g, clock, device, &external) else {
                continue;
            };
            if mcu["assignments"].as_array().is_none_or(Vec::is_empty)
                || !mcu["unassigned"].as_array().is_some_and(Vec::is_empty)
            {
                continue;
            }
            let base = Design {
                clock: Some("GP0 PWM0A".into()),
                ..Default::default()
            };
            for design in self.choices(&base, id, f) {
                if !design.missing.is_empty() {
                    continue;
                }
                let mut mixed = mcu.clone();
                mixed["implementation"] = json!("PWM strobe, PIO and external logic");
                let mut parts = design.devices;
                parts.insert(device["part"].as_str().unwrap().into(), 1);
                mixed["devices"] = json!(parts);
                mixed["external_function"] = json!(id);
                mixed["external_wiring"] = json!(design.assignments);
                mixed["external_sample_clock"] = json!(base.clock);
                mixed["cross_chip_clock"] = json!(
                    "Connect GP0 PWM0A to each external positive-edge sample and publication clock. Common GND, 3.3 V. Hold counter resets through sampler reset. External inputs must remain stable from the FF aperture through the PIO observation. Align initialized outputs before enabling the strobe."
                );
                mixed["timing"]["output_skew_instruction_cycles"] = Value::Null;
                mixed["timing"]["external_domain"] = json!(
                    "External publication occurs on the PWM pad edge plus FF clock-to-Q; PIO publication takes the synchronized strobe, WAIT, then two clk_sys ticks. Board skew, recovery and setup/hold are unverified."
                );
                mixed["timing"]["external_frequency_limit_hz"] = json!(
                    mixed["external_wiring"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(|a| a["part_timing"]["max_input_hz"].as_u64())
                        .min()
                );
                if let Some(limit) = mixed["timing"]["external_frequency_limit_hz"].as_u64() {
                    // Reuse the same-polarity bound, at most one count per two samples.
                    let max = mixed["timing"]["rate_max_hz"].clone();
                    if u128::from(max["numerator"].as_u64().unwrap())
                        > 2 * u128::from(limit) * u128::from(max["denominator"].as_u64().unwrap())
                    {
                        continue;
                    }
                }
                results.push(mixed);
            }
        }
        results
    }
}
/// Resolve interchangeable packages before graph matching and package counting.
/// Exact timing recipes bind separately against characterized 3.3 V arcs.
fn standard_parts(db: &[Value], sampled_counter_path: bool) -> Vec<Value> {
    let mut omitted = BTreeSet::new();
    for standard in db.iter().filter(|d| supply(d)) {
        let Some(group) = standard["standard_for"].as_array() else {
            continue;
        };
        let alternatives: Vec<_> = group.iter().filter_map(Value::as_str).collect();
        // A sampled counter recipe checks DC margins and launch/capture timing.
        // Select a characterized member only for the roles that require those arcs.
        let characterized = |d: &Value| {
            let r = &d["resource"];
            match r["model"].as_str() {
                Some("binary_counter") => {
                    r["max_input_hz"].is_number() && r["max_clk_q_ns"].is_number()
                }
                Some("sample_or_toggle") => {
                    r["max_clk_q_ps"].is_number() && r["min_setup_ps"].is_number()
                }
                Some("positive_d_register") => r["timing"]["max_clk_q_ps"].is_number(),
                _ => false,
            }
        };
        let preferred = if sampled_counter_path && !characterized(standard) {
            db.iter()
                .find(|d| {
                    d["part"]
                        .as_str()
                        .is_some_and(|name| alternatives.contains(&name))
                        && supply(d)
                        && characterized(d)
                })
                .unwrap_or(standard)
        } else {
            standard
        };
        for name in alternatives.into_iter().chain(standard["part"].as_str()) {
            if preferred["part"] != name {
                omitted.insert(name);
            }
        }
    }
    db.iter()
        .filter(|d| !d["part"].as_str().is_some_and(|p| omitted.contains(p)))
        .cloned()
        .collect()
}

pub(super) fn sampling_ff(db: &[Value]) -> Option<&Value> {
    db.iter().find(|p| {
        supply(p)
            && p["resource"]["model"] == "complementary_d_register"
            && p["resource"]["independent_preset"] == true
            && p["resource"]["edge"] == "rising"
    })
}

pub(super) fn search(g: &FunctionGraph, clock: &Value, dir: &Path) -> Result<Value> {
    let (db, hash) = crate::deploy::selection::catalog(None)?;
    let all = db.as_array().ok_or("invalid resource catalog")?;
    let standard = standard_parts(all, false);
    let parts = standard.as_slice();
    let model = |n: &str| {
        parts
            .iter()
            .find(|d| d["resource"]["model"] == n && supply(d))
    };
    let timed = g.features.values().any(|f| {
        f.evidence["family"] != "edge-sequence" && f.input.is_some() && taps(f, f.width).is_some()
    });
    let sampled = standard_parts(all, timed);
    let sample_model = |name: &str| {
        sampled
            .iter()
            .find(|d| supply(d) && d["resource"]["model"] == name)
    };
    let catalog = Catalog {
        parts: &sampled,
        dff: sample_model("sample_or_toggle").or_else(|| sampling_ff(&sampled)),
        osc: model("resistor_clock"),
        inv: model("inverter"),
        clock,
    };

    let mut setups = Vec::new();
    let mut search = super::search::Search::new(LIMIT);
    let base = Design {
        missing: g.residual.clone(),
        ..Default::default()
    };
    // Only quotient interchangeable, independent sampled counters. Pin labels
    // stay on the emitted wiring. Connected counters and externally constrained
    // pads each keep their own search variable.
    let mut groups = BTreeMap::<String, Vec<(&String, &Feature)>>::new();
    for (id, f) in &g.features {
        let isolated = !g.connections.iter().any(|e| {
            e["from"]
                .as_str()
                .is_some_and(|x| g.features.contains_key(x))
                && e["to"].as_str().is_some_and(|x| g.features.contains_key(x))
                && (e["from"] == *id || e["to"] == *id)
        });
        let key = if isolated
            && clock["input_windows"].as_array().is_none_or(Vec::is_empty)
            && g.model == "Quantum sample transfer"
            && f.kind == Kind::Counter
            && f.input.is_some()
            && g.features
                .values()
                .filter(|other| other.input == f.input)
                .count()
                == 1
        {
            let mut taps = f.outputs.values().copied().collect::<Vec<_>>();
            taps.sort();
            format!(
                "counter/{}/{}/{}/{:?}/{taps:?}",
                f.width, f.edge, f.initial, f.history
            )
        } else {
            id.clone()
        };
        groups.entry(key).or_default().push((id, f));
    }
    // Decide how many lanes use each recipe. A dual/quad package is still
    // allocated by Design::channel, across all groups. The final recipe takes
    // the remaining lanes, so permutations never enter the traversal.
    let mut groups = groups.into_values().collect::<Vec<_>>();
    groups.sort_by_cached_key(|group| catalog.choices(&base, group[0].0, group[0].1).len());
    let mut decisions = Vec::new();
    for group in &groups {
        let count = catalog.choices(&base, group[0].0, group[0].1).len();
        for recipe in 0..count.saturating_sub(1).max(1) {
            decisions.push((group, recipe, count));
        }
    }
    let choices = |(group, recipe, count): &(&Vec<(&String, &Feature)>, usize, usize),
                   (design, assigned): &(Design, usize)| {
        if *count == 0 {
            let mut partial = design.clone();
            partial.missing.extend(
                group.iter().map(|(id, _)| {
                    format!("{id}: no compatible fixed-function channel or timebase")
                }),
            );
            return vec![(partial, 0)];
        }
        let final_decision = recipe + 2 >= *count;
        let mut result = Vec::new();
        let mut prefix = design.clone();
        for split in *assigned..=group.len() {
            if *count == 1 {
                if split == group.len() {
                    result.push((prefix.clone(), 0));
                }
            } else if final_decision {
                let tail = group[split..]
                    .iter()
                    .try_fold(prefix.clone(), |state, (id, f)| {
                        catalog.choices(&state, id, f).into_iter().nth(*recipe + 1)
                    });
                if let Some(state) = tail {
                    result.push((state, 0));
                }
            } else {
                result.push((prefix.clone(), split));
            }
            if let Some((id, f)) = group.get(split) {
                let Some(choice) = catalog.choices(&prefix, id, f).into_iter().nth(*recipe) else {
                    break;
                };
                prefix = choice;
            }
        }
        result
    };
    search.visit(&decisions, (base,0), &choices, &mut |(design,_)| {
        let status = if design.assignments.is_empty() {
            "UNSUPPORTED"
        } else if design.missing.is_empty() {
            "CONDITIONAL MATCH"
        } else {
            "PARTIAL MATCH"
        };
        setups.push(json!({
            "status":status,"devices":design.devices,"assignments":design.assignments,
            "unassigned":design.missing,"qualification":"NOT_TESTED",
            "conditions":if design.assignments.iter().any(|a|a.get("bio_gpio_to_Q_bit").is_some()){
                "Compare initialized, settled outputs. Assert counter clear through sampler initialization. Verify recovery, clock error, input setup/hold, pulse width, output load and ripple settling."
            }else{
                "Compare initialized observations under each assignment's input, publication and timing conditions. Verify pad settling and output loading."
            }
        }));
        false
    });
    if let (Some(single), Some(bank)) = (catalog.dff, sample_model("positive_d_register")) {
        let packed = setups
            .iter()
            .filter_map(|d| super::registers::pack(d, single, bank))
            .collect::<Vec<_>>();
        setups.extend(packed);
    }
    setups.extend(super::counter_ports::capture_register(g, parts, clock));
    setups.extend(super::shift_ports::configurations(g, parts, clock));
    setups.extend(super::counter_ports::configurations(g, parts, clock));
    let phase_variants = setups
        .iter_mut()
        .flat_map(|base| super::phase_source::configurations(base, parts, clock))
        .collect::<Vec<_>>();
    setups.extend(phase_variants);
    setups.extend(super::connected_ports::configuration(g, parts, clock));
    setups.extend(super::discrete_capture::edge_clocked(g, parts, clock));
    let capture = g
        .circuits
        .as_ref()
        .and_then(|c| c.parallel_capture.as_ref())
        .and_then(super::discrete_capture::PackagePlan::capture);

    let mut clock_design = Design::default();
    if catalog.sample_clock(&mut clock_design).is_some()
        && let Some(plan) = capture.as_ref()
    {
        let name = "Discrete sampled capture with registered publication";
        let bind = |p: &super::discrete_capture::PackagePlan| {
            super::discrete_capture::bind(p, name, all, &clock_design.assignments[0])
        };
        if let Some(c) = bind(plan) {
            if let Ok(paths) = super::package_paths::analyze(&c, all)
                && let Some(alternate) = plan.delay_publication(&paths["insufficient_hold_paths"])
                && let Some(mut wired) = bind(&alternate)
                && let Ok(rechecked) = super::package_paths::analyze(&wired, all)
                && rechecked["zero_skew_hold_closed"] == true
            {
                wired["timing_variant"] = json!("Buffered publication data");
                setups.push(c);
                setups.push(wired);
            } else {
                setups.push(c);
            }
        }
    }
    for d in parts
        .iter()
        .filter(|d| d["resource"]["model"] == "pio" && supply(d))
    {
        setups.push(super::pio::assign(g, clock, d));
        setups.extend(super::timer::synchronized_pwm(g, clock, d));
        if let Some(mut c) = g.kernel.as_ref().and_then(|k| k.configuration(g, d)) {
            let pins = serde_json::from_value(c["assignments"][0]["gpio_bio_to_package"].clone())?;
            c["internal_cpu_model"] = super::workload::estimate(g, d, &pins);
            setups.push(c);
        }
        if let Some(solution) = super::strobe::assign(g, clock, d) {
            setups.push(solution);
            setups.extend(super::strobe::pwm_output(g, clock, d));
            setups.extend(catalog.hybrid(g, clock, d));
        }
    }
    for d in parts
        .iter()
        .filter(|d| d["pwm_timer"].is_object() && supply(d))
    {
        setups.extend(super::timer::capture(g, clock, d));
        setups.push(super::timer::assign(g, clock, d));
        setups.extend(super::timer::multiple(g, clock, d));
    }
    for device in parts
        .iter()
        .filter(|d| d["resource"]["model"] == "pio" && supply(d))
    {
        setups.extend(super::partition::offers(g, device, dir)?);
        if let Some(bank) = super::sample_bank::configuration(g, clock, device, dir)? {
            setups.push(bank);
        }
    }
    if let (Some(relation), Some(cmp)) = (
        g.evidence.get("event_relation"),
        model("cascaded_unsigned_compare"),
    ) {
        setups.extend(super::hierarchical::event_predicates(relation, cmp));
    }
    if g.circuits.is_some() {
        for device in parts
            .iter()
            .filter(|d| d["class"] == "FPGA" && d["profile_io_mv"] == 3300)
        {
            setups.push(json!({"devices":{device["part"].as_str().unwrap():1},"status":"PARTIAL MATCH","implementation":"Sampled RTL on programmable fabric","assignments":[{"scope":"All storage and nets in functions.circuits","rtl":"sampled-circuits.sv","module":"bio_sampled"}],"unassigned":["Sample source, board pins, pad synchronizers, route timing and electrical qualification"],"qualification":"NOT_TESTED"}));
        }
    }
    if let Some(c) = &g.circuits {
        setups.extend(super::cover::configurations(c, parts, clock));
        setups.extend(super::hierarchical::configurations(c, parts));
        setups.extend(super::logic_sites::configurations(c, parts));
    }
    for device in parts
        .iter()
        .filter(|d| d["sample_port"].is_object() && supply(d))
    {
        if let Some(c) = super::sample_port::configuration(g, device, dir)? {
            setups.push(c);
        }
    }
    let controller = g.evidence.get("event_relation").map(|rel|super::fsmd::extract(rel).unwrap_or_else(|err|
        json!({"status":"UNSUPPORTED","reason":err.to_string(),"scope":"Original qualified-event transfers remain in functions.evidence.event_relation."})));
    setups.retain(|c| {
        c["devices"].as_object().is_some_and(|devices| {
            devices.keys().any(|name| {
                parts.iter().any(|p| {
                    p["part"] == name.as_str()
                        && matches!(p["class"].as_str(), Some("MCU" | "MCU-PIO" | "FPGA"))
                })
            }) || devices.values().filter_map(Value::as_u64).sum::<u64>() <= MAX_DISCRETE_PACKAGES
        })
    });
    for setup in &mut setups {
        if clock["tolerance_ps"].is_u64()
            && setup["status"] == "CONDITIONAL MATCH"
            && !setup["block_words_available"].is_number()
            && g.model == "Quantum sample transfer"
        {
            setup["status"] = json!("PARTIAL MATCH");
            setup["unassigned"].as_array_mut().unwrap().push(json!("Clock tolerance, phase alignment and pad delay against the specified BIO deadline are unverified"));
        }
        if setup["logic_family_exception"].is_null()
            && setup["devices"].as_object().is_some_and(|used| {
                used.keys().any(|name| {
                    all.iter().any(|p| {
                        p["standard_for"]
                            .as_array()
                            .is_some_and(|aliases| aliases.iter().any(|item| item == name.as_str()))
                    })
                })
            })
        {
            setup["logic_family_exception"] = json!(
                "The sampled counter path requires characterized launch/capture and input timing at 3.3 V. The HC profile lacks the required timing arcs."
            );
        }
        setup["decision_scope"] = json!("This configuration and these modeled modes only");
        setup["chip_count"] = json!(
            setup["devices"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(Value::as_u64)
                .sum::<u64>()
        );
        if setup["logical_scope"].is_string()
            || setup["package_conditions"].is_object()
            || setup["external_wiring"].is_array()
        {
            setup["package_paths"] = super::package_paths::analyze(setup, all)
                .unwrap_or_else(|e| json!({"status":"UNKNOWN","reason":e.to_string()}));
        }
        super::parts::attach(setup, all)?;
    }
    for setup in &mut setups {
        if setup["logical_scope"].is_string()
            || setup["package_conditions"].is_object()
            || setup["cell_bindings"].is_array()
            || setup["implementation"] == "Functional cell pin mapping"
        {
            setup["package_nets"] = super::architecture::package_nets(setup);
        }
    }
    let mut comparisons = Vec::new();
    for (id, f) in &g.features {
        for d in parts.iter().filter(|d| !d["behavior_family"].is_null()) {
            let family = &f.evidence["family"];
            if family.is_null() || family != &d["behavior_family"] {
                continue;
            }
            let mut checks:Vec<_>=f.evidence["properties"].as_object().into_iter().flatten().filter_map(|(k,v)|{
                let allowed=d["properties"][k].as_array()?;
                Some(json!({"parameter":k,"required":v,"available":allowed,"equal":allowed.contains(v)}))
            }).collect();
            for probe in f.evidence["register_probes"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let reg = probe["selector"].to_string();
                if let (Some(observed), Some(expected)) = (
                    probe["reset_read"].as_u64(),
                    d["reset_register_bytes"][&reg].as_u64(),
                ) {
                    checks.push(json!({"parameter":format!("reset read selector {reg}"),"required":observed,"available":[expected],
                        "equal":observed==expected,"transaction":"S AddrW selector Sr AddrR byte NACK P","source":d["register_reference"],
                        "address_condition":"Uses the candidate's selected address; an address mismatch is an additional independent change."}));
                }
            }
            comparisons.push(json!({"function":id,"part":d["part"],"status":if checks.iter().any(|c|c["equal"]==false){"NO MATCH"}else{"PARTIAL MATCH"},
                "compared":checks,"host_changes":d["adaptation"],"scope":"Direct replacement; remaining register behavior, electrical timing and qualification open"}));
        }
    }
    let specialist_checks = super::specialists::compare(g, parts, &comparisons, &setups);
    let mut result = json!({"specialist_checks":specialist_checks,"configurations":setups,"direct_comparisons":comparisons,"search_nodes":search.visited,"node_limit":LIMIT,"truncated":search.truncated,
        "mcu_peripheral_plans":all.iter().filter(|d|d["peripheral_profile"].is_object()).map(|d|(d["part"].as_str().unwrap(),super::mcu_resources::proposals(g,d,&setups))).collect::<BTreeMap<_,_>>(),"catalog_sha256":hash,"catalog_profiles":all.iter().map(|d|json!({"part":d["part"],"source":d["source"],"class":d["class"],"silicon":d["silicon"],"max_gpio":d["max_gpio"],"max_gpio_source":d["max_gpio_source"],"input_only_gpio":d["input_only_gpio"],"io_mv":d["io_mv"],"target_bus":d["target_bus"],"peripheral_profile":d["peripheral_profile"],"byte_service":d["target_bus"].is_object().then(||super::workload::byte_service(d)),"gpio_banks":d["sample_port"]["additional_gpio_banks"],"modeled_gpio_port_pins":d["sample_port"]["pa0_up_pins"],"model":d["resource"]["model"]})).collect::<Vec<_>>(),
        "discrete_equivalence":if groups.iter().any(|group| group.len() > 1) {"One wiring representative per permutation of independent, identical sampled counter contracts; part counts and lane capacity are preserved."} else {""},"scope":"Enumerates listed counter channels, shared sample clock and individual sample registers; PWM-strobed PIO proposals place programs across available blocks; the five-cycle schedule uses one block. Search limits apply to discrete enumeration; model coverage does not establish global optimality."});
    if let Some(rel) = g.evidence.get("event_relation") {
        result["event_controller"] = json!(controller);
        result["event_pad_interface"] = json!(super::fsmd::pads(rel, parts));
    }
    Ok(result)
}
