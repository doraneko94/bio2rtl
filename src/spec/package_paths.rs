//! Static timing for the emitted connections. Clocked Qs break feedback paths.
//! Propagate early and late arrivals separately for sampled and external inputs.
use super::*;

const PS: u64 = 1_000_000_000_000;
#[derive(Clone)]
struct Arrival {
    early: u64,
    late: u64,
    path: String,
}
type Paths = BTreeMap<bool, Arrival>; // true = registered launch
struct Gate {
    out: String,
    arcs: Vec<(String, u64, u64)>,
}
struct Sink {
    net: String,
    pin: String,
    setup: u64,
    hold: u64,
}
#[derive(Default)]
struct Network {
    signals: BTreeMap<String, Paths>,
    gates: Vec<Gate>,
    sinks: Vec<Sink>,
    period: u64,
    phase_width: u64,
    clock_pad: u64,
    enable_pad: u64,
    recovery: u64,
    counter_limit_hz: Option<u64>,
}
fn val(t: &Value, k: &str) -> Result<u64> {
    t[k].as_u64()
        .ok_or_else(|| format!("missing timing field {k}").into())
}
fn spec<'a>(parts: &'a [Value], part: &str) -> Result<&'a Value> {
    Ok(&parts
        .iter()
        .find(|p| p["part"] == part)
        .ok_or("unknown physical part")?["resource"])
}
impl Network {
    fn launch(&mut self, net: &str, unit: &str, t: &Value) -> Result<()> {
        if net != "NC" {
            let a = Arrival {
                early: val(t, "min_clk_q_ps")?,
                late: val(t, "max_clk_q_ps")?,
                path: format!("{unit}.{net}"),
            };
            if self
                .signals
                .insert(net.into(), BTreeMap::from([(true, a)]))
                .is_some()
            {
                return Err("multiple net drivers".into());
            }
        }
        self.period = self.period.max(PS.div_ceil(val(t, "max_clock_hz")?));
        self.recovery = self
            .recovery
            .max(t["clear_release_before_clock_ps"].as_u64().unwrap_or(0));
        self.phase_width = self.phase_width.max(
            t["min_clock_high_low_ps"]
                .as_u64()
                .or(t["min_high_ps"].as_u64())
                .ok_or("missing pulse width")?,
        );
        Ok(())
    }
    fn sink(&mut self, net: &str, pin: &str, t: &Value) -> Result<()> {
        self.sinks.push(Sink {
            net: net.into(),
            pin: pin.into(),
            setup: val(t, "min_setup_ps")?,
            hold: val(t, "min_hold_ps")?,
        });
        Ok(())
    }
    fn packages(&mut self, rows: &[Value], parts: &[Value]) -> Result<()> {
        for a in rows {
            let r = spec(parts, a["part"].as_str().ok_or("no part")?)?;
            let u = a["unit"].as_str().ok_or("no unit")?;
            let pin = |role: &str, lane: Option<usize>| -> Result<&str> {
                let n = &r["pins"][role];
                let n = lane
                    .map_or(n, |i| &n[i])
                    .as_u64()
                    .ok_or("missing pin role")?;
                a["pins"][n.to_string()]
                    .as_str()
                    .ok_or_else(|| "unbound pin".into())
            };
            let t = &r["timing"];
            match r["model"].as_str().unwrap_or("") {
                "resistor_clock" if pin("OUT", None)? == "sample" => (),
                "active_low_por" if pin("RESET_n", None)? == "reset_n" => (),
                "common_select_mux" if pin("enable_n", None)? == "GND" => {
                    for i in 0..val(r, "lanes")? as usize {
                        let y = pin("Y", Some(i))?;
                        if y == "NC" {
                            continue;
                        }
                        let mut arcs = Vec::new();
                        for (role, lane, delay) in [
                            ("select", None, "max_select_y_ps"),
                            ("A", Some(i), "max_data_y_ps"),
                            ("B", Some(i), "max_data_y_ps"),
                        ] {
                            arcs.push((
                                pin(role, lane)?.into(),
                                val(r, "min_input_y_ps")?,
                                val(r, delay)?,
                            ));
                        }
                        self.gates.push(Gate {
                            out: y.into(),
                            arcs,
                        });
                    }
                }
                "positive_d_register" | "tristate_output_register"
                    if pin("CLK", None)? == "sample" =>
                {
                    for i in 0..val(r, "lanes")? as usize {
                        let q = pin("Q", Some(i))?;
                        if q == "NC" {
                            continue;
                        }
                        self.launch(q, u, t)?;
                        self.sink(pin("D", Some(i))?, &format!("{u}.D{i}"), t)?;
                    }
                    if r["model"] == "tristate_output_register" {
                        if pin("OE_n", None)? != "disable" {
                            return Err("unknown publication enable".into());
                        }
                        self.clock_pad = val(t, "max_clk_q_ps")?;
                    } else {
                        if pin("CLR_n", None)? != "reset_n" {
                            return Err("unsupported reset net".into());
                        }
                        self.recovery = self.recovery.max(val(t, "clear_release_before_clock_ps")?);
                    }
                }
                "sample_or_toggle"
                    if pin("CLK", None)? == "sample"
                        && pin("D", None)? == "3V3"
                        && pin("Q_n", None)? == "disable" =>
                {
                    self.launch("disable", u, r)?;
                    self.enable_pad = val(r, "max_clk_q_ps")?;
                }
                m => return Err(format!("unsupported clock or package arc: {m}").into()),
            }
        }
        if self.clock_pad > 0 {
            let reg = rows
                .iter()
                .find_map(|a| {
                    let r = spec(parts, a["part"].as_str()?).ok()?;
                    (r["model"] == "tristate_output_register").then_some(r)
                })
                .ok_or("no publication register")?;
            self.enable_pad += val(&reg["timing"], "max_oe_q_ps")?;
        }
        Ok(())
    }
    fn packed(&mut self, rows: &[Value], parts: &[Value], clk: &str) -> Result<()> {
        let bank = |unit: &str| spec(parts, unit.split('#').next().ok_or("no packed part")?);
        for a in rows {
            let u = a["unit"].as_str().ok_or("no channel")?;
            if a["role"] == "sample timebase" {
                continue;
            }
            if a["CLK"] == clk {
                let bound = a["package_binding"]["unit"].as_str();
                let r = bank(bound.unwrap_or(u))?;
                let t = if bound.is_some() { &r["timing"] } else { r };
                let q = format!("{u}.Q");
                self.launch(&q, bound.unwrap_or(u), t)?;
                let d = a["D"].as_str().ok_or("unbound register D")?;
                if d == "Q_n" {
                    self.sink(&q, u, t)?
                } else {
                    let driver = d
                        .strip_suffix("[0]")
                        .filter(|q| self.signals.contains_key(*q))
                        .unwrap_or(d);
                    self.sink(driver, u, t)?;
                }
                if a["Q_to_gpio"].is_u64() {
                    self.clock_pad = self.clock_pad.max(val(t, "max_clk_q_ps")?);
                }
            } else {
                let r = &a["part_timing"];
                if r["model"] != "binary_counter" || a["level_inverted"] != false {
                    return Err("uncharacterized counter clock path".into());
                }
                let net = a["CLK"].as_str().ok_or("unbound counter clock")?;
                let src = self
                    .signals
                    .get(net)
                    .and_then(|p| p.get(&true))
                    .ok_or("counter has no sampled clock driver")?;
                // Pulse distortion at the sampled clock driver can shorten a high or low by tCQmax - tCQmin.
                self.period = self.period.max(
                    src.late - src.early + 1000 * val(r, "min_high_ns")?.max(val(r, "min_low_ns")?),
                );
                let counter_rate = val(r, "max_input_hz")?;
                self.counter_limit_hz = Some(
                    self.counter_limit_hz
                        .map_or(counter_rate, |v| v.min(counter_rate)),
                );
                self.period = self.period.max(PS.div_ceil(2 * counter_rate));
                let channel = val(a, "channel")?;
                for bit in a["bio_gpio_to_Q_bit"]
                    .as_object()
                    .ok_or("missing counter taps")?
                    .values()
                {
                    self.gates.push(Gate {
                        out: format!("{u}.channel{channel}.Q[{bit}]"),
                        arcs: vec![(
                            net.into(),
                            val(r, "min_clk_q_ps")?,
                            (r["max_clk_q_ns"].as_f64().ok_or("missing ripple delay")? * 1000.)
                                .ceil() as u64,
                        )],
                    });
                }
            }
        }
        Ok(())
    }
    fn arrivals(&self, net: &str) -> Option<Paths> {
        if let Some(p) = self.signals.get(net) {
            return Some(p.clone());
        }
        if net == "GND" || net == "3V3" {
            return Some(Paths::new());
        }
        net.strip_prefix("GPIO")?.parse::<u8>().ok()?;
        Some(BTreeMap::from([(
            false,
            Arrival {
                early: 0,
                late: 0,
                path: net.into(),
            },
        )]))
    }
    fn solve(&mut self, timing: &Value) -> Result<Value> {
        let mut gates = std::mem::take(&mut self.gates);
        while !gates.is_empty() {
            let n = gates.len();
            let mut pending = vec![];
            for g in gates {
                let mut paths = Paths::new();
                let mut ready = true;
                for (net, min, max) in &g.arcs {
                    let Some(ps) = self.arrivals(net) else {
                        ready = false;
                        break;
                    };
                    for (kind, p) in ps {
                        let early = p.early + min;
                        let late = p.late + max;
                        let a = paths.entry(kind).or_insert(Arrival {
                            early,
                            late: 0,
                            path: String::new(),
                        });
                        a.early = a.early.min(early);
                        if late > a.late {
                            a.late = late;
                            a.path = format!("{} -> {}", p.path, g.out);
                        }
                    }
                }
                if ready {
                    if self.signals.insert(g.out, paths).is_some() {
                        return Err("multiple drivers".into());
                    }
                } else {
                    pending.push(g)
                }
            }
            if n == pending.len() {
                return Err("cycle or unavailable timing arc".into());
            }
            gates = pending;
        }
        let mut period = self.period.max(2 * self.phase_width);
        let mut critical = "clock pulse width or package limit".to_owned();
        let mut skew = i64::MAX;
        let mut external_setup = 0;
        let mut external_hold = 0;
        let mut violations = Vec::new();
        let mut shortest = String::new();
        for sink in &self.sinks {
            for (reg, p) in self.arrivals(&sink.net).ok_or("undriven endpoint")? {
                if reg {
                    let required = p.late + sink.setup;
                    if required > period {
                        period = required;
                        critical = format!("{} -> {}", p.path, sink.pin);
                    }
                    let margin = p.early as i64 - sink.hold as i64;
                    if margin < 0 {
                        violations.push(json!({"net":sink.net,"sink":sink.pin,"margin_ps":margin}));
                    }
                    if margin < skew {
                        skew = margin;
                        shortest = format!("{} -> {}", sink.net, sink.pin);
                    }
                } else {
                    external_setup = external_setup.max(p.late + sink.setup);
                    external_hold = external_hold.max(sink.hold.saturating_sub(p.early));
                }
            }
        }
        let family = &timing["nominal_rate_family"];
        let rate = &timing["rate_max_hz"];
        let from_pwm = rate.is_object();
        let upper = if from_pwm {
            val(rate, "numerator")?
                .checked_div(val(rate, "denominator")?)
                .ok_or("invalid PWM period")?
        } else {
            let resistance = family["R_ohm"][0].as_u64().ok_or("unknown clock tuning")?;
            let min_div = family["dividers"]
                .as_array()
                .and_then(|s| s.iter().filter_map(|v| v["factor"].as_u64()).min())
                .ok_or("no divider")?;
            val(family, "K")?
                .checked_div(resistance)
                .and_then(|v| v.checked_div(min_div))
                .ok_or("invalid oscillator setting")?
        };
        let nominal = &timing["nominal_hz"];
        let installed_period_ps = nominal["denominator"].as_u64().and_then(|d| {
            PS.checked_mul(d)?
                .checked_div(nominal["numerator"].as_u64()?)
        });
        let mut waveform = Vec::new();
        let mut phase_limited = None;
        for d in family["dividers"].as_array().into_iter().flatten() {
            let Some(duty) = d["min_half_cycle_percent"].as_u64() else {
                continue;
            };
            let div = val(d, "factor")?;
            let r_min = family["R_ohm"][0].as_u64().ok_or("missing minimum RSET")?;
            let nominal_max = val(family, "K")?
                .checked_div(r_min.checked_mul(div).ok_or("invalid oscillator divider")?)
                .ok_or("invalid resistance")?;
            let half_ps = (PS * duty / 100)
                .checked_div(nominal_max)
                .ok_or("invalid oscillator limit")?;
            let ceiling = nominal_max.min(
                (PS * duty / 100)
                    .checked_div(self.phase_width)
                    .ok_or("unknown clock pulse width")?,
            );
            phase_limited = Some(ceiling.max(phase_limited.unwrap_or(0)));
            waveform.push(json!({"divider":div,"nominal_max_hz":nominal_max,"pulse_limited_max_hz":ceiling,
                "shorter_phase_min_ps_at_nominal_max":half_ps,"min_clock_pulse_met_at_nominal_max":half_ps>=self.phase_width}));
        }
        let logic = PS / period;
        // The PWM upper endpoint is an actual enumerated setting. Clock stretching
        // to an arbitrary package ceiling would require a new divider search.
        let possible =
            if skew < 0 || (from_pwm && logic < upper) || (!from_pwm && phase_limited.is_none()) {
                None
            } else {
                Some(phase_limited.unwrap_or(upper).min(logic))
            };
        let sampled_input = |hz: u64, denominator: u64| -> Option<Value> {
            if from_pwm
                || hz == 0
                || denominator == 0
                || (external_setup == 0 && external_hold == 0)
            {
                return None;
            }
            let level = PS
                .checked_mul(denominator)?
                .div_ceil(hz)
                .checked_add(external_setup)?
                .checked_add(external_hold)?;
            Some(json!({"high_low_strictly_longer_than_ps":level,
                "same_polarity_events_per_second_strictly_below":{"numerator":PS,"denominator":level.checked_mul(2)?}}))
        };
        let installed_input = nominal["numerator"]
            .as_u64()
            .zip(nominal["denominator"].as_u64())
            .and_then(|(n, d)| sampled_input(n, d));
        Ok(
            json!({"model_class":"CONDITIONAL_ESTIMATE","setup_period_ps_at_zero_skew":period,"setup_ceiling_hz":logic,"critical_path":critical,
        "max_capture_minus_launch_skew_ps_for_hold":(skew!=i64::MAX).then_some(skew),"limiting_hold_endpoint":shortest,"insufficient_hold_paths":violations,"hold_interpretation":"A negative margin means the specified early arrival cannot guarantee hold at this skew. Actual violations depend on device delay and routing.",
        "zero_skew_hold_closed":skew>=0,"maximum_estimated_sampling_hz":possible,"nominal_oscillator_tuning_ceiling_hz":(!from_pwm).then_some(upper),"pwm_pio_ceiling_hz":from_pwm.then_some(upper),
        "async_input_at_installed_nominal":installed_input,"async_input_at_modeled_ceiling":possible.and_then(|f|sampled_input(f,1)),
        "counter_device_input_ceiling_hz":self.counter_limit_hz,"oscillator_phase_checks":waveform,"setup_slack_ps_at_installed_nominal_zero_skew":installed_period_ps.map(|p|i128::from(p)-i128::from(period)),"oscillator_settings":family,"installed_rset_ohm":timing["settings"]["SET_to_Vplus_ohm"],"nominal_installed_rate_hz":timing["nominal_hz"],"input_setup_ps":external_setup,"input_hold_ps":external_hold,"min_clock_high_low_ps":self.phase_width,"clock_to_published_pad_max_ps":self.clock_pad,"first_enable_path_max_ps":(self.enable_pad>0).then_some(self.enable_pad),
        "largest_documented_clear_recovery_ps":(self.recovery>0).then_some(self.recovery),"reset_release_scope":"Correct reset polarity, sequencing and full recovery before the first sample are prerequisites.","clock_skew_setup_rule":"Add adverse launch-minus-capture skew and PCB delays to the path budget.","conditions":"3.3 V +/-0.3 V, -40 to 85 C logic tables at 50 pF. Ideal clock distribution and wires, stable inputs and completed reset recovery. Oscillator duty table assumes 5 pF, 5 kohm and the stated divider. Check clock-tree loading, tolerance, jitter, board parasitics and pad slew.","aperture_rule":"For all phases, maintain each level longer than a sample period plus input setup and hold; allow additional clock jitter.","guaranteed_board_hz":null,"hardware":"NOT_TESTED"}),
        )
    }
}
pub(super) fn analyze(c: &Value, parts: &[Value]) -> Result<Value> {
    if let Some(windows) = c["phase_control"]["settling_windows"].as_array() {
        return Ok(json!({"status":"UNKNOWN","settling_windows":windows,
            "reason":"3.3 V board-level min/max delays, reset recovery, loading, clock skew and source period bounds are unqualified.",
            "guaranteed_sample_rate_hz":null}));
    }
    let mut network = Network::default();
    if let Some(wires) = c["external_wiring"].as_array() {
        let clk = c["external_sample_clock"]
            .as_str()
            .ok_or("unknown cross-chip sample clock")?;
        network.packed(wires, parts, clk)?;
        return network.solve(&c["timing"]);
    }
    let rows = c["assignments"].as_array().ok_or("no package wiring")?;
    if c["package_conditions"].is_object() {
        let oscillator = rows
            .iter()
            .find(|a| a["role"] == "sample timebase")
            .ok_or("missing oscillator")?;
        let clk = format!(
            "{}.OUT",
            oscillator["unit"].as_str().ok_or("no clock unit")?
        );
        network.packed(rows, parts, &clk)?;
        network.solve(oscillator)
    } else {
        network.packages(rows, parts)?;
        network.solve(&c["timing"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fast_short_path_rejects_every_frequency_despite_a_long_setup_budget() {
        let mut network = Network::default();
        let t = json!({"min_clk_q_ps":1000,"max_clk_q_ps":19500,"max_clock_hz":45000000,"min_clock_high_low_ps":6500,"min_setup_ps":2000,"min_hold_ps":1500});
        network.launch("drive", "A", &t).unwrap();
        network.sink("drive", "B.D", &t).unwrap();
        let clock = json!({"nominal_rate_family":{"R_ohm":[20000,400000],"dividers":[{"factor":1}],"K":200000000000_u64}});
        let result = network.solve(&clock).unwrap();
        assert_eq!(
            result["setup_period_ps_at_zero_skew"],
            PS.div_ceil(45_000_000)
        );
        assert_eq!(result["max_capture_minus_launch_skew_ps_for_hold"], -500);
        assert!(result["maximum_estimated_sampling_hz"].is_null());
    }
}
