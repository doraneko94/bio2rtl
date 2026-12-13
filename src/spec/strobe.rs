//! One PWM pad distributes an observable sample edge to every assigned PIO
//! block. All workers run at clk_sys, independent of the sample frequency.
use super::*;

struct Worker<'a> {
    ids: Vec<&'a str>,
    input: Option<u8>,
    outputs: &'a BTreeMap<u8, usize>,
    code: String,
    preload: u64,
    x_from_preload: bool,
    entry: &'static str,
}
fn full_bus(f: &Feature) -> bool {
    (1..=32).contains(&f.width)
        && f.outputs.len() == f.width
        && f.outputs.values().copied().collect::<BTreeSet<_>>() == (0..f.width).collect()
}
fn zero(f: &Feature) -> bool {
    !f.initial.is_empty() && f.initial.bytes().all(|b| b == b'0')
}
const WAIT: &str = "wait 0 gpio 0\nwait 1 gpio 0";
#[derive(Clone, Copy, PartialEq)]
enum EdgeMode {
    Counter,
    Window,
    Terminal,
}

fn edge_program(edge: &str, kind: EdgeMode) -> String {
    // JMP X-- decrements even at zero. Its destination is the following
    // instruction, so underflow and an ordinary increment share a path.
    let mode = match kind {
        EdgeMode::Window => "window",
        EdgeMode::Counter => "counter",
        EdgeMode::Terminal => "terminal",
    };
    let window = kind == EdgeMode::Window;
    let mut code = format!(".program strobed_{mode}_{edge}\n.wrap_target\n");
    for (label, old) in [("low", false), ("high", true)] {
        code.push_str(&format!("{label}:\n{WAIT}\njmp pin {label}_one\n"));
        for (target, level) in [("low", false), ("high", true)] {
            if level {
                code.push_str(&format!("{label}_one:\n"));
            }
            if kind == EdgeMode::Terminal {
                code.push_str("mov pins, isr\nmov isr, null\n");
                if old != level && ((edge == "rising") == level) {
                    code.push_str(&format!("jmp x-- {target}\nmov x, y\nmov isr, ~null\n"));
                }
                code.push_str(&format!("jmp {target}\n"));
                continue;
            }
            code.push_str(if window {
                "mov pins, isr\n"
            } else {
                "mov pins, ~x\n"
            });
            if old != level && ((edge == "rising") == level) {
                code.push_str(&format!("jmp x-- {label}_inc\n{label}_inc:\n"));
            }
            if window {
                code.push_str(&format!("jmp y-- {target}\njmp capture_{target}\n"));
            } else {
                code.push_str(&format!("jmp {target}\n"));
            }
        }
    }
    if window {
        for target in ["low", "high"] {
            code.push_str(&format!(
                "capture_{target}:\nmov isr, ~x\nmov x, ~null\nmov y, osr\njmp {target}\n"
            ));
        }
    }
    code.push_str(".wrap\n");
    code
}
fn workers(g: &FunctionGraph) -> (Vec<Worker<'_>>, Vec<String>) {
    let mut out = Vec::new();
    let mut missing = g.residual.clone();
    let mut used = BTreeSet::new();
    let links: Vec<_> = g
        .connections
        .iter()
        .filter_map(|e| {
            let a = e["from"].as_str()?;
            let b = e["to"].as_str()?;
            (g.features.contains_key(a) && g.features.contains_key(b)).then_some((
                a,
                b,
                e["role"].as_str()?,
            ))
        })
        .collect();
    for (counter, latch, _) in links
        .iter()
        .copied()
        .filter(|e| e.2 == "capture sum before clear")
    {
        let Some((timer, _, _)) = links
            .iter()
            .copied()
            .find(|e| e.1 == counter && e.2 == "clear on capture")
        else {
            continue;
        };
        let ids = [timer, counter, latch];
        let (c, l, t) = (&g.features[counter], &g.features[latch], &g.features[timer]);
        if !links.contains(&(timer, latch, "capture_enable"))
            || links
                .iter()
                .filter(|e| ids.contains(&e.0) || ids.contains(&e.1))
                .count()
                != 3
            || ids.iter().any(|id| used.contains(id))
            || c.kind != Kind::Counter
            || l.kind != Kind::DataHold
            || t.kind != Kind::Timer
            || ![c, l, t].into_iter().all(zero)
            || c.width != l.width
            || !full_bus(l)
            || !t.outputs.is_empty()
            || !c.outputs.is_empty()
            || c.input.is_none()
            || c.history != Some(0)
            || !matches!(c.edge.as_str(), "rising" | "falling")
        {
            continue;
        }
        let Some(period) = t.evidence["period_ticks"]
            .as_u64()
            .filter(|n| (1..=1u64 << 32).contains(n))
        else {
            continue;
        };
        out.push(Worker {
            ids: ids.to_vec(),
            input: c.input,
            outputs: &l.outputs,
            code: edge_program(&c.edge, EdgeMode::Window),
            preload: period - 1,
            x_from_preload: false,
            entry: "low",
        });
        used.extend(ids);
    }
    for (id, f) in &g.features {
        if used.contains(&id.as_str()) {
            continue;
        }
        let (code, entry) = if links.iter().any(|e| e.0 == id || e.1 == id) {
            (None, "")
        } else if f.kind == Kind::Counter
            && full_bus(f)
            && zero(f)
            && f.input.is_some()
            && matches!(f.history, Some(0 | 1))
            && matches!(f.edge.as_str(), "falling" | "rising")
        {
            (
                Some(edge_program(&f.edge, EdgeMode::Counter)),
                if f.history == Some(1) { "high" } else { "low" },
            )
        } else if f.kind == Kind::CountTriggeredPulse
            && f.outputs.len() == 1
            && f.outputs.values().next() == Some(&0)
            && zero(f)
            && f.evidence["threshold"]
                .as_u64()
                .is_some_and(|n| (2..=u32::MAX as u64).contains(&n))
        {
            (
                Some(edge_program(&f.edge, EdgeMode::Terminal)),
                if f.history == Some(1) { "high" } else { "low" },
            )
        } else if f.kind == Kind::Periodic
            && f.width == 1
            && zero(f)
            && f.outputs.len() == 1
            && f.outputs.values().next() == Some(&0)
        {
            (
                Some(format!(
                    ".program strobed_toggle\n.wrap_target\nstart:\n{WAIT}\nnop\nmov pins, y\nmov y, ~y\n.wrap\n"
                )),
                "start",
            )
        } else {
            (None, "")
        };
        if let Some(code) = code {
            out.push(Worker {
                ids: vec![id],
                input: f.input,
                outputs: &f.outputs,
                code,
                preload: if f.kind == Kind::CountTriggeredPulse {
                    f.evidence["threshold"].as_u64().unwrap() - 1
                } else {
                    0
                },
                x_from_preload: f.kind == Kind::CountTriggeredPulse,
                entry,
            });
        } else {
            missing.push(format!("{id}: no connected strobed implementation"));
        }
    }
    (out, missing)
}

