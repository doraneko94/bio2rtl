//! PIO v0 instruction schedules. All sampled SMs read on cycle 0 of a
//! five-instruction-clock frame and publish the preceding sample on cycle 1. Both branches take five.
use super::*;
const FRAME: u64 = 5;
const SYS_HZ: u64 = 12_000_000; // proposed clk_sys setting, not a measured BIO frequency
#[derive(Clone)]
struct Program {
    code: String,
    words: usize,
    entry: String,
    sample: bool,
}
fn program(f: &Feature) -> Option<Program> {
    let mut lines = Vec::<String>::new();
    let (name, entry, sample);
    if f.evidence["family"] == "edge-sequence" {
        name = "edge_sequence";
        entry = "start";
        sample = false;
        let p = &f.evidence["properties"];
        let (prefix, cycle) = (p["prefix"].as_str()?, p["cycle"].as_str()?);
        if cycle.is_empty() || prefix.len() + cycle.len() > 10 {
            return None;
        }
        lines.push("start:".into());
        for (idx, c) in prefix.bytes().chain(cycle.bytes()).enumerate() {
            if idx == prefix.len() {
                lines.push(".wrap_target".into());
            }
            let rising = f.edge == "rising";
            lines.extend([
                format!("wait {} pin 0", u8::from(!rising)),
                format!("wait {} pin 0", u8::from(rising)),
                format!("set pins, {}", c.checked_sub(b'0')?),
            ]);
        }
    } else if matches!(f.kind, Kind::Periodic | Kind::Pwm) && f.outputs.len() == 1 {
        name = "sample_wave";
        entry = "start";
        sample = true;
        let wave: Vec<u8> = if f.kind == Kind::Pwm {
            f.evidence["sampled_output_after_each_tick"]
                .as_array()?
                .iter()
                .map(|v| {
                    v.as_u64()
                        .and_then(|v| u8::try_from(v).ok())
                        .filter(|v| *v <= 1)
                })
                .collect::<Option<_>>()?
        } else {
            if !(1..=8).contains(&f.width) {
                return None;
            }
            let init = usize::from_str_radix(&f.initial, 2).ok()?;
            let bit = *f.outputs.values().next()?;
            (1..=1 << f.width)
                .map(|offset| (((init + offset) >> bit) & 1) as u8)
                .collect()
        };
        if wave.is_empty() {
            return None;
        }
        lines.extend(["start:".into(), "nop [5]".into(), ".wrap_target".into()]);
        let mut start = 0;
        while start < wave.len() {
            let level = wave[start];
            let ticks = wave[start..]
                .iter()
                .take_while(|&&value| value == level)
                .count();
            let mut cycles = ticks as u64 * FRAME;
            let first = cycles.min(32);
            lines.push(format!("set pins, {level} [{}]", first - 1));
            cycles -= first;
            while cycles > 0 {
                let delay = cycles.min(32);
                lines.push(format!("nop [{}]", delay - 1));
                cycles -= delay;
            }
            start += ticks;
        }
    } else if f.kind == Kind::ShiftRegister
        && f.width <= 32
        && f.initial.bytes().all(|v| v == b'0')
        && f.outputs.len() == f.width
        && f.outputs.values().copied().collect::<BTreeSet<_>>() == (0..f.width).collect()
    {
        name = "shift_in";
        entry = "start";
        sample = true;
        lines.extend([
            "start:".into(),
            ".wrap_target".into(),
            "in pins, 1".into(),
            "mov pins, y".into(),
            "mov y, isr [2]".into(),
        ]);
    } else if f.kind == Kind::Counter
        && (1..=32).contains(&f.width)
        && f.input.is_some()
        && f.outputs.values().copied().collect::<BTreeSet<_>>() == (0..f.width).collect()
        && f.outputs.len() == f.width
    {
        let rising = f.edge == "rising";
        name = if rising { "count_rise" } else { "count_fall" };
        entry = if f.history == Some(1) { "high" } else { "low" };
        sample = true;
        let update = |hit, label| {
            if hit {
                format!("jmp x-- {label}")
            } else {
                "nop".into()
            }
        };
        lines.extend([
            ".wrap_target".into(),
            "low:".into(),
            "jmp pin low_high".into(),
            "mov pins, ~x [1]".into(),
            "jmp low [1]".into(),
            "low_high:".into(),
            "mov pins, ~x".into(),
            update(rising, "to_high"),
            "to_high:".into(),
            "jmp high [1]".into(),
            "high:".into(),
            "jmp pin still_high".into(),
            "mov pins, ~x".into(),
            update(!rising, "to_low"),
            "to_low:".into(),
            "jmp low [1]".into(),
            "still_high:".into(),
            "mov pins, ~x [1]".into(),
            "jmp high [1]".into(),
        ]);
    } else {
        return None;
    }
    lines.push(".wrap".into());
    let words = lines
        .iter()
        .filter(|s| !s.starts_with('.') && !s.ends_with(':'))
        .count();
    Some(Program {
        code: format!(".program {name}\n{}\n", lines.join("\n")),
        words,
        entry: entry.into(),
        sample,
    })
}
pub(super) fn assign(g: &FunctionGraph, clock: &Value, d: &Value) -> Value {
    let r = &d["resource"];
    let capacity = r["words_per_block"].as_u64().unwrap_or(0) as usize;
    let sms = r["sm_per_block"].as_u64().unwrap_or(0) as usize;
    let pads = d["max_gpio"].as_u64().unwrap_or(0) as usize;
    let mut stored = BTreeMap::<String, usize>::new();
    let mut sm = Vec::new();
    let mut missing = g.residual.clone();
    let mut pad = 0usize;
    let mut words = 0;
    let mut input_map = BTreeMap::new();
    let mut reason = None;
    let mut sampled = false;
    for (id, f) in &g.features {
        let Some(p) = program(f) else {
            missing.push(format!("{id}: no compatible PIO template"));
            continue;
        };
        let shared = stored.get(&p.code).copied();
        let added = if shared.is_none() { p.words } else { 0 };
        let new_input = f.input.is_some_and(|pin| !input_map.contains_key(&pin));
        if sm.len() == sms
            || words + added > capacity
            || pad + f.outputs.len() + usize::from(new_input) > pads
        {
            missing.push(format!(
                "{id}: block SM, instruction memory or package pin capacity exhausted"
            ));
            continue;
        }
        sampled |= p.sample;
        let offset = *stored.entry(p.code.clone()).or_insert(words);
        words += added;
        let input = f.input.map(|pin| {
            *input_map.entry(pin).or_insert_with(|| {
                let k = pad;
                pad += 1;
                k
            })
        });
        let base = pad;
        pad += f.outputs.len();
        let word_output = matches!(f.kind, Kind::Counter | Kind::ShiftRegister);
        let outputs: BTreeMap<_, _> = f
            .outputs
            .iter()
            .map(|(k, v)| (k, if word_output { base + v } else { base }))
            .collect();
        let initial = u32::from_str_radix(&f.initial, 2).unwrap_or(0);
        sm.push(json!({"function":id,"block":0,"sm":sm.len(),"program_offset":offset,"words":p.words,"entry_label":p.entry,
            "program":p.code,"input_gpio":input,"input_base_and_jmp_pin":input,"out_and_set_base":base,"outputs_bio_to_gpio":outputs,
            "initial_output_word":if word_output { initial } else if f.kind==Kind::Periodic {(initial>>f.outputs.values().next().unwrap())&1} else {initial},"initialize_X_to":!initial,"shift_control":"IN_SHIFTDIR=left, AUTOPUSH=0, initialize ISR=Y=0", "fifo_words":0,"dma_channels":0,"cpu_interventions_after_start":0}));
    }
    let bio = clock["bio_clock_hz"].as_u64();
    let q = clock["quantum_divider_raw"].as_u64();
    let mut sys = SYS_HZ;
    let divider = if sampled {
        match (bio, q) {
            (Some(b), Some(q)) if b > 0 && q > 0 && q & 65535 == 0 => {
                let denom = u128::from(b) * u128::from(FRAME);
                // Prefer an integer divider so every inter-sample interval is identical.
                for speed in std::iter::once(SYS_HZ).chain(r["pll_clock_hz"].as_u64()) {
                    let numerator = u128::from(speed) * u128::from(q >> 16);
                    if numerator.is_multiple_of(denom) && (1..=65536).contains(&(numerator / denom))
                    {
                        sys = speed;
                        break;
                    }
                }
                let n = u128::from(sys) * u128::from(q >> 16) * 256;
                let latency_ps_num = u128::from(q >> 16) * 1_000_000_000_000;
                if clock["tolerance_ps"]
                    .as_u64()
                    .is_some_and(|t| u128::from(t) * denom < latency_ps_num)
                {
                    reason = Some(
                        "One SM clock from sample to pad publication exceeds the specified timing tolerance",
                    );
                }
                if n % denom != 0
                    || !(256..=65536 * 256).contains(&(n / denom))
                    || (n / denom > 65535 * 256 + 255 && n / denom != 65536 * 256)
                {
                    reason = Some(
                        "Required sample clock is not exactly representable by this divider at the proposed clk_sys",
                    );
                }
                if n % (denom * 256) != 0 {
                    missing.push(
                        "Fractional divider jitter requires a timing tolerance contract".into(),
                    );
                }
                Some(
                    json!({"clkdiv_256_numerator":n.to_string(),"denominator":denom.to_string(),
                    "integer_clkdiv":n.is_multiple_of(256*denom).then(|| (n/(256*denom)).to_string()),
                    "sample_to_publication_latency_ps":{"numerator":latency_ps_num.to_string(),"denominator":denom.to_string()}}),
                )
            }
            (None, None) => Some(
                json!({"example_clkdiv":24,"sample_rate_hz":SYS_HZ/(24*FRAME),"origin":"proposed nominal design point; original clock unspecified"}),
            ),
            _ => {
                missing.push("Partial or fractional BIO Quantum clock contract".into());
                None
            }
        }
    } else {
        None
    };
    let status = if reason.is_some() {
        "NO MATCH"
    } else if sm.is_empty() {
        "UNSUPPORTED"
    } else if !missing.is_empty() {
        "PARTIAL MATCH"
    } else {
        "CONDITIONAL MATCH"
    };
    json!({"devices":{d["part"].as_str().unwrap():1},"status":status,"assignments":sm,"unassigned":missing,"mismatch":reason,
        "price":null,"remaining_gpio":pads-pad,"remaining_sm_in_block":sms-sm.len(),
        "block_words_used":words,"block_words_available":capacity,"unused_blocks":r["blocks"].as_u64().unwrap_or(1)-1,
        "clk_sys_hz_proposed":sys,"sys_clock_setup":if sys==SYS_HZ {"Select 12 MHz crystal clock"} else {r["pll_setup"].as_str().unwrap_or("")},"sample_frame_cycles":if sampled {Some(FRAME)}else{None},"required_clkdiv":divider,
        "uniform_sample_rate_hz":sampled.then(|| json!({"numerator":sys,"denominator_per_clkdiv":FRAME,"integer_clkdiv_min":1,"integer_clkdiv_max":65536,
            "min":{"numerator":sys,"denominator":FRAME*65536},"max":{"numerator":sys,"denominator":FRAME},
            "publication_delay_sample_periods":{"numerator":1,"denominator":FRAME},
            "scope":"Discrete clock settings of the proposed PIO schedule. External pin timing and BIO loop retirement are separate obligations."})),
        "conditions":if sampled {"Sample rate = proposed clk_sys / (5 * CLKDIV) Hz; CLKDIV in [1, 65536] on the hardware 16.8 grid. Integer CLKDIV gives uniform intervals. Align all SMs with pio_enable_sm_mask_in_sync after initialization. Inputs must agree at synchronized sample instants. Cycle 1 publishes the preceding sample. Verify pad setup/hold, synchronized input phase and BIO retirement before the next tick."}
            else {"CLKDIV=1 at 12 MHz; hold each synchronized level for at least 3 SM clocks (250 ns); reset at input Low. WAIT reads synchronized GPIO; exclude transitions in the synchronizer aperture. Check the independent BIO polling envelope."},
        "qualification":"NOT_TESTED"})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (FunctionGraph, Value) {
        let d = crate::disassembly::parse(include_str!("../../tests/spec/parallel.dis")).unwrap();
        let g = crate::word_updates::gpio::functions::inspect_or_words(
            &d,
            true,
            super::super::recognition::sampled,
            |reason, _, _| panic!("{reason}"),
        )
        .unwrap();
        let (db, _) = crate::deploy::selection::catalog(None).unwrap();
        (
            g,
            db.as_array()
                .unwrap()
                .iter()
                .find(|d| d["resource"]["model"] == "pio")
                .unwrap()
                .clone(),
        )
    }
    #[test]
    fn refuses_exhausted_instruction_words_sms_or_unroutable_pins() {
        let (g, d) = fixture();
        for (object, key, limit) in [
            ("resource", "words_per_block", 14),
            ("resource", "sm_per_block", 2),
            ("", "max_gpio", 10),
        ] {
            let mut bad = d.clone();
            if object.is_empty() {
                bad[key] = json!(limit)
            } else {
                bad[object][key] = json!(limit)
            }
            let r = assign(&g, &Value::Null, &bad);
            assert_eq!(r["status"], "PARTIAL MATCH");
            assert!(!r["unassigned"].as_array().unwrap().is_empty());
        }
    }
    #[test]
    fn exact_sample_rate_boundary_and_incomplete_graph() {
        let (mut g, d) = fixture();
        for (hz, status) in [(4_800_000, "CONDITIONAL MATCH"), (4_800_001, "NO MATCH")] {
            let r = assign(
                &g,
                &json!({"bio_clock_hz":hz,"quantum_divider_raw":131072}),
                &d,
            );
            assert_eq!(r["status"], status);
        }
        let contract = json!({"bio_clock_hz":1000000,"quantum_divider_raw":16777216});
        let rp = assign(&g, &contract, &d);
        assert_eq!(rp["clk_sys_hz_proposed"], 120000000);
        assert_eq!(rp["required_clkdiv"]["integer_clkdiv"], "6144");
        let mut exact = contract;
        exact["tolerance_ps"] = json!(0);
        assert_eq!(assign(&g, &exact, &d)["status"], "NO MATCH");
        g.residual.push("unassigned enable".into());
        assert_eq!(assign(&g, &Value::Null, &d)["status"], "PARTIAL MATCH");
    }
}
