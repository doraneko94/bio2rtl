//! Pack the observable Boolean decision DAG or a recognized storage cut into catalog ICs.
//! Pin numbers come from the selected package, including unused lanes.
use super::*;
use crate::word_updates::gpio::cuts::ParallelCapture;
pub(super) type Wires = BTreeMap<u64, String>;

pub(super) fn pins(d: &Value, roles: &[(&str, &str)]) -> Option<Wires> {
    let resource = &d["resource"];
    let mut wire: Wires = roles
        .iter()
        .map(|(pin, net)| Some((resource["pins"][pin].as_u64()?, net.to_string())))
        .collect::<Option<_>>()?;
    if let Some(nc) = resource["pins"]["NC"].as_u64() {
        wire.insert(nc, "NC".into());
    }
    if let Some(spare) = resource["idle_pins"].as_object() {
        for (net, numbers) in spare {
            for number in numbers.as_array()? {
                if wire.insert(number.as_u64()?, net.clone()).is_some() {
                    return None;
                }
            }
        }
    }
    Some(wire)
}
pub(super) fn lanes(
    d: &Value,
    pins: &mut Wires,
    role: &str,
    signals: &[String],
    unused: &str,
) -> Option<()> {
    for (i, p) in d["resource"]["pins"][role].as_array()?.iter().enumerate() {
        pins.insert(
            p.as_u64()?,
            signals.get(i).map_or(unused, String::as_str).into(),
        );
    }
    Some(())
}

#[derive(Default, Clone)]
pub(super) struct PackagePlan {
    pub(super) selectors: BTreeMap<String, Vec<(String, String, String)>>,
    // (D, Q) lanes. Common sample edge and clear are checked at the cut.
    pub(super) storage: Vec<(String, String)>,
    pub(super) publication: Vec<(String, String)>,
}

impl PackagePlan {
    pub(super) fn mux(&mut self, select: &str, a: String, b: String, y: String) {
        self.selectors
            .entry(select.into())
            .or_default()
            .push((a, b, y));
    }
    /// Add identity paths only on publication nets whose earliest registered
    /// arrival missed hold. Tying both data inputs preserves every sampled bit.
    pub(super) fn delay_publication(&self, violations: &Value) -> Option<Self> {
        let nets: BTreeSet<_> = violations
            .as_array()?
            .iter()
            .map(|v| v["net"].as_str())
            .collect::<Option<_>>()?;
        if nets.is_empty() {
            return None;
        }
        let mut plan = self.clone();
        let mut lanes = BTreeMap::new();
        for (data, _) in &mut plan.publication {
            if nets.contains(data.as_str()) {
                let next = format!("holdbuf{}", lanes.len());
                *data = lanes.entry(data.clone()).or_insert(next).clone();
            }
        }
        if lanes.len() != nets.len() {
            return None;
        }
        for (d, y) in lanes {
            plan.mux("GND", d.clone(), d, y);
        }
        Some(plan)
    }
    pub(super) fn capture(b: &ParallelCapture) -> Option<Self> {
        if b.history != 0 || b.initial != 0 || !matches!(b.edge, "falling" | "rising") {
            return None;
        }
        let mut plan = Self::default();
        let trig = format!("GPIO{}", b.trigger);
        let (select, gate) = if b.edge == "falling" {
            (trig.as_str(), "history")
        } else {
            ("history", trig.as_str())
        };
        plan.mux(select, gate.into(), "GND".into(), "capture".into());
        for (i, (out, input)) in b.bits.iter().enumerate() {
            let q = format!("hold{i}");
            let d = format!("next{i}");
            plan.mux("capture", q.clone(), format!("GPIO{input}"), d.clone());
            plan.storage.push((d, q.clone()));
            plan.publication.push((q, format!("GPIO{out}")));
        }
        plan.storage.push((trig, "history".into()));
        Some(plan)
    }
}

