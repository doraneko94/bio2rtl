//! Pack the observable Boolean decision DAG or a recognized storage cut into catalog ICs.
//! Pin numbers come from the selected package, including unused lanes.
use super::*;
use crate::word_updates::gpio::cuts::ParallelCapture;
pub(super) type Wires = BTreeMap<u64, String>;

pub(super) fn pins(d: &Value, roles: &[(&str, &str)]) -> Option<Wires> {
    roles
        .iter()
        .map(|(pin, net)| Some((d["resource"]["pins"][pin].as_u64()?, net.to_string())))
        .collect()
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

    /// Place the exact observable decision DAG already traversed for CPU lowering.
    /// ROM/reset patterns requiring nonzero storage and large external glue remain outside this search.
    pub(super) fn observable<'a>(
        s: &crate::word_updates::gpio::functions::Sample,
        state: &BTreeSet<(usize, usize)>,
        nodes: impl ExactSizeIterator<Item = &'a usize>,
        pads: &BTreeSet<usize>,
    ) -> Option<Self> {
        if nodes.len() > 96
            || state.len() > 48
            || state.iter().any(|&(w, b)| s.initial[w] >> b & 1 != 0)
        {
            return None;
        }
        let mut plan = Self::default();
        let mut names = BTreeMap::from([(0, "GND".to_owned()), (1, "3V3".to_owned())]);
        let qname = |w: usize, b: usize| format!("state{w}b{b}");
        for &id in nodes {
            let (v, l, h) = s.bdd.decision(id)?;
            let (w, b, input) = crate::word_updates::gpio::functions::sample_variable(v);
            let sel = if input {
                format!("GPIO{b}")
            } else {
                qname(w, b)
            };
            let out = if (l, h) == (0, 1) {
                sel
            } else {
                let dest = format!("mux{id}");
                plan.mux(
                    &sel,
                    names.get(&l)?.clone(),
                    names.get(&h)?.clone(),
                    dest.clone(),
                );
                dest
            };
            names.insert(id, out);
        }
        for &(w, b) in state {
            plan.storage
                .push((names.get(&s.next[w][b])?.clone(), qname(w, b)));
        }
        for &p in pads {
            plan.publication.push((
                qname(crate::word_updates::gpio::DATA, p),
                format!("GPIO{p}"),
            ));
        }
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
    bind_clocked(plan, implementation, parts, osc_row, true)
}

pub(super) fn bind_clocked(
    plan: &PackagePlan,
    implementation: &str,
    parts: &[Value],
    osc_row: &Value,
    delay_enable: bool,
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
    if delay_enable {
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
        "logical_scope":"Observable state closure, registered previous-value publication and startup output enable. Compare after reset at settled sample boundaries.",
        "timing":osc_row,"external_components":[{"part":"bypass capacitor","capacitance_nf":100,"quantity":cap_count,"from":"3V3","to":"GND","location":"one at each IC"},{"part":"RSET","quantity":1,"ohms":osc_row["settings"]["SET_to_Vplus_ohm"],"from":"3V3","to":"rset"}],
        "conditions":["Regulated 3.3 V. Reset release must meet recovery/removal or be synchronized on the carrier.","Input aperture includes combinational edge and mux propagation, plus D setup/hold. Check fanout, clock skew, output-enable skew and pad load.","The resistor sets a nominal frequency; independent clocks have no guaranteed phase relationship."],
        "guaranteed_pad_rate_hz":null,"cpu_interventions_after_start":0,"qualification":"NOT_TESTED"}),
    )
}
