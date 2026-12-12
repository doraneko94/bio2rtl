//! Close the phase ports of an already matched datapath with decoded, spaced pulses.
use super::discrete_capture::{lanes, pins, place, settled};
use super::*;

struct Sequence {
    strobes: &'static [(usize, &'static str)],
    binding: &'static str,
}

impl Sequence {
    fn from_design(base: &Value) -> Option<Self> {
        if matches!(
            base["counter_ports"]["mode"].as_str(),
            Some("sampled_requests" | "sampled_terminal")
        ) {
            Some(Self {
                strobes: &[(5, "STROBE_n")],
                binding: "counter_ports",
            })
        } else if base["shift_ports"]["mode"] == "sampled_consensus" {
            Some(Self {
                strobes: &[(5, "STROBE_n")],
                binding: "shift_ports",
            })
        } else if base["shift_ports"]["mode"] == "sampled_shift_and_store" {
            Some(Self {
                strobes: &[(4, "SAVE_n"), (7, "SHIFT_n")],
                binding: "shift_ports",
            })
        } else {
            None
        }
    }

    fn timing_windows(&self) -> Vec<Value> {
        let mut windows = Vec::new();
        let mut previous = ("SAMPLE rising", 2);
        for &(slot, signal) in self.strobes {
            windows.push(json!({"from":previous.0,"to":signal,"edge":"assert low",
                "available_reference_periods":slot-previous.1,"check":"settling and setup including skew"}));
            windows.push(json!({"from":signal,"to":signal,"edge":"assert low to release high",
                "available_reference_periods":1,"check":"minimum pulse width after decoder/gate delay spread"}));
            previous = (signal, slot + 1);
        }
        windows.push(json!({"from":previous.0,"edge":"release high to next acquisition","to":"SAMPLE rising",
            "available_reference_periods":12-previous.1,"check":"counter ripple, comparison or register output to publication setup"}));
        windows
    }

    fn contract(&self) -> Value {
        json!({"sample_on_rise":2,"period_in_reference_cycles":10,"pulses":self.strobes.iter()
            .map(|(slot,net)|json!({"net":net,"assert_low_at":slot,"release_high_at":slot+1})).collect::<Vec<_>>(),
            "publication":"Sample requests and publish previous state on the same rising SAMPLE edge.",
            "active_edges":"Count, store and shift on the trailing rising edge of their selected low pulse. An active-low parallel load takes effect during its pulse."})
    }
}

pub(super) fn configurations(base: &mut Value, parts: &[Value], clock: &Value) -> Vec<Value> {
    let Some(seq) = Sequence::from_design(base) else {
        return vec![];
    };
    base["phase_control"] = json!({"class":"external_control","required":base["required_external_clock_signals"],
        "initialization":"Board supplies the clear and sample/store sequence specified in operating conditions."});
    [true, false]
        .into_iter()
        .filter_map(|local| bind(base, &seq, parts, clock, local))
        .collect()
}

