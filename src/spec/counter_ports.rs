//! Bind a proved sampled word and its entire output bus to counter controls.
//! Physical clocks replace sampled edges only under the stated input contract.
mod requests;
mod terminal;
use super::discrete_capture::{lanes, pins};
use super::discrete_capture::{place, settled};
use super::*;
use crate::word_updates::gpio::{
    cuts::Circuits,
    functions::{Sample, binary, bits},
};

fn interface(
    s: &mut Sample,
    word: usize,
    width: usize,
    bidirectional: bool,
    edges: &[recognition::Trigger<'_>],
) -> Option<Value> {
    let q = s.current[word];

    if width == 0
        || width > 32
        || s.initial[word] != 0
        || s.initial_data & s.initial_oe != 0
        || q[..width].iter().any(|&v| v < 2)
    {
        return None;
    }
    // Project only raw, positive state variables. Prove the zero high bits
    // are closed on the original D word before using the cofactor on pads.
    let mut upper = BTreeSet::new();
    for &bit in &q[width..] {
        if bit != 0 {
            let (var, 0, 1) = s.bdd.decision(bit)? else {
                return None;
            };
            upper.insert(var);
        }
    }
    let restricted = |bdd: &mut crate::structural_sv::bdd::Bdd, roots| {
        if upper.is_empty() {
            roots
        } else {
            bdd.restrict_word(roots, &|v| upper.contains(&v).then_some(false))
        }
    };
    let d = restricted(&mut s.bdd, s.next[word]);
    if d[width..].iter().any(|&b| b != 0) {
        return None;
    }
    let data = restricted(&mut s.bdd, s.data);
    let oe = restricted(&mut s.bdd, s.oe);
    let mut pads = vec![None; width];
    for pin in 0..32 {
        let enabled = (s.initial_oe >> pin & 1) as usize;
        if oe[pin] != enabled {
            return None;
        }
        if enabled == 1 {
            let bit = d[..width].iter().position(|&v| v > 1 && v == data[pin])?;
            if pads[bit].replace(pin).is_some() {
                return None;
            }
        }
    }
    let outputs = pads.into_iter().collect::<Option<Vec<_>>>()?;
    // Bit zero toggles in both directions; direction first appears in carry/borrow.
    let controls: BTreeSet<_> = d[..width]
        .iter()
        .flat_map(|&b| capture::input_support(s, b))
        .collect();
    if !(2..=3).contains(&controls.len()) {
        return None;
    }
    let inc = binary(&mut s.bdd, "add", q, bits(1), u32::MAX).ok()?;
    let dec = binary(&mut s.bdd, "sub", q, bits(1), u32::MAX).ok()?;
    for &(event, pin, edge) in edges {
        let Some((clock, history)) = pin else {
            continue;
        };
        if edge != "rising" || !controls.contains(&clock) {
            continue;
        }
        for &control in controls.iter().filter(|&&p| p != clock) {
            let clear = controls
                .iter()
                .find(|&&p| p != clock && p != control)
                .copied();
            let run = clear.map_or(1, |p| s.bdd.not(s.input[p as usize]));
            let select = s.input[control as usize];
            let tick = if bidirectional {
                event
            } else {
                s.bdd.and(event, select)
            };
            if (0..width).all(|bit| {
                let v = if bidirectional {
                    s.bdd.mux(select, dec[bit], inc[bit])
                } else {
                    inc[bit]
                };
                let next = s.bdd.mux(tick, v, q[bit]);
                s.bdd.and(run, next) == d[bit]
            }) {
                return Some(
                    json!({"state_word":word,"clock_gpio":clock,"previous_clock_level":history,"edge":"rising",
                    "mode":if bidirectional{"direction"}else{"enable"},"control_gpio":control,"clear_high_gpio":clear,
                    "output_gpios_lsb_first":outputs,"proof":"All initialized OE bits, all driven data bits, complete modulo D word and sampled clock history compared by ROBDD."}),
                );
            }
        }
    }
    requests::identify(s, word, &d[..width], bidirectional, &controls, &outputs)
}

pub(super) fn annotate(s: &mut Sample, c: &mut Circuits, edges: &[recognition::Trigger<'_>]) {
    for g in &mut c.groups {
        let kind = g["kind"].as_str();
        if !matches!(kind, Some("up_down_counter" | "guarded_counter")) {
            continue;
        }
        if let (Some(r), Some(w)) = (
            g["parameters"]["state_word"].as_u64(),
            g["width_bits"].as_u64(),
        ) && let Some(i) = interface(
            s,
            r as usize,
            w as usize,
            kind == Some("up_down_counter"),
            edges,
        )
        .or_else(|| {
            terminal::identify(s, r as usize, &g["parameters"]["initialized_state_ceiling"])
        }) {
            g["parameters"]["external_ports"] = i;
        }
    }
}

fn bind(i: &Value, parts: &[Value], clock: &Value) -> Option<Value> {
    if i["mode"] == "sampled_terminal" {
        return terminal::bind(i, parts, clock);
    }
    if i["mode"] == "sampled_requests" {
        return requests::bind(i, parts, clock);
    }
    let model = |m: &str| {
        parts
            .iter()
            .find(|p| allocation::supply(p) && p["resource"]["model"] == m)
    };
    let up_down = i["mode"] == "direction";
    let counter = if up_down {
        model("dual_clock_up_down_counter")?
    } else {
        parts.iter().find(|p| {
            allocation::supply(p)
                && p["resource"]["model"] == "binary_counter"
                && p["resource"]["reset"] == "asynchronous active low"
                && p["resource"]["edge"] == "rising"
                && p["resource"]["pins"]["RCO"].is_number()
        })?
    };
    let gpio = |v: &Value| v.as_u64().map(|p| format!("GPIO{p}"));
    let outputs = i["output_gpios_lsb_first"]
        .as_array()?
        .iter()
        .map(gpio)
        .collect::<Option<Vec<_>>>()?;
    let width = counter["resource"]["width"].as_u64()? as usize;
    if width == 0 {
        return None;
    }
    let stages = outputs.len().div_ceil(width);
    let clk = gpio(&i["clock_gpio"])?;
    let control = gpio(&i["control_gpio"])?;
    let clear = gpio(&i["clear_high_gpio"]);
    let invert = !up_down && clear.is_some();
    if stages + usize::from(up_down) + usize::from(invert)
        > allocation::MAX_DISCRETE_PACKAGES as usize
    {
        return None;
    }
    let mut design = allocation::Design::default();
    let mut up = "count_up".to_string();
    let mut down = "count_down".to_string();
    let mut ent = "3V3".to_string();
    if up_down {
        let mux = model("common_select_mux")?;
        let mut p = pins(
            mux,
            &[
                ("select", &control),
                ("enable_n", "GND"),
                ("VCC", "3V3"),
                ("GND", "GND"),
            ],
        )?;
        lanes(mux, &mut p, "A", &[clk.clone(), "3V3".into()], "GND")?;
        lanes(mux, &mut p, "B", &["3V3".into(), clk.clone()], "GND")?;
        lanes(mux, &mut p, "Y", &[up.clone(), down.clone()], "NC")?;
        place(
            &mut design,
            mux,
            "steer clock; inactive count input high",
            p,
        );
    }
    if let Some(ref net) = clear
        && invert
    {
        let inv = model("inverter")?;
        let p = pins(
            inv,
            &[("A", net), ("Y", "clear_n"), ("VCC", "3V3"), ("GND", "GND")],
        )?;
        place(&mut design, inv, "clear polarity", p);
    }
    for (k, group) in outputs.chunks(width).enumerate() {
        let next = |role: &str| {
            if k + 1 == stages {
                "NC".into()
            } else {
                format!("{role}{k}")
            }
        };
        let (co, bo, rco) = (next("carry"), next("borrow"), next("terminal"));
        let mut roles = vec![("VCC", "3V3"), ("GND", "GND"), ("LOAD_n", "3V3")];
        if up_down {
            roles.extend([
                ("UP", up.as_str()),
                ("DOWN", &down),
                ("CLR", clear.as_deref().unwrap_or("INIT_CLEAR")),
                ("CO_n", &co),
                ("BO_n", &bo),
            ]);
        } else {
            roles.extend([
                ("CLK", clk.as_str()),
                ("ENP", &control),
                ("ENT", &ent),
                ("RCO", &rco),
                ("CLR_n", if invert { "clear_n" } else { "INIT_CLEAR_n" }),
            ]);
        }
        let mut wire = pins(counter, &roles)?;
        lanes(counter, &mut wire, "D", &[], "GND")?;
        lanes(counter, &mut wire, "Q", group, "NC")?;
        place(&mut design, counter, "count and publish settled Q", wire);
        (up, down, ent) = (co, bo, rco);
    }
    let conditions = vec![
        "Initialize the count to zero before observation. An INIT_CLEAR pin, when present, belongs to startup only. Start with the clock at the initialized BIO history level; meet reset recovery.",
        if up_down {
            "Change direction only while the external clock is held high, with margins before and after the low/count pulse. Keep the other HC193 clock high at each rising edge; allow the full carry/borrow cascade to settle."
        } else {
            "Keep count enable stable across the active clock edge; allow RCO to settle before the next edge. Assert clear across a full BIO sample."
        },
        "Each high and low spans a BIO sample. Hold controls through sampling; compare after snapped publication and IC settling, before the next event. Physical delay, pulse widths, setup, hold and board loads at 3.3 V remain unqualified.",
    ];
    let mut result = settled(
        design,
        clock,
        "Cascaded counter with decoded external control",
        "Entire initialized output bus and OE under separated, settled events",
        json!(conditions),
    );
    result["counter_ports"] = i.clone();
    Some(result)
}
pub(super) fn configurations(graph: &FunctionGraph, parts: &[Value], clock: &Value) -> Vec<Value> {
    graph
        .circuits
        .iter()
        .flat_map(|c| &c.groups)
        .filter_map(|g| bind(&g["parameters"]["external_ports"], parts, clock))
        .collect()
}

/// A register without master clear requires a real startup transfer of zero.
pub(super) fn capture_register(g: &FunctionGraph, parts: &[Value], clock: &Value) -> Option<Value> {
    let (hid, h) = g
        .features
        .iter()
        .find(|(_, f)| f.kind == Kind::DataHold && f.evidence["complete_pads"] == true)?;
    let source = h.evidence["count_source"].as_str()?;
    let c = g.features.get(source)?;
    if h.evidence["during_count_reset"] == "clear"
        || h.width != c.width
        || c.kind != Kind::Counter
        || !g
            .connections
            .iter()
            .any(|e| e["from"] == source && e["width"] == h.width && e["to"] == *hid)
    {
        return None;
    }
    let d = parts.iter().find(|p| {
        let r = &p["resource"];
        allocation::supply(p)
            && r["model"] == "counter_with_capture"
            && r["width"].as_u64().is_some_and(|w| w >= h.width as u64)
            && r["count_edge"] == c.edge
            && r["capture_edge"] == h.edge
            && r["storage_clear"] == false
            && r["counter_clear"] == "asynchronous active low"
    })?;
    let positive = c.evidence["clear_active_high"].as_bool()?;
    let clr = format!("GPIO{}", c.evidence["clear_gpio"].as_u64()?);
    let mut design = allocation::Design::default();
    if positive {
        let inv = parts
            .iter()
            .find(|p| allocation::supply(p) && p["resource"]["model"] == "inverter")?;
        place(
            &mut design,
            inv,
            "counter clear polarity",
            pins(
                inv,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("A", &clr),
                    ("Y", "clear_n"),
                ],
            )?,
        );
    }
    let mut wire = pins(
        d,
        &[
            ("VCC", "3V3"),
            ("GND", "GND"),
            ("OE_n", "GND"),
            ("CCKEN_n", "GND"),
            ("RCO_n", "NC"),
            ("CCLR_n", if positive { "clear_n" } else { &clr }),
            ("CCLK", &format!("GPIO{}", c.input?)),
            ("RCLK", &format!("GPIO{}", h.input?)),
        ],
    )?;
    let mut outputs = vec![String::new(); h.width];
    for (&pin, &bit) in &h.outputs {
        outputs[bit] = format!("GPIO{pin}");
    }
    lanes(d, &mut wire, "Q", &outputs, "NC")?;
    place(
        &mut design,
        d,
        "counter and independently clocked output register",
        wire,
    );
    let mut result = settled(
        design,
        clock,
        "Counter with separate storage clock",
        "Initialized counter, independent captured bus and constant pad enables",
        json!([
            "Before observation assert counter clear and clock zero into the storage register. Return both clocks to their initialized levels before releasing clear.",
            "Separate count, capture and clear changes. Hold capture inactive during subsequent clear. Observe after BIO sampling, snapped publication and IC settling. Qualify pulse width, setup, hold, recovery and load at 3.3 V."
        ]),
    );
    result["counter_state_word"] = c.evidence["word"].clone();
    result["capture_state_word"] = h.evidence["word"].clone();
    result["startup_clock_levels"] = json!([[c.input, c.history], [h.input, h.history]]);
    Some(result)
}