pub(super) fn bind_core(
    plan: &PackagePlan,
    bank: &Value,
    mux: &Value,
    place: &mut impl FnMut(&Value, &str, Wires),
) -> Option<()> {
    let muxes = |sel: &str, a: &[String], v: &[String], y: &[String]| -> Option<Vec<Wires>> {
        let width = mux["resource"]["lanes"].as_u64()? as usize;
        let mut units = vec![];
        for ((a, v), y) in a.chunks(width).zip(v.chunks(width)).zip(y.chunks(width)) {
            let mut w = pins(
                mux,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("select", sel),
                    ("enable_n", "GND"),
                ],
            )?;
            lanes(mux, &mut w, "A", a, "GND")?;
            lanes(mux, &mut w, "B", v, "GND")?;
            lanes(mux, &mut w, "Y", y, "NC")?;
            units.push(w);
        }
        Some(units)
    };
    for (select, group) in &plan.selectors {
        let a = group.iter().map(|v| v.0.clone()).collect::<Vec<_>>();
        let b = group.iter().map(|v| v.1.clone()).collect::<Vec<_>>();
        let y = group.iter().map(|v| v.2.clone()).collect::<Vec<_>>();
        for w in muxes(select, &a, &b, &y)? {
            place(mux, "shared select", w);
        }
    }
    let (next, q): (Vec<_>, Vec<_>) = plan.storage.iter().cloned().unzip();
    let bank_width = bank["resource"]["lanes"].as_u64()? as usize;
    for (d, q) in next.chunks(bank_width).zip(q.chunks(bank_width)) {
        let mut w = pins(
            bank,
            &[
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("CLK", "sample"),
                ("CLR_n", "reset_n"),
            ],
        )?;
        lanes(bank, &mut w, "D", d, "GND")?;
        lanes(bank, &mut w, "Q", q, "NC")?;
        place(bank, "sample history and retained data", w);
    }
    Some(())
}

pub(super) fn bind(
    plan: &PackagePlan,
    implementation: &str,
    parts: &[Value],
    osc_row: &Value,
) -> Option<Value> {
    let model = |m: &str| {
        parts
            .iter()
            .find(|d| allocation::supply(d) && d["resource"]["model"] == m)
    };
    let (bank, mux, out, en, osc, por) = (
        model("positive_d_register")?,
        model("common_select_mux")?,
        model("tristate_output_register")?,
        model("sample_or_toggle")?,
        model("resistor_clock")?,
        model("active_low_por")?,
    );
    let mut devices = BTreeMap::<String, usize>::new();
    let mut packages = vec![];
    let mut place = |d: &Value, role: &str, p: Wires| {
        let part = d["part"].as_str().unwrap();
        let unit = devices.entry(part.to_string()).or_default();
        *unit += 1;
        packages.push(json!({"part":part,"unit":format!("{part}#{unit}"),"role":role,"pins":p}));
    };
    bind_core(plan, bank, mux, &mut place)?;
    let (stored, output): (Vec<_>, Vec<_>) = plan.publication.iter().cloned().unzip();
    let out_width = out["resource"]["lanes"].as_u64()? as usize;
    for (d, q) in stored.chunks(out_width).zip(output.chunks(out_width)) {
        let mut w = pins(
            out,
            &[
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("CLK", "sample"),
                ("OE_n", "disable"),
            ],
        )?;
        lanes(out, &mut w, "D", d, "GND")?;
        lanes(out, &mut w, "Q", q, "NC")?;
        place(out, "publish previous sample", w);
    }
    {
        place(
            en,
            "drive after first sample",
            pins(
                en,
                &[
                    ("VCC", "3V3"),
                    ("GND", "GND"),
                    ("CLK", "sample"),
                    ("D", "3V3"),
                    ("PRE_n", "3V3"),
                    ("CLR_n", "reset_n"),
                    ("Q", "NC"),
                    ("Q_n", "disable"),
                ],
            )?,
        );
    }
    let div = match osc_row["settings"]["DIV"].as_str()? {
        "V+" => "3V3",
        "open" => "NC",
        "GND" => "GND",
        _ => return None,
    };
    place(
        osc,
        "sample timebase",
        pins(
            osc,
            &[
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("OUT", "sample"),
                ("SET", "rset"),
                ("DIV", div),
            ],
        )?,
    );
    place(
        por,
        "power-on reset",
        pins(
            por,
            &[("VCC", "3V3"), ("GND", "GND"), ("RESET_n", "reset_n")],
        )?,
    );
    let cap_count = packages.len();
    Some(
        json!({"implementation":implementation,"status":"PARTIAL MATCH","devices":devices,"assignments":packages,"unassigned":[],
        "logic_family_exception":"This rated sample-clock path needs characterized minimum and maximum propagation, setup and hold arcs at 3.3 V. These HC package arcs are not qualified in the catalog.","logical_scope":"Observable state closure, registered previous-value publication and startup output enable. Compare after reset at settled sample boundaries.",
        "timing":osc_row,"external_components":[{"part":"bypass capacitor","capacitance_nf":100,"quantity":cap_count,"from":"3V3","to":"GND","location":"one at each IC"},{"part":"RSET","quantity":1,"ohms":osc_row["settings"]["SET_to_Vplus_ohm"],"from":"3V3","to":"rset"}],
        "conditions":["Regulated 3.3 V. Reset release must meet recovery/removal or be synchronized on the carrier.","Input aperture includes combinational edge and mux propagation, plus D setup/hold. Check fanout, clock skew, output-enable skew and pad load.","The resistor sets a nominal frequency; independent clocks have no guaranteed phase relationship."],
        "guaranteed_pad_rate_hz":null,"cpu_interventions_after_start":0,"qualification":"NOT_TESTED"}),
    )
}