fn bind(
    base: &Value,
    seq: &Sequence,
    parts: &[Value],
    clock: &Value,
    local: bool,
) -> Option<Value> {
    let model = |kind: &str| {
        parts
            .iter()
            .find(|p| allocation::supply(p) && p["resource"]["model"] == kind)
    };
    let decade = model("decoded_decade")?;
    let nand = model("schmitt_nand_quad")?;
    let por = model("active_low_por")?;
    let serial = base[seq.binding]["mode"] == "sampled_shift_and_store";
    let rows = base["assignments"].as_array()?;
    if rows.len() + 3 + usize::from(serial) > allocation::MAX_DISCRETE_PACKAGES as usize {
        return None;
    }
    let mut d = allocation::Design::default();
    d.devices = serde_json::from_value(base["devices"].clone()).ok()?;
    d.assignments = rows.clone();
    for row in &mut d.assignments {
        let dev = parts.iter().find(|p| p["part"] == row["device"])?;
        let map = &dev["resource"]["pins"];
        let mut connect = |pin: &str, prior: &str, net: &str| -> Option<()> {
            let key = map[pin].as_u64()?.to_string();
            if row["pins"][&key] != prior {
                return None;
            }
            row["pins"][&key] = json!(net);
            Some(())
        };
        if dev["logic_sites"]["fixed_truth"] == 7 {
            continue;
        }
        match dev["resource"]["model"].as_str()? {
            "bidirectional_shift_register" => connect("MR_n", "INIT_CLEAR_n", "POWER_OK")?,
            "positive_d_register" => connect("CLR_n", "3V3", "POWER_OK")?,
            "binary_counter" => connect("CLR_n", "INIT_CLEAR_n", "POWER_OK")?,
            "shift_with_storage" => {
                connect("SRCLR_n", "INIT_CLEAR_n", "POWER_OK")?;
                connect("RCLK", "save_clock", "store_clock")?;
            }
            "dual_clock_up_down_counter"
            | "active_low_decoder"
            | "active_low_equality_comparator" => (),
            _ => return None,
        }
    }
    place(
        &mut d,
        por,
        "hold reset until supply and RC startup have settled",
        pins(
            por,
            &[("VCC", "3V3"), ("GND", "GND"), ("RESET_n", "POWER_OK")],
        )?,
    );
    let rails = [("VCC", "3V3"), ("GND", "GND")];
    let mut dec = pins(
        decade,
        &[
            rails[0],
            rails[1],
            ("CP", "PHASE_CLK"),
            ("MR", "INIT_CLEAR"),
            ("CE_n", "GND"),
            ("TC", "NC"),
        ],
    )?;
    let mut taps = vec!["NC".to_owned(); 10];
    taps[2] = "SAMPLE".into();
    let input = if local { "RC_SENSE" } else { "REF_CLK" };
    let mut gates = vec![
        ("POWER_OK", input, "PHASE_CLK"),
        ("POWER_OK", "POWER_OK", "INIT_CLEAR"),
    ];
    let sources = ["phase_first", "phase_second"];
    for ((slot, net), tap) in seq.strobes.iter().zip(sources) {
        taps[*slot] = tap.into();
        gates.push((tap, tap, net));
    }
    lanes(decade, &mut dec, "Q", &taps, "NC")?;
    place(&mut d, decade, "decoded nonadjacent phase slots", dec);
    let mut wire = pins(nand, &rails)?;
    for (role, signals, unused) in [
        (
            "A",
            gates.iter().map(|g| g.0.to_owned()).collect::<Vec<_>>(),
            "GND",
        ),
        ("B", gates.iter().map(|g| g.1.to_owned()).collect(), "GND"),
        ("Y", gates.iter().map(|g| g.2.to_owned()).collect(), "NC"),
    ] {
        lanes(nand, &mut wire, role, &signals, unused)?;
    }
    place(
        &mut d,
        nand,
        "clock conditioning, clear and phase polarity",
        wire,
    );
    if serial {
        logic_gates(
            &mut d,
            parts,
            8,
            &[("save_clock", "POWER_OK", "store_clock")],
            "clock cleared shift contents into storage on reset release",
        )?;
    }
    let class = if local { "autonomous" } else { "common_clock" };
    let required = if local { vec![] } else { vec!["REF_CLK"] };
    let mut conditions = vec![
        "Regulated 3.3 V; hold supply below supervisor threshold for a qualified reset, then allow its full release delay. Observe after reset recovery and settling.",
        "At slot 2 acquire the same input levels as the BIO aperture and publish previous state. Inputs must meet setup/hold. Comparison is at settled samples; absolute BIO clock phase is unqualified.",
        "Separate active slots by idle counts. Budget decoder skew, sample CLK-to-Q and hold, worst cascade or comparison, strobe width, load/clear recovery and publication setup at actual 3.3 V, load and temperature.",
    ];
    if serial {
        conditions.push("At supervisor release copy the asynchronously cleared shift bank into storage. Leave time for this rising storage edge and its data hold before the first shift. SAVE completes before SHIFT.");
    }
    conditions.push(if local {"Schmitt NAND oscillator: charge the feedback capacitor throughout reset, then cross both hysteresis thresholds each cycle. Qualify leakage, output swing, capacitor bias, R/C and threshold tolerance, first clock recovery and fastest period on the board."}else{"REF_CLK starts low at reset release. Allow reset recovery before the first falling reference edge; maintain full high/low pulses. PHASE_CLK advances on falling REF_CLK."});
    let mut cfg = settled(
        d,
        clock,
        if local {
            "Onboard RC clock with decoded phases"
        } else {
            "Single reference clock with decoded phases"
        },
        "Initialized and settled sample transfer including generated phase order",
        json!(conditions),
    );
    cfg["external_components"][0]["from"] = json!("3V3");
    cfg["external_components"][0]["to"] = json!("GND");
    if local {
        let items = cfg["external_components"].as_array_mut()?;
        items.push(json!({"part":"feedback resistor","ohms":20000,"quantity":1,"from":"PHASE_CLK","to":"RC_SENSE"}));
        items.push(json!({"part":"timing capacitor","capacitance_nf":100,"quantity":1,"from":"RC_SENSE","to":"GND"}));
    }
    cfg["phase_control"] = json!({"class":class,"required":required,"schedule":seq.contract(),"data_binding":base[seq.binding],
        "initialization":"Power supervisor clears phase, publication and data registers. First acquisition at Q2.",
        "settling_windows":seq.timing_windows(),
        "hold_checks":"Check minimum source CLK-to-Q and minimum data-path delay against clock skew and receiving hold; dead slots do not correct a same-edge hold violation.",
        "reference_period_s":null,"maximum_frequency_hz":null,"physical_timing":"UNKNOWN","board":"NOT_TESTED"});
    cfg["required_external_clock_signals"] = json!(required);
    Some(cfg)
}

/// Pack a short, fixed set of binary control functions in one catalog package.
pub(super) fn logic_gates(
    design: &mut allocation::Design,
    parts: &[Value],
    table: u64,
    connections: &[(&str, &str, &str)],
    role: &str,
) -> Option<()> {
    let gate = parts.iter().find(|p| {
        allocation::supply(p)
            && p["logic_sites"]["fixed_truth"] == table
            && p["logic_sites"]["sites"]
                .as_array()
                .is_some_and(|sites| sites.len() >= connections.len())
    })?;
    let profile = &gate["logic_sites"];
    let mut wires = BTreeMap::from([
        (profile["supply_pins"]["VCC"].as_u64()?, "3V3".into()),
        (profile["supply_pins"]["GND"].as_u64()?, "GND".into()),
    ]);
    for (i, site) in profile["sites"].as_array()?.iter().enumerate() {
        let a = site["inputs"].as_array()?;
        if a.len() != 2 {
            return None;
        }
        let (left, right, out) = connections.get(i).copied().unwrap_or(("GND", "GND", "NC"));
        wires.insert(a[0].as_u64()?, left.into());
        wires.insert(a[1].as_u64()?, right.into());
        wires.insert(site["output"].as_u64()?, out.into());
    }
    place(design, gate, role, wires);
    Some(())
}
