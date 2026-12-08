//! Lower scheduled input edges and detector-free asynchronous recurrences.
use super::*;
use crate::{semantic_json::ints, xschem::read_json};
use indexmap::IndexMap;
use serde::Deserialize;

#[derive(Deserialize, Default)]
struct NetOrder {
    #[serde(default)]
    event_nets: IndexMap<String, String>,
    #[serde(default)]
    clock_complements: IndexMap<String, String>,
    #[serde(default)]
    input_complements: IndexMap<String, String>,
}
#[derive(Deserialize)]
struct Cached {
    semantic_selector: String,
    plan: NetOrder,
}
#[derive(Deserialize)]
struct Library {
    entries: Vec<Cached>,
}
impl Context<'_> {
    fn event_order(&self, iface: &Value, det: &[Value]) -> Result<NetOrder> {
        if !truthy(&iface["generic_cache_miss"]) {
            let cache: Library = read_json(
                &self
                    .root
                    .join("technology/neutral_event_interface_binding_cache_v1.json"),
            )?;
            if let Some(v) = cache
                .entries
                .into_iter()
                .find(|e| e.semantic_selector == iface["semantic_selector"])
            {
                return Ok(v.plan);
            }
        }
        let mut nets = NetOrder::default();
        for d in det {
            let id = name(&d["event_id"])?;
            nets.event_nets
                .insert(id.into(), name(&iface["event_nets"][id])?.into());
        }
        let mut complements = Vec::new();
        if let Some(m) = iface["clock_complements"].as_object() {
            for (n, net) in m {
                complements.push((n.parse::<i64>().map_err(|e| e.to_string())?, name(net)?));
            }
        }
        complements.sort();
        nets.clock_complements.extend(
            complements
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.into())),
        );
        Ok(nets)
    }
    pub(super) fn event_component(&self) -> Result<Value> {
        let phase = self.phase()?;
        let iface = self.interface_binding(Binding::Event, true)?;
        if !truthy(&iface) {
            return Err(
                "no neutral event-interface binding for this scheduler detector shape".into(),
            );
        }
        let det = items(&phase["scheduler_detectors"]);
        let unsupported = det
            .iter()
            .filter(|d| {
                !matches!(
                    d["kind"].as_str(),
                    Some("QUALIFIED_INPUT_EDGE" | "POLLING_PHASE_COMPLETION")
                )
            })
            .map(|d| &d["kind"])
            .collect::<Vec<_>>();
        if !unsupported.is_empty() {
            return Err(format!(
                "unsupported scheduler detector kinds: {}",
                repr(&json!(unsupported))
            ));
        }
        let nets = self.event_order(&iface, det)?;
        let mut inputs = Map::new();
        for d in det {
            let i = int(&d["input_bit"])?;
            inputs.insert(
                i,
                self.external(i).map_err(|_| {
                    format!("no project core-input binding for scheduler GPIO bit {i}")
                })?,
            );
            for q in items(&d["qualifiers"]) {
                if q["source"] != "GPIO_INPUT" {
                    return Err(format!("unsupported detector qualifier source {}", repr(q)));
                }
                let bit = int(&q["bit"])?;
                inputs.insert(
                    bit,
                    self.external(bit).map_err(|_| {
                        format!("no project core-input binding for qualifier GPIO bit {bit}")
                    })?,
                );
            }
        }
        let qedges = det
            .iter()
            .filter(|d| d["kind"] == "QUALIFIED_INPUT_EDGE")
            .collect::<Vec<_>>();
        let cfg = &iface["qualified_edge_delay"];
        let stages = cfg.get("stages").map_or(Ok(0), int)?;
        if !qedges.is_empty() && stages <= 0 {
            return Err("qualified edge detectors require a positive delay-stage policy".into());
        }
        let mut delayed = Map::new();
        let mut primitives = Vec::new();
        let mut comb = Map::new();
        for bit in qedges
            .iter()
            .map(|d| int(&d["input_bit"]))
            .collect::<Result<Set<_>>>()?
        {
            let mut prev = inputs[&bit].clone();
            for stage in 1..=stages {
                let out = format!("evt_b{bit}_d{stage}");
                primitives.push(json!({"kind":cfg["primitive_kind"],"implementation_class":cfg["implementation_class"],"input":prev,"output":out,"input_expr":["VAR",prev],"semantic":"temporal_delay_preserved"}));
                prev = out;
            }
            delayed.insert(bit, prev);
        }
        let mut complements = Map::new();
        for (i, n) in &nets.clock_complements {
            let i = i.parse::<i64>().map_err(|e| e.to_string())?;
            let src = self.external(i)?;
            let ci = &iface["clock_inverter"];
            primitives.push(json!({"kind":ci["primitive_kind"],"implementation_class":ci["implementation_class"],"input":src,"output":n,"input_expr":["VAR",src],"semantic":"clock_path_inversion_and_drive_preserved"}));
            complements.insert(i, n);
        }
        for (i, n) in &nets.input_complements {
            let i = i.parse::<i64>().map_err(|e| e.to_string())?;
            comb.insert(n.clone(), json!(["NOT", ["VAR", self.external(i)?]]));
            complements.insert(i, n);
        }
        let low = |i: &i64| {
            complements
                .get(i)
                .map_or_else(|| json!(["NOT", ["VAR", inputs[i]]]), |n| json!(["VAR", n]))
        };
        for d in &qedges {
            let eid = name(&d["event_id"])?;
            let out = nets
                .event_nets
                .get(eid)
                .ok_or_else(|| format!("no neutral output binding for scheduler event {eid}"))?;
            let bit = int(&d["input_bit"])?;
            let mut terms = Vec::new();
            for q in items(&d["qualifiers"]) {
                let i = int(&q["bit"])?;
                terms.push(if int(&q["level"])? != 0 {
                    low(&i)
                } else {
                    json!(["VAR", inputs[&i]])
                });
            }
            match d["edge"].as_str().unwrap_or("").to_uppercase().as_str() {
                "FALL" => terms.extend([
                    json!(["NOT", ["VAR", delayed[&bit]]]),
                    json!(["VAR", inputs[&bit]]),
                ]),
                "RISE" => terms.extend([low(&bit), json!(["VAR", delayed[&bit]])]),
                ev => return Err(format!("unsupported qualified edge {ev}")),
            }
            comb.insert(out.clone(), json!(["NOT", ["OR", terms]]));
        }
        let mut outs = nets
            .clock_complements
            .values()
            .chain(nets.input_complements.values())
            .chain(nets.event_nets.values())
            .cloned()
            .collect::<Vec<_>>();
        for r in items(&iface["reset_groups"]) {
            let evs = strings(&r["events"])?;
            let missing = evs
                .iter()
                .filter(|e| !nets.event_nets.contains_key(*e))
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                return Err(format!(
                    "reset group references unbound events {}",
                    repr(&json!(missing))
                ));
            }
            let mut terms = vec![json!(["VAR", "reset"])];
            terms.extend(evs.iter().map(|ev| json!(["VAR", nets.event_nets[ev]])));
            let n = name(&r["net"])?;
            comb.insert(n.to_owned(), json!(["OR", terms]));
            outs.push(n.into());
        }
        let mut ins = unique(inputs.into_values());
        if !ins.iter().any(|n| n == "reset") {
            ins.insert(0, "reset".into());
        }
        Ok(
            json!({"version":"bio2rtl-neutral-event-detector-contract-v1","component_class":"event_detectors","selector_sha256":self.key("event_detectors")?,"neutral_interface_binding":iface,
            "interface_inputs":ins,"interface_outputs":unique(outs),"combinational_outputs":comb,"dffs":[],"latches":[],"primitives":primitives,
            "derivation":{"kind":"scheduler-detector-semantics+project-io-binding+generic-event-primitive-policy","phase40_sha256":self.hash_file("semantic/phase40.ir.json")?,
            "scheduler_detector_count":det.len(),"qualified_edge_count":qedges.len(),"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
    pub(super) fn async_latch(&self) -> Result<Value> {
        let arch = self.read("architecture_ir_v16_stage3_seedless.json")?;
        let phase = self.phase()?;
        let entries = items(&arch["non_dff_state"])
            .iter()
            .filter(|e| {
                matches!(
                    e["proof"].as_str(),
                    Some(
                        "phase_ir_detector_free_async_recurrence"
                            | "phase_ir_event_free_hidden_state_exact_quotient"
                    )
                )
            })
            .collect::<Vec<_>>();
        let [e] = entries.as_slice() else {
            return Err(format!(
                "natural async lowering currently requires one latch entry, got {}",
                entries.len()
            ));
        };
        let rec = &e["async_recurrence"];
        if !matches!(
            rec["proof_model"].as_str(),
            Some(
                "FULL_INPUT_CUBE_SET_RESET_HOLD_NO_TOGGLE"
                    | "EXACT_REACHABLE_EVENT_FREE_HIDDEN_STATE_QUOTIENT_SET_RESET_HOLD_NO_TOGGLE"
            )
        ) {
            return Err("async recurrence proof model missing".into());
        }
        if rec.get("reset_value").map_or(Ok(0), int)? != 0 {
            return Err(
                "natural async latch reset=1 requires explicit polarity realization".into(),
            );
        }
        let source = name(&e["semantic_source"])?;
        let bits = ints(&e["semantic_bits"])?;
        let [bit] = bits.as_slice() else {
            return Err("natural async latch must be one semantic bit".into());
        };
        let prov = items(&phase["architectural_registers"])
            .iter()
            .find(|r| r["id"] == source)
            .and_then(|r| r["provenance"].as_str());
        let prefix = match prov {
            Some("gpio_data") => "gdata".into(),
            Some("gpio_direction") => "gdir".into(),
            _ => format!("{}_b", source.to_lowercase()),
        };
        let q = format!("{prefix}{bit}");
        let qb = format!("{q}_n");
        let ibits = rec
            .get("input_bits")
            .map(ints)
            .transpose()?
            .unwrap_or_default();
        let absent = ibits
            .iter()
            .filter(|&&b| self.external(b).is_err())
            .collect::<Vec<_>>();
        if !absent.is_empty() {
            return Err(format!(
                "async recurrence GPIO inputs have no project core binding: {}",
                repr(&json!(absent))
            ));
        }
        let mut vars = ibits
            .iter()
            .map(|&b| self.external(b))
            .collect::<Result<Vec<_>>>()?;
        let cells = items(&rec["truth_table"]);
        let mut actions = Map::new();
        for r in cells {
            let key = ibits
                .iter()
                .map(|b| int(&r["inputs"][b.to_string()]))
                .collect::<Result<Vec<_>>>()?;
            actions.insert(key, name(&r["action"])?);
        }
        let mut set = Vec::new();
        let mut reset = Vec::new();
        let mut checked = 0;
        for row in predicates::states(vars.len())? {
            let key = row.iter().map(|&v| i64::from(v)).collect::<Vec<_>>();
            match actions.get(&key) {
                Some(&"SET") => set.push(row),
                Some(&"RESET") => reset.push(row),
                Some(_) => {}
                None => return Err("async recurrence input cube is not total".into()),
            }
            checked += 1;
        }
        if checked != actions.len() {
            return Err("async recurrence input cube is not total".into());
        }
        let set_expr = predicates::minimize(vars.clone(), set, Vec::new())?;
        let rst_net = format!("{q}_async_reset");
        let set_net = format!("{q}_async_set");
        let mut comb = json!({(&set_net):["AND",[set_expr,["NOT",["VAR","reset"]]]]});
        let mut resets = vec!["reset".into()];
        if !reset.is_empty() {
            comb[&rst_net] = predicates::minimize(vars.clone(), reset, Vec::new())?;
            resets.push(rst_net);
        }
        vars.push("reset".into());
        Ok(
            json!({"version":"bio2rtl-neutral-natural-async-latch-v1","component_class":"natural_async_latch","selector_sha256":self.key("natural_async_latch")?,
            "interface_inputs":vars,"interface_outputs":[q,qb],"combinational_outputs":comb,"dffs":[],"primitives":[],"latches":[{"implementation_class":"cross_coupled_nor","q":q,"qb":qb,"set_inputs":[set_net],"reset_inputs":resets}],
            "derivation":{"kind":if truthy(&rec["hidden_sources"]){"exact-reachable-hidden-state-quotient-set-reset-hold-recurrence"}else{"full-input-cube-detector-free-set-reset-hold-recurrence"},
            "semantic_source":source,"semantic_bit":bit,"truth_rows":cells.len(),"event_free_used_as_clock":false,"artificial_clock_created":false,"reset_dominates_set":true,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
}