/// Bind a proven counter-to-register bus to package channels. The external
/// edges replace BIO sampling only on settled, separated-event observations.
pub(super) fn edge_clocked(g: &FunctionGraph, parts: &[Value], clock: &Value) -> Option<Value> {
    if g.features.len() != 2 || !g.residual.is_empty() {
        return None;
    }
    let (hid, h) = g.features.iter().find(|(_, f)| f.kind == Kind::DataHold)?;
    let cid = h.evidence["count_source"].as_str()?;
    let c = g.features.get(cid)?;
    let reset = h.evidence["clear_gpio_active_high"].as_u64()?;
    if c.kind != Kind::Counter
        || c.width != h.width
        || c.width == 0
        || c.evidence["clear_gpio_active_high"].as_u64()? != reset
        || h.edge != "rising"
        || c.edge != "falling"
        || h.outputs.len() != h.width
        || !g
            .connections
            .iter()
            .any(|e| e["from"] == cid && e["to"] == *hid && e["width"] == h.width)
    {
        return None;
    }
    let find = |model: &str| {
        parts
            .iter()
            .find(|d| allocation::supply(d) && d["resource"]["model"] == model)
    };
    let ctr = parts.iter().find(|d| {
        let r = &d["resource"];
        allocation::supply(d)
            && r["model"] == "binary_counter"
            && r["edge"] == c.edge
            && r["reset"] == "asynchronous active high"
            && r["cascade"]["direction"] == "up"
            && r["cascade"]["reset_to"] == 0
            && r["cascade"]["carry_edge"] == c.edge
            && r["width"]
                .as_u64()
                .is_some_and(|w| w > 0 && r["cascade"]["output_bit"].as_u64() == Some(w - 1))
            && r["package_channels"].as_array().is_some_and(|a| {
                a.iter()
                    .map(|ch| ch["Q"].as_array().map_or(0, Vec::len))
                    .sum::<usize>()
                    >= c.width
            })
    })?;
    let reg = parts.iter().find(|d| {
        allocation::supply(d)
            && d["resource"]["model"] == "positive_d_register"
            && d["resource"]["pins"]["CLR_n"].is_number()
            && d["resource"]["lanes"]
                .as_u64()
                .is_some_and(|n| n >= h.width as u64)
    })?;
    let inv = find("inverter")?;
    let reset = format!("GPIO{reset}");
    let clk = format!("GPIO{}", c.input?);
    let latch = format!("GPIO{}", h.input?);
    let r = &ctr["resource"];
    let mut cp = Wires::from([
        (r["ground_pin"].as_u64()?, "GND".into()),
        (r["supply_pin"].as_u64()?, "3V3".into()),
    ]);
    let mut bus = Vec::new();
    for ch in r["package_channels"].as_array()? {
        let used = bus.len() < c.width;
        let clock = if !used {
            "GND".into()
        } else {
            bus.last().cloned().unwrap_or_else(|| clk.clone())
        };
        cp.insert(ch["CLK"].as_u64()?, clock);
        cp.insert(
            ch["CLR"].as_u64()?,
            if used { reset.clone() } else { "3V3".into() },
        );
        let outputs = ch["Q"].as_array()?;
        if outputs.len() as u64 != r["width"].as_u64()? {
            return None;
        }
        for p in outputs {
            let net = if bus.len() < c.width {
                let name = format!("count{}", bus.len());
                bus.push(name.clone());
                name
            } else {
                "NC".into()
            };
            cp.insert(p.as_u64()?, net);
        }
    }
    let mut rp = pins(
        reg,
        &[
            ("CLK", &latch),
            ("CLR_n", "clear_n"),
            ("VCC", "3V3"),
            ("GND", "GND"),
        ],
    )?;
    let mut pads = vec![String::new(); h.width];
    for (&pin, &bit) in &h.outputs {
        *pads.get_mut(bit)? = format!("GPIO{pin}");
    }
    if pads.iter().any(String::is_empty) {
        return None;
    }
    lanes(reg, &mut rp, "D", &bus, "GND")?;
    lanes(reg, &mut rp, "Q", &pads, "NC")?;
    let ip = pins(
        inv,
        &[
            ("A", &reset),
            ("Y", "clear_n"),
            ("VCC", "3V3"),
            ("GND", "GND"),
        ],
    )?;
    let mut design = super::allocation::Design::default();
    for (dev, func, role, wire) in [
        (ctr, cid, "cascaded modulo counter", cp),
        (reg, hid.as_str(), "capture register", rp),
        (inv, hid.as_str(), "clear polarity", ip),
    ] {
        let unit = design.part(dev);
        design.assignments.push(json!({"function":func,"unit":unit,"device":dev["part"],"role":role,"pins":wire,"source":dev["source"]}));
    }
    let mut unassigned = Vec::new();
    if matches!(
        clock["equivalence"].as_str(),
        Some("cycle-equivalent" | "timing-equivalent")
    ) || clock["quantum_sampled"] == false
    {
        unassigned.push("The asynchronous package clocks do not establish the requested BIO sampling and publication timing.");
    }
    let status = if unassigned.is_empty() {
        "CONDITIONAL MATCH"
    } else {
        "PARTIAL MATCH"
    };
    let mut setup = json!({"status":status,"implementation":"Edge-clocked counter with parallel capture",
        "devices":design.devices,"assignments":design.assignments,"unassigned":unassigned,"cpu_interventions_after_start":0,
        "external_components":[{"part":"bypass capacitor","quantity":3,"capacitance_nf":100}],
        "conditions":"Apply reset before use. Establish the initial input levels during reset; keep them stable through release. Separate count, capture and reset edges. Hold each level across a BIO sample and observe after publication. Capture only after counter ripple and register setup; meet hold and reset recovery. Board timing and hardware NOT_TESTED."});
    setup["package_nets"] = super::architecture::package_nets(&setup);
    Some(setup)
}