#[derive(Default, Clone)]
struct Block {
    programs: BTreeMap<String, usize>,
    words: usize,
    sms: usize,
}
#[derive(Clone)]
struct Layout {
    blocks: Vec<Block>,
    locations: Vec<(usize, usize, usize)>,
}
fn placements(w: &Worker<'_>, state: &Layout, capacity: usize, sms: usize) -> Vec<Layout> {
    let code = &w.code;
    let size = words(code);
    let mut order = (0..state.blocks.len()).collect::<Vec<_>>();
    order.sort_by_key(|&k| (!state.blocks[k].programs.contains_key(code), k));
    let mut symmetric = BTreeSet::new();
    let mut choices = Vec::new();
    for k in order {
        let b = &state.blocks[k];
        if !symmetric.insert((b.sms, b.programs.keys().collect::<Vec<_>>())) {
            continue;
        }
        let shared = b.programs.get(code).copied();
        if b.sms >= sms || (shared.is_none() && b.words + size > capacity) {
            continue;
        }
        let mut next = state.clone();
        let block = &mut next.blocks[k];
        let offset = shared.unwrap_or(block.words);
        next.locations.push((k, block.sms, offset));
        block.sms += 1;
        if shared.is_none() {
            block.programs.insert(code.clone(), offset);
            block.words += size;
        }
        choices.push(next);
    }
    choices
}
pub(super) fn words(code: &str) -> usize {
    code.lines()
        .filter(|s| !s.starts_with('.') && !s.ends_with(':') && !s.is_empty())
        .count()
}

