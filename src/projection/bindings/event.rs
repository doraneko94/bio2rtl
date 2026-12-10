use super::*;
impl Context<'_> {
    pub(super) fn event_plan(&self) -> Result<Value> {
        let phase = self.phase()?;
        let key = json!(recipe_keys::event_selector(phase)?);
        let mut plan = self.cached_plan(
            "neutral_event_interface_binding_cache",
            &[("semantic_selector", &key)],
        )?;
        if !plan.is_null() {
            plan["resolved_from"] = json!("neutral_event_interface_binding_cache");
            plan["semantic_selector"] = key;
            return Ok(plan);
        }
        let det = items(&phase["scheduler_detectors"]);
        if det.is_empty()
            || det.iter().any(|d| {
                !matches!(
                    d["kind"].as_str(),
                    Some("QUALIFIED_INPUT_EDGE" | "POLLING_PHASE_COMPLETION")
                )
            })
        {
            return Ok(Value::Null);
        }
        let mut clock_complements = Map::new();
        let mut outputs = Map::new();
        for d in det {
            let event = name(&d["event_id"])?;
            outputs.insert(event, format!("evt_{}", event.to_lowercase()));
            if d["kind"] == "POLLING_PHASE_COMPLETION"
                && d["edge"]
                    .as_str()
                    .is_some_and(|e| e.eq_ignore_ascii_case("FALL"))
            {
                let bit = int(&d["input_bit"])?;
                if let Ok(n) = self.external(bit) {
                    clock_complements.insert(bit.to_string(), format!("{n}_n"));
                }
            }
        }
        self.project()?;
        Ok(
            json!({"version":"bio2rtl-event-interface-binding-generic-v2","event_nets":outputs,"qualified_edge_delay":{"primitive_kind":"delay_element","implementation_class":"DEL4","stages":1},
            "input_complements":{},"clock_complements":clock_complements,"clock_inverter":{"primitive_kind":"clock_inverter","implementation_class":"X4"},"reset_groups":[],
            "resolved_from":"semantic_scheduler_descriptor_generic_fallback","semantic_selector":key,"generic_cache_miss":true}),
        )
    }
    fn count_zero(&self) -> Result<Value> {
        let oe = self.read("generated_certificates/oe_recurrence.json")?;
        let idx = self.read("generated_certificates/shared_counter_index_projection.json")?;
        let src = name(&oe["decrement_count_source"])?;
        if idx["status"] != "PASS" || idx["semantic_count_source"] != src {
            return Err(
                "shared-counter index projection does not cover OE decrement source".into(),
            );
        }
        let phases = roles::source_phases(self, name(&oe["fall_event"])?)?;
        if phases.len() != 1 {
            return Err("OE fall source phase is not unique".into());
        }
        let phase = phases.first().unwrap();
        let offset = int(&idx["relations_by_phase"][phase]["offset_mod"])?;
        let modulus = int(&idx["modulus"])?;
        if modulus <= 0 {
            return Err("invalid count modulus".into());
        }
        let physical_zero = (-i128::from(offset)).rem_euclid(i128::from(modulus)) as i64;
        let incr =
            name(&idx["proof_anchor"]["shared_counter_semantic_sources"]["increment_source"])?;
        let mut pairs = self.pairs(incr, &Value::Null)?;
        pairs.sort();
        if pairs.is_empty() {
            return Err("physical shared-counter bits unavailable".into());
        }
        let terms = pairs
            .into_iter()
            .map(|(bit, q, qb)| {
                Ok(json!([
                    "VAR",
                    if physical_zero
                        .checked_shr(u32::try_from(bit).map_err(|_| "negative counter bit")?)
                        .unwrap_or(0)
                        & 1
                        == 1
                    {
                        q
                    } else {
                        qb
                    }
                ]))
            })
            .collect::<Result<Vec<_>>>()?;
        let expr = if terms.len() == 1 {
            terms[0].clone()
        } else {
            json!(["AND", terms])
        };
        Ok(
            json!({"expression":expr,"polarity":"direct","semantic_source":src,"source_phase":phase,"physical_value":physical_zero}),
        )
    }
    pub(super) fn oe_plan(&self) -> Result<Value> {
        let kind = json!("open_drain_oe_recurrence");
        let key = &self.keys()?["open_drain_oe_recurrence"];
        let mut base = self.cached_plan(
            "neutral_interface_binding_cache",
            &[("kind", &kind), ("component_selector", key)],
        )?;
        if !base.is_null() {
            base["component_selector"] = key.clone();
            base["resolved_from"] = json!("neutral_interface_binding_cache");
            if let Ok(expr) = self.count_zero() {
                base["count_zero"] = expr;
                base["resolved_from"] = json!(
                    "state/clock naming plan + proof-derived shared-counter count-zero projection"
                );
            }
        }
        Ok(base)
    }
}