pub(super) fn place(d: &mut allocation::Design, p: &Value, role: &str, wire: Wires) {
    let unit = d.part(p);
    d.assignments.push(json!({"unit":unit,"device":p["part"],"source":p["source"],"role":role,"function":role,"pins":wire}));
}
/// Pack independent lanes sharing the external sample edge. Startup requires
/// a real sample of initialized inputs; the asynchronous clear stays inactive.
pub(super) fn sample_registers(
    design: &mut allocation::Design,
    bank: &Value,
    d: &[String],
    q: &[String],
) -> Option<()> {
    let width = bank["resource"]["lanes"].as_u64()? as usize;
    if width == 0 || d.len() != q.len() {
        return None;
    }
    for (inputs, outputs) in d.chunks(width).zip(q.chunks(width)) {
        let mut w = pins(
            bank,
            &[
                ("VCC", "3V3"),
                ("GND", "GND"),
                ("CLK", "SAMPLE"),
                ("CLR_n", "3V3"),
            ],
        )?;
        lanes(bank, &mut w, "D", inputs, "GND")?;
        lanes(bank, &mut w, "Q", outputs, "NC")?;
        place(
            design,
            bank,
            "latch external requests and publish the prior sample",
            w,
        );
    }
    Some(())
}
/// Common evidence boundary for external-clock, settled-pad bindings.
pub(super) fn settled(
    design: allocation::Design,
    clock: &Value,
    method: &str,
    scope: &str,
    conditions: Value,
) -> Value {
    let timed = matches!(
        clock["equivalence"].as_str(),
        Some("cycle-equivalent" | "timing-equivalent")
    ) || clock["quantum_sampled"] == false;
    let mut config = json!({"implementation":method,"logical_scope":scope,"status":if timed{"PARTIAL MATCH"}else{"CONDITIONAL MATCH"},
        "unassigned":if timed{vec!["Requested timing exceeds the settled-event contract"]}else{vec![]},
        "devices":design.devices,"assignments":design.assignments,"qualification":"NOT_TESTED","guaranteed_pad_rate_hz":null,
        "external_components":[{"part":"bypass capacitor","capacitance_nf":100,"quantity":design.assignments.len()}],
        "conditions":conditions,"cpu_interventions_after_start":0});
    config["package_nets"] = architecture::package_nets(&config);
    config
}