pub(super) fn timing(sys: u64, pwm: &Value, clock: &Value) -> Value {
    // Reserve sixteen clk_sys ticks per half at DIV=1 for the slowest
    // worker to publish, capture, clear, and rearm both WAIT instructions.
    let min = 32u64;
    let max = pwm["period_counts_max"].as_u64().unwrap();
    let dmax = pwm["integer_div_max"].as_u64().unwrap();
    let (hz, q) = (
        clock["bio_clock_hz"].as_u64(),
        clock["quantum_divider_raw"].as_u64(),
    );
    let integer_quantum = q.filter(|raw| *raw >= 65536 && raw.is_multiple_of(65536));
    // For each DIV, the closest permissible integer period is a rounded quotient
    // clamped to the counter limits. Compare absolute period errors exactly.
    let nearest = hz
        .filter(|v| *v > 0)
        .zip(integer_quantum)
        .map(|(bio, raw)| {
            let target = u128::from(sys) * u128::from(raw >> 16);
            let (error, divider, counts) = (1..=dmax)
                .map(|divider| {
                    let scale = u128::from(bio) * u128::from(divider);
                    let counts = ((target + scale / 2) / scale)
                        .clamp(u128::from(min), u128::from(max))
                        as u64;
                    (
                        (scale * u128::from(counts)).abs_diff(target),
                        divider,
                        counts,
                    )
                })
                .min()
                .unwrap();
            (error, divider, counts, bio)
        });
    let settings = nearest.filter(|v| v.0 == 0).map(|(_, divider, counts, _)| {
        json!({
            "DIV":divider,"TOP":counts-1,"CC_A":counts/2,
            "CTR_before_enable":counts/2,"period_error_ps":0
        })
    });
    let closest = nearest.filter(|v| v.0 != 0).map(|(error,divider,counts,bio)| json!({
        "DIV":divider,"TOP":counts-1,"CC_A":counts/2,
        "sample_rate_hz":{"numerator":sys,"denominator":divider*counts},
        "absolute_period_error_seconds":{"numerator":error.to_string(),"denominator":(u128::from(sys)*u128::from(bio)).to_string()}
    }));
    let period_match = if q.is_some() && integer_quantum.is_none() {
        "UNMODELED_QUANTUM"
    } else if hz.is_none() || q.is_none() {
        "PARAMETRIC"
    } else if settings.is_some() {
        "EXACT"
    } else {
        "UNAVAILABLE"
    };
    json!({"clk_sys_hz":sys,"sm_clkdiv":1,"sample_rate_hz":"clk_sys / (DIV * (TOP + 1))","integer_div_range":[1,dmax],"period_counts_range":[min,max],
        "rate_min_hz":{"numerator":sys,"denominator":dmax*max},"rate_max_hz":{"numerator":sys,"denominator":min},"settings":settings,"nearest_inexact_setting":closest,"host_period_specified":hz.is_some()&&q.is_some(),
        "uniform_period_match":period_match,
        "clock_scope":"Discrete integer settings. For an integer Quantum period Q cycles, compatible BIO rates are Q times those sample rates. Absolute input phase requires alignment.",
        "max_same_polarity_input_hz":"sample_rate_hz / 2","phase_independent_minimum_high_and_low":"strictly longer than one sample period plus input aperture and uncertainty",
        "strobe_recognition_to_input_test_sys_ticks":1,"strobe_recognition_to_publication_sys_ticks":2,"logical_sample_to_publication_ps":{"numerator":1000000000000u64,"denominator":sys},
        "output_skew_instruction_cycles":0,"output_skew_scope":"Workers observing the same synchronized strobe cycle. Independent input synchronization and pad routing can introduce skew between blocks.","external_pad_delay_ps":null,"synchronizer":"PWM pad and event pad pass through PIO input synchronizers. The WAIT observation is not the external strobe edge.",
        "input_detection_plus_update":"The edge test reads the synchronized pin. Counting takes one further decrement after the publish instruction on a qualifying edge. Other sample intervals wait at WAIT GPIO.",
        "input_test_to_count_update_sys_ticks":2,"input_test_to_next_input_test":"DIV * (TOP + 1) system ticks",
        "digital_publication_delta_from_simultaneous_BIO_sample_ps":{"numerator":1000000000000u64,"denominator":sys},
        "specified_tolerance_ps":clock["tolerance_ps"],"physical_time_equivalence":"NOT_TESTED"})
}

