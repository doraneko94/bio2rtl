use super::*;
impl Context<'_> {
    pub(super) fn bound(&self, c: &str) -> Result<Value> {
        let plan = self.combinational_binding(c)?;
        if !truthy(&plan) {
            return Err(format!("no neutral combinational-output binding for {c}"));
        }
        let outs = plan["outputs"].as_object().cloned().unwrap_or_default();
        let mut comb = plan["helpers"].as_object().cloned().unwrap_or_default();
        let helpers = comb.keys().cloned().collect::<Set<_>>();
        if outs.keys().cloned().collect::<Set<_>>()
            != strings(&plan["interface_outputs"])?.into_iter().collect()
        {
            return Err(format!(
                "{c} output expression set does not match interface outputs"
            ));
        }
        let overlap = outs
            .keys()
            .filter(|n| helpers.contains(*n))
            .collect::<Vec<_>>();
        if !overlap.is_empty() {
            return Err(format!(
                "{c} helper/output name overlap: {}",
                repr(&json!(overlap))
            ));
        }
        comb.extend(outs);
        Ok(
            json!({"version":"bio2rtl-neutral-bound-combinational-contract-v1","component_class":c,"selector_sha256":self.key(c)?,"neutral_interface_binding":plan,
            "interface_inputs":strings(&plan["interface_inputs"])?,"interface_outputs":strings(&plan["interface_outputs"])?,"combinational_outputs":comb,"dffs":[],
            "complements":plan.get("complements").cloned().unwrap_or_else(||json!({})),"internal_helpers":helpers,
            "derivation":{"kind":"generic-bound-Boolean-DAG-contract","physical_recipe_used_to_generate_contract":false,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
    pub(super) fn constants(&self) -> Result<Value> {
        let phase = self.phase()?;
        let lp = self.legal_product()?;
        let storage = items(&phase["storage_optimization"]["register_storage"])
            .iter()
            .filter(|r| r["kind"] == "GPIO" && r["storage_kind"] == "CONST")
            .map(|r| Ok((name(&r["register"])?, r)))
            .collect::<Result<Map<_, _>>>()?;
        if !storage.contains_key("G_DATA") && !storage.contains_key("G_DIR") {
            return Err("STATIC_QUIESCENT has no constant GPIO storage".into());
        }
        let mut comb = Map::new();
        let mut outs = Vec::new();
        for io in &self.project()?.io {
            for (prefix, src) in [("gdata", "G_DATA"), ("gdir", "G_DIR")] {
                if let Some(reg) = storage.get(src) {
                    let bit = io.gpio;
                    let v = reg.get("constant_value").map_or(Ok(0), int)? >> bit & 1;
                    let n = format!("{prefix}{bit}");
                    let nb = format!("{n}_n");
                    comb.insert(n.clone(), json!(["CONST", v]));
                    comb.insert(nb.clone(), json!(["CONST", 1 - v]));
                    outs.extend([n, nb]);
                }
            }
        }
        if outs.is_empty() {
            return Err("STATIC_QUIESCENT project declares no GPIO outputs".into());
        }
        Ok(
            json!({"version":"bio2rtl-neutral-static-quiescent-gpio-v1","component_class":"static_quiescent_gpio","selector_sha256":self.key("static_quiescent_gpio")?,
            "interface_inputs":[],"interface_outputs":outs,"combinational_outputs":comb,"dffs":[],"latches":[],"primitives":[],
            "derivation":{"kind":"proof-constant-gpio","proof_model":lp["proof_model"].as_str().unwrap_or("None"),"artificial_clock_created":false,"state_bits":0,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
    fn reset_group(&self, events: &Value) -> Result<String> {
        let iface = self.interface_binding(Binding::Event, true)?;
        if !truthy(&iface) {
            return Err(
                "no neutral event-interface binding available for async reset resolution".into(),
            );
        }
        let want = strings(events)?.into_iter().collect::<Set<_>>();
        let mut matches = Vec::new();
        for row in items(&iface["reset_groups"]) {
            if strings(&row["events"])?.into_iter().collect::<Set<_>>() == want {
                matches.push(name(&row["net"])?.to_owned());
            }
        }
        if matches.len() != 1 {
            return Err(format!(
                "async reset event set {} resolves to {}, expected exactly one physical reset net",
                repr(&json!(want)),
                repr(&json!(matches))
            ));
        }
        Ok(matches.pop().unwrap())
    }
    pub(super) fn direct_component(&self) -> Result<Value> {
        let c = self.read("generated_certificates/direct_state_recurrence.json")?;
        if c["status"] != "PASS" || truthy(&c["counterexamples"]) {
            return Err("direct-state recurrence certificate not PASS".into());
        }
        let p = self.interface_binding(Binding::DirectState, true)?;
        if !truthy(&p) {
            return Err(
                "no neutral direct-state interface binding for current component selector".into(),
            );
        }
        let bits = items(&p["state_bits"]);
        let width = int(&c["width"])?;
        if width <= 0 || bits.len() as i64 != width {
            return Err(format!(
                "direct-state width mismatch proof={width} binding={}",
                bits.len()
            ));
        }
        if c["recurrence"]["phase_edge"] != "advance ? (state + 1) mod 2^width : state" {
            return Err("unsupported direct-state phase recurrence class".into());
        }
        if !truthy(&c["async_reset_events"]) {
            return Err("direct-state generic contract currently requires proof-backed async zero-reset events".into());
        }
        let reset = self.reset_group(&c["async_reset_events"])?;
        let clock = name(&p["clock"])?;
        let mut toggle = p["advance_expression"].clone();
        let mut dffs = Vec::new();
        let mut outs = Vec::new();
        let mut comps = Map::new();
        for (i, b) in bits.iter().enumerate() {
            let q = name(&b["net"])?;
            let qb = name(&b["complement"])?;
            dffs.push(json!({"q":q,"qb":qb,"d_expr":["XOR",["VAR",q],toggle],"clock":clock,"reset":reset,"cell":"DFFR","semantic_state_bit":i,"recurrence_role":"modulo_increment"}));
            toggle = json!(["AND", [toggle, ["VAR", q]]]);
            outs.extend([q, qb]);
            comps.insert(q, qb);
            comps.insert(qb, q);
        }
        let mut ins = strings(&p["advance_inputs"])?;
        ins.extend([clock.to_owned(), reset.clone()]);
        Ok(
            json!({"version":"bio2rtl-neutral-direct-state-contract-v1","component_class":"direct_protocol_state","selector_sha256":self.key("direct_protocol_state")?,
            "neutral_interface_binding":p,"interface_inputs":unique(ins),"interface_outputs":outs,"combinational_outputs":{},"dffs":dffs,"complements":comps,
            "derivation":{"kind":"fresh-proof-event-resettable-modulo-state-recurrence+generic-interface-binding","direct_state_certificate_sha256":self.hash_file("generated_certificates/direct_state_recurrence.json")?,
            "semantic_width":width,"phase_event":c["phase_event"],"async_reset_events":c["async_reset_events"],"resolved_reset_net":reset,"semantic_register_names_used_as_selection_criteria":false,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
    pub(super) fn hold_component(&self) -> Result<Value> {
        let p = self.interface_binding(Binding::LoadHold, true)?;
        if !truthy(&p) {
            return Err("no neutral load/hold-bank binding for current selector".into());
        }
        let clock = name(&p["clock"])?;
        let reset = name(&p["reset"])?;
        let mut ins = Vec::new();
        let mut outs = Vec::new();
        let mut comps = Map::new();
        let mut dffs = Vec::new();
        for bank in items(&p["banks"]) {
            let load = &bank["load_expression"];
            for b in items(&bank["bits"]) {
                let q = name(&b["q"])?;
                let qb = name(&b["qb"])?;
                let data = &b["load_data"];
                dffs.push(json!({"q":q,"qb":qb,"d_expr":["MUX",load,["VAR",q],data],"clock":clock,"reset":reset,"cell":"DFFR","bank_role":bank["role"].as_str().unwrap_or("load_hold")}));
                comps.insert(q, qb);
                comps.insert(qb, q);
                outs.extend([q.to_owned(), qb.to_owned()]);
                let mut nets = Set::new();
                input_names(load, &mut nets);
                input_names(data, &mut nets);
                nets.remove(q);
                ins.extend(nets);
            }
        }
        ins.extend([clock.to_owned(), reset.to_owned()]);
        Ok(
            json!({"version":"bio2rtl-neutral-load-hold-bank-contract-v1","component_class":"selector_snapshot_gpio_payload","selector_sha256":self.key("selector_snapshot_gpio_payload")?,
            "neutral_interface_binding":p,"interface_inputs":unique(ins),"interface_outputs":unique(outs),"combinational_outputs":{},"dffs":dffs,"complements":comps,
            "derivation":{"kind":"generic-synchronous-load-hold-bank-recurrence+content-addressed-interface-binding","bank_count":items(&p["banks"]).len(),"state_bits":dffs.len(),
            "physical_recipe_used_to_generate_contract":false,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
}
