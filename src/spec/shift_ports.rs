//! Compare the entire projected serial word before assigning parallel load pins.
mod history;
mod storage;
use super::discrete_capture::{lanes, pins, place, settled};
use super::*;
use crate::word_updates::gpio::{cuts::Circuits, functions::Sample};

fn match_ports(s: &mut Sample, g: &Value, edges: &[recognition::Trigger<'_>]) -> Option<Value> {
    let p = &g["parameters"];
    let w = g["width_bits"].as_u64()? as usize;
    let r = p["state_word"].as_u64()? as usize;
    if !(2..=32).contains(&w)
        || s.initial[r] != 0
        || s.initial_oe.count_ones() != 1
        || s.initial_data & s.initial_oe != 0
    {
        return None;
    }
    let output = s.initial_oe.trailing_zeros() as usize;
    if s.data[output] != s.next[r][w - 1] || (0..32).any(|n| s.oe[n] != usize::from(n == output)) {
        return None;
    }
    let sources: BTreeSet<_> = p["bindings"]
        .as_object()?
        .iter()
        .filter(|(k, _)| k.starts_with("parallel_"))
        .map(|(_, v)| v.as_u64())
        .collect();
    if sources.len() != 1 {
        return None;
    }
    let data = s.net_bits[(*sources.first()?)? as usize];
    let names = data[..w]
        .iter()
        .map(|&b| match b {
            0 => Some("GND".into()),
            1 => Some("3V3".into()),
            _ => s
                .input
                .iter()
                .position(|&x| x == b)
                .map(|n| format!("GPIO{n}")),
        })
        .collect::<Option<Vec<_>>>()?;
    for &(tick, clock, sense) in edges {
        let Some((clock, history)) = clock else {
            continue;
        };
        if sense != "rising" {
            continue;
        }
        for load in capture::input_support(s, s.next[r][0])
            .into_iter()
            .filter(|&p| p != clock)
        {
            for positive in [true, false] {
                let pin = s.input[load as usize];
                let take = if positive { pin } else { s.bdd.not(pin) };
                if (0..w).all(|b| {
                    let serial = if b == 0 { 0 } else { s.current[r][b - 1] };
                    let normal = s.bdd.mux(tick, serial, s.current[r][b]);
                    s.bdd.mux(take, data[b], normal) == s.next[r][b]
                }) {
                    return Some(
                        json!({"state_word":r,"parallel":names,"load_gpio":load,"load_active_high":positive,
                        "clock_gpio":clock,"history":history,"out_gpio":output,"initial":0,
                        "proof":"ROBDD equality on every projected D bit, observed top bit and all pad enables; zero serial fill and priority parallel load."}),
                    );
                }
            }
        }
    }
    None
}

pub(super) fn annotate(s: &mut Sample, c: &mut Circuits, edges: &[recognition::Trigger<'_>]) {
    let holds: Vec<_> = c
        .groups
        .iter()
        .filter(|g| g["kind"] == "enabled_register")
        .filter_map(|g| g["parameters"]["state_word"].as_u64())
        .collect();
    for g in &mut c.groups {
        if g["kind"] == "serial_shift"
            && let Some(i) = storage::identify(s, g, &holds).or_else(|| history::identify(s, g))
        {
            g["parameters"]["shift_ports"] = i;
        }
        if g["kind"] == "parallel_load_shift_register"
            && let Some(i) = match_ports(s, g, edges)
        {
            g["parameters"]["shift_ports"] = i;
        }
    }
}

fn bind(i: &Value, parts: &[Value], clock: &Value) -> Option<Value> {
    if i["mode"] == "sampled_consensus" {
        return history::bind(i, parts, clock);
    }
    if i["mode"] == "sampled_shift_and_store" {
        return storage::bind(i, parts, clock);
    }
    let parallel = i["parallel"]
        .as_array()?
        .iter()
        .map(|n| Some(n.as_str()?.to_owned()))
        .collect::<Option<Vec<_>>>()?;
    let find = |model: &str| {
        parts
            .iter()
            .find(|d| allocation::supply(d) && d["resource"]["model"] == model)
    };
    let chip = find("parallel_load_serial_out")?;
    let res = &chip["resource"];
    let width = res["width"].as_u64()? as usize;
    let inverted = i["load_active_high"].as_bool()?;
    if width == 0
        || !parallel.len().is_multiple_of(width)
        || parallel.len() / width + usize::from(inverted)
            > allocation::MAX_DISCRETE_PACKAGES as usize
        || res["load"] != "low"
        || res["edge"] != "rising"
        || res["serial_output"] != "highest stage"
    {
        return None;
    }
    let load = format!("GPIO{}", i["load_gpio"]);
    let clk = format!("GPIO{}", i["clock_gpio"]);
    let out = format!("GPIO{}", i["out_gpio"]);
    let mut d = allocation::Design::default();
    if inverted {
        let inv = find("inverter")?;
        place(
            &mut d,
            inv,
            "load polarity",
            pins(
                inv,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("A", &load),
                    ("Y", "load_n"),
                ],
            )?,
        );
    }
    let mut previous = "GND".to_string();
    for (k, data) in parallel.chunks(width).enumerate() {
        let net = if (k + 1) * width == parallel.len() {
            out.clone()
        } else {
            format!("serial{k}")
        };
        let mut p = pins(
            chip,
            &[
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("LOAD_n", if inverted { "load_n" } else { &load }),
                ("CLK", &clk),
                ("INHIBIT", "GND"),
                ("SER", &previous),
                ("Q", &net),
                ("Q_n", "NC"),
            ],
        )?;
        lanes(chip, &mut p, "D", data, "GND")?;
        place(
            &mut d,
            chip,
            "parallel load and shift toward serial output",
            p,
        );
        previous = net;
    }
    let mut config = settled(
        d,
        clock,
        "Parallel-load serial cascade",
        "Entire initialized driven serial output and enables",
        json!([
            format!(
                "Before observation shift {} zeros into the chain with load inactive, then establish the initialized clock level.",
                parallel.len()
            ),
            "Keep the parallel data stable during load through release; allow a full BIO sample. Separate load transitions from shift edges; hold each clock level until sampled. Observe only after publication and settling. Verify load aperture, cascade setup/hold, clock skew and pad loading at 3.3 V."
        ]),
    );
    config["shift_ports"] = i.clone();
    Some(config)
}
pub(super) fn configurations(g: &FunctionGraph, parts: &[Value], clock: &Value) -> Vec<Value> {
    g.circuits
        .iter()
        .flat_map(|c| &c.groups)
        .filter_map(|g| bind(&g["parameters"]["shift_ports"], parts, clock))
        .collect()
}