pub(super) fn assign(g: &FunctionGraph, clock: &Value, d: &Value) -> Option<Value> {
    subset(g, clock, d, &BTreeSet::new())
}
/// Replace an independent modulo-two output with a second PWM slice. Both
/// counters use the same synchronous enable and integer divider. The pad edge
/// precedes the corresponding sample edge by precisely one PWM counter tick.
pub(super) fn pwm_output(g: &FunctionGraph, clock: &Value, device: &Value) -> Vec<Value> {
    let mut options = Vec::new();
    for (id, f) in &g.features {
        if f.kind != Kind::Periodic
            || !zero(f)
            || f.width != 1
            || !full_bus(f)
            || g.connections.iter().any(|e| {
                (e["from"] == *id && g.features.contains_key(e["to"].as_str().unwrap_or("")))
                    || (e["to"] == *id && g.features.contains_key(e["from"].as_str().unwrap_or("")))
            })
        {
            continue;
        }
        let Some(mut c) = subset(g, clock, device, &BTreeSet::from([id.clone()])) else {
            continue;
        };
        if !c["unassigned"].as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let total = device["max_gpio"].as_u64().unwrap();
        let used = total - c["remaining_gpio"].as_u64().unwrap();
        // GP0..22 are header GPIOs on both Pico boards. Use channel A of a
        // free slice; every other assigned signal uses PIO or SIO on its pad.
        let Some(pin) = (used..total.min(23)).find(|p| p % 2 == 0 && (p / 2) % 8 != 0) else {
            continue;
        };
        let resource = &device["resource"];
        let mut pwm = resource["sample_pwm"].clone();
        pwm["period_counts_max"] = json!(pwm["period_counts_max"].as_u64().unwrap() / 2);
        let mut t = timing(resource["pll_clock_hz"].as_u64().unwrap(), &pwm, clock);
        if let Some(settings) = t["settings"].as_object_mut() {
            settings.insert("CTR_before_enable".into(), settings["TOP"].clone());
        }
        c["timebase"] = pwm;
        c["timing"] = t;
        if c["timing"]["uniform_period_match"] == "UNAVAILABLE" {
            c["status"] = json!("NO MATCH");
        }
        c["implementation"] = json!("Synchronous PWM output and PWM-strobed PIO");
        c["remaining_gpio"] = json!(total - used - 1);
        c["periodic_output"] = json!({"function":id,"bio_gpio":f.outputs.keys().next(),"gpio":pin,
            "slice":(pin/2)%8,"channel":"A","TOP":"2*N-1","CC_A":"N","initial_CTR":"N",
            "strobe_initial_CTR":"N-1","N":"sample PWM TOP+1","initial_output":0,
            "sampled_sequence":"0,1,0,1,...","edge_delta_sys_ticks":"-DIV from the strobe edge, starting at the second strobe",
            "duty_ratio":[1,2],"start":"atomic PWM_EN SET write; ownership of the assigned slices and pins",
            "rate":"clk_sys/(2*DIV*N)","scope":"Settled sample values. PWM and PIO pad edges are skewed; physical timing and external tolerance unverified."});
        c["timing"]["output_skew_instruction_cycles"] = Value::Null;
        c["timing"]["output_skew_scope"] = json!(
            "PWM public edge precedes the strobe by DIV clk_sys ticks. PIO outputs follow the synchronized strobe."
        );
        options.push(c);
    }
    options
}
pub(super) fn subset(
    g: &FunctionGraph,
    clock: &Value,
    d: &Value,
    external: &BTreeSet<String>,
) -> Option<Value> {
    if g.model != "Quantum sample transfer" {
        return None;
    }
    let (mut workers, mut missing) = workers(g);
    workers.retain(|w| !w.ids.iter().all(|id| external.contains(*id)));
    if workers.is_empty() {
        return None;
    }
    let r = &d["resource"];
    let pwm = &r["sample_pwm"];
    // WAIT GPIO uses the absolute GPIO number encoded in the program.
    if pwm["gpio"] != 0 {
        return None;
    }
    // Fill a block with repeated programs first, to avoid copying their
    // instructions to a second bank when an unrelated worker fits elsewhere.
    let mut uses = BTreeMap::new();
    for w in &workers {
        *uses.entry(w.code.clone()).or_insert(0usize) += 1;
    }
    workers.sort_by_cached_key(|w| std::cmp::Reverse((uses[&w.code], words(&w.code))));
    let initial = Layout {
        blocks: vec![Block::default(); r["blocks"].as_u64()? as usize],
        locations: vec![],
    };
    let capacity = r["words_per_block"].as_u64()? as usize;
    let sms = r["sm_per_block"].as_u64()? as usize;
    let mut search = super::search::Search::new(4096);
    let mut selected = None;
    search.visit(
        &workers,
        initial.clone(),
        &|work, state| placements(work, state, capacity, sms),
        &mut |layout| {
            selected = Some(layout);
            true
        },
    );
    let feasible = selected.is_some();
    let Layout { blocks, locations } = selected.unwrap_or(initial);
    let mut next = 1usize;
    let mut input_map = BTreeMap::new();
    let mut rows = Vec::new();
    if feasible {
        for (w, (block, sm, offset)) in workers.iter().zip(locations) {
            let input = w.input.map(|p| {
                *input_map.entry(p).or_insert_with(|| {
                    let v = next;
                    next += 1;
                    v
                })
            });
            let base = next;
            next += w.outputs.len();
            let outputs = w
                .outputs
                .iter()
                .map(|(p, b)| (p, base + b))
                .collect::<BTreeMap<_, _>>();
            rows.push(json!({"functions":w.ids,"block":block,"sm":sm,"program_offset":offset,"words":words(&w.code),"program":w.code,"entry_label":w.entry,
                "input_gpio":input,"outputs_bio_to_gpio":outputs,"out_base":base,"out_count":w.outputs.len(),"initialize":{"pins":0,"X":if w.x_from_preload { w.preload } else { u64::from(u32::MAX) },"OSR":w.preload,"Y":w.preload,"ISR":0},
                "setup":"Before enabling PWM, initialize via SM EXEC (pull preload; MOV Y, OSR), set PC, pin direction and JMP_PIN; enable all workers and let WAIT observe the low strobe."}));
        }
    } else {
        missing.push(
            if search.truncated {
                "Placement node budget exhausted"
            } else {
                "PIO instruction memory or state machine capacity exhausted"
            }
            .into(),
        );
    }
    let pads = d["max_gpio"].as_u64()? as usize;
    if next > pads {
        missing.push(format!("{next} pins required; package has {pads}"));
    }
    let mut t = timing(r["pll_clock_hz"].as_u64()?, pwm, clock);
    if workers.iter().any(|worker| worker.x_from_preload) {
        // A terminal worker publishes, clears ISR, decrements X and on
        // terminal count reloads X from Y and sets the next pulse in ISR.
        t["input_test_to_count_update_sys_ticks"] = Value::Null;
        t["terminal_worker_ticks_from_input_test"] = json!({"publish_previous":1,"clear_pulse":2,"count_on_edge":3,"reload_on_terminal":4,"stage_pulse_on_terminal":5});
        t["input_detection_plus_update"] = json!(
            "See the worker instruction paths. Terminal workers publish the staged pulse at the next strobe."
        );
    }
    let status = if rows.is_empty() || next > pads || !missing.is_empty() {
        "PARTIAL MATCH"
    } else if t["uniform_period_match"] == "UNMODELED_QUANTUM" {
        "UNSUPPORTED"
    } else if t["uniform_period_match"] == "UNAVAILABLE" {
        "NO MATCH"
    } else if clock["tolerance_ps"].as_u64().is_some_and(|limit| {
        u128::from(limit) * u128::from(r["pll_clock_hz"].as_u64().unwrap()) < 1_000_000_000_000
    }) {
        "PARTIAL MATCH"
    } else {
        "CONDITIONAL MATCH"
    };
    Some(
        json!({"implementation":"PWM sample strobe and full-speed PIO","status":status,"devices":{d["part"].as_str()?:1},"assignments":rows,"unassigned":missing,
        "blocks":blocks.iter().map(|b|json!({"words":b.words,"sms":b.sms})).collect::<Vec<_>>(),"placement_nodes":search.visited,"placement_truncated":search.truncated,
        "remaining_gpio":pads.saturating_sub(next),"timebase":pwm,"timing":t,"sys_clock_setup":r["pll_setup"],"cpu_interventions_after_start":0,"qualification":"NOT_TESTED",
        "conditions":"Drive PWM slice 0 channel A on GP0, input receiver enabled. Keep output Low until workers are waiting. Compare initialized sampled inputs, align observation instants and leave setup/hold margin. Publication has one instruction of latency from logical sample. No pin-to-pin delay or product tolerance is assumed."}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> Value {
        let (db, _) = crate::deploy::selection::catalog(None).unwrap();
        db.as_array()
            .unwrap()
            .iter()
            .find(|d| d["part"] == "RP2040")
            .unwrap()
            .clone()
    }
    #[test]
    fn integer_timebase_checks_both_endpoints_and_nonrepresentable_periods() {
        let d = profile();
        let r = &d["resource"];
        let sys = r["pll_clock_hz"].as_u64().unwrap();
        for (cycles, result) in [
            (31, "UNAVAILABLE"),
            (32, "EXACT"),
            (65535, "EXACT"),
            (65537, "UNAVAILABLE"),
        ] {
            let t = timing(
                sys,
                &r["sample_pwm"],
                &json!({"bio_clock_hz":sys,"quantum_divider_raw":cycles*65536u64}),
            );
            assert_eq!(t["uniform_period_match"], result);
        }
        let t = timing(
            sys,
            &r["sample_pwm"],
            &json!({"bio_clock_hz":1000000,"quantum_divider_raw":16777216}),
        );
        assert_eq!(t["settings"]["DIV"], 1);
        assert_eq!(t["settings"]["TOP"], 30719);
        assert_eq!(t["settings"]["CC_A"], 15360);
        let partial = timing(sys, &r["sample_pwm"], &json!({"bio_clock_hz":1000000}));
        assert_eq!(partial["uniform_period_match"], "PARAMETRIC");
        let fractional = timing(
            sys,
            &r["sample_pwm"],
            &json!({"bio_clock_hz":1000000,"quantum_divider_raw":98304}),
        );
        assert_eq!(fractional["uniform_period_match"], "UNMODELED_QUANTUM");
        let fast = timing(
            sys,
            &r["sample_pwm"],
            &json!({"bio_clock_hz":sys,"quantum_divider_raw":31 * 65536}),
        );
        assert_eq!(fast["nearest_inexact_setting"]["TOP"], 31);
        assert_eq!(
            fast["nearest_inexact_setting"]["absolute_period_error_seconds"]["numerator"],
            sys.to_string()
        );
        let slow = timing(
            sys,
            &r["sample_pwm"],
            &json!({"bio_clock_hz":sys/65536,"quantum_divider_raw":65536}),
        );
        assert_eq!(slow["uniform_period_match"], "UNAVAILABLE");
        let t = timing(sys, &r["sample_pwm"], &Value::Null);
        assert!(t["settings"].is_null());
        assert_eq!(t["rate_min_hz"]["denominator"], 65536 * 255);
    }
    #[test]
    fn unreachable_strobe_and_insufficient_shared_memory_do_not_satisfy_graph() {
        let dis = crate::disassembly::parse(include_str!("../../tests/spec/parallel.dis")).unwrap();
        let g = crate::word_updates::gpio::functions::inspect_or_words(
            &dis,
            true,
            super::super::recognition::sampled,
            |reason, _, _| panic!("{reason}"),
        )
        .unwrap();
        let mut d = profile();
        d["resource"]["sample_pwm"]["gpio"] = json!(1);
        assert!(assign(&g, &Value::Null, &d).is_none());
        d["resource"]["sample_pwm"]["gpio"] = json!(0);
        d["resource"]["words_per_block"] = json!(14);
        let c = assign(&g, &Value::Null, &d).unwrap();
        assert_eq!(c["status"], "PARTIAL MATCH");
        assert!(!c["placement_truncated"].as_bool().unwrap());
        assert!(c["assignments"].as_array().unwrap().is_empty());
    }
}
