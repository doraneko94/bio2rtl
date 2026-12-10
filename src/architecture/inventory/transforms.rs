//! Apply only those storage substitutions for which a matching certificate is present.
use super::super::certificates::{self, Catalog};
use super::{Inventory, Map, Result, Set, Value, int, items, name, truthy};
use regex::Regex;
use serde_json::json;
fn references<'a>(v: &'a Value, out: &mut indexmap::IndexSet<&'a str>) {
    match v {
        Value::String(s) => {
            out.insert(s);
        }
        Value::Array(a) => a.iter().for_each(|v| references(v, out)),
        Value::Object(m) => m.values().for_each(|v| references(v, out)),
        _ => (),
    }
}
impl Inventory {
    fn relations(&mut self, rel: &Value, store: &Map<&str, &Value>) -> Result<()> {
        let transform = "storage_relations";
        if rel.is_null() {
            self.skip(transform, "certificate not present");
            return Ok(());
        }
        if let Some((target, source)) = certificates::nonzero(rel)?
            && store.contains_key(target.as_str())
        {
            self.eliminated.insert(target.clone());
            self.derived
                .push(json!({"target":target,"formula":format!("{source}!=0"),"proof":transform}));
        }
        let mirrors = &rel["gpio_mirror_fusion"];
        if mirrors["status"] == "PASS" && !truthy(&mirrors["counterexamples"]) {
            let pattern = Regex::new(
                r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*~?[A-Za-z_][A-Za-z0-9_]*(?:\[\d+:\d+\])?\s*$",
            )
            .unwrap();
            for line in items(&mirrors["relations"]) {
                let line = name(line)?;
                if let Some(m) = pattern.captures(line)
                    && store.contains_key(&m[1])
                {
                    self.eliminated.insert(m[1].into());
                    self.derived.push(json!({"target":&m[1],"formula":line.split_once('=').unwrap().1.trim(),"proof":transform}));
                }
            }
        }
        self.applied(transform, json!({"eliminated":self.eliminated}));
        Ok(())
    }
    fn canonical(&mut self, cert: &Value, store: &Map<&str, &Value>) {
        let t = "canonical_elimination";
        let r = &cert["result"];
        if cert.is_null() {
            self.skip(t, "certificate not present");
        } else if let Some(id) = r["register"].as_str().filter(|id| store.contains_key(*id))
            && r["classification"] == "PASS_CANONICAL_ELIMINATION"
        {
            self.eliminated.insert(id.into());
            self.derived
                .push(json!({"target":id,"formula":r["formula_text"],"proof":t}));
            self.applied(t, json!({"target":id}));
        } else {
            self.skip(t, "certificate target not applicable");
        }
    }
    fn snapshot(&mut self, ob: &Value, snap: &Value, store: &Map<&str, &Value>) -> Result<()> {
        let t = "observation_snapshot";
        if ob.is_null() || !truthy(&snap["coverage_ok"]) || truthy(&snap["violations"]) {
            self.skip(t, "complete observation/snapshot proof not present");
            return Ok(());
        }
        let candidate = &snap["observation_register"];
        let rows: Vec<_> = items(&ob["results"])
            .iter()
            .filter(|x| {
                x["classification"] == "PASS_OBSERVATION_LOCAL_BIT_ELIMINATION"
                    && x["register"] == *candidate
            })
            .collect();
        let Some(reg) = candidate
            .as_str()
            .filter(|id| store.contains_key(*id) && !rows.is_empty())
        else {
            self.skip(
                t,
                "certificate-selected observation-local target not present",
            );
            return Ok(());
        };
        let desc = store[reg];
        let bits = if let Some(bits) = desc.get("stored_bits") {
            crate::semantic_json::ints(bits)?
        } else {
            (0..desc["storage_bits"].as_i64().unwrap_or(0)).collect()
        };
        let eliminated = rows
            .iter()
            .map(|r| int(&r["semantic_bit"]))
            .collect::<Result<Set<_>>>()?;
        let keep = bits
            .into_iter()
            .filter(|b| !eliminated.contains(b))
            .collect::<Set<_>>();
        if keep.is_empty() {
            self.skip(t, "no residual observable bits");
            return Ok(());
        }
        self.eliminated.insert(reg.into());
        for r in rows {
            self.derived.push(json!({"target":format!("{reg}[{}]",int(&r["semantic_bit"])?),"formula":r["formula_text"],"proof":"observation_local_bit_elimination"}));
        }
        if let Some(s) = snap["selector_register"].as_str().filter(|s| !s.is_empty()) {
            self.selectors.insert(s.into());
        }
        self.add(t,keep.len() as i64,json!({"clock_domain":"PHEVT_RISE","semantic_source":reg,"semantic_bits":keep,"selector_context":self.selectors,"proof":t}));
        self.applied(t, json!({"source":reg,"bits":keep}));
        Ok(())
    }
    fn shared(&mut self, c: &Value, store: &Map<&str, &Value>) -> Result<()> {
        let t = "shared_counter";
        let bits = &c["representation"]["bits"];
        if truthy(&c["counterexamples"]) || !truthy(bits) {
            self.skip(t, "proof not present/applicable");
            return Ok(());
        }
        let mut refs = indexmap::IndexSet::new();
        references(&c["semantic_sources"], &mut refs);
        let sources: Vec<_> = refs.into_iter().filter(|r| store.contains_key(r)).collect();
        if sources.len() < 2
            || !sources.iter().all(|r| {
                store[r]["recurrence_classes"]["COUNT"]
                    .as_i64()
                    .unwrap_or(0)
                    > 0
            })
        {
            self.skip(t, "certificate sources not applicable");
            return Ok(());
        }
        self.eliminated
            .extend(sources.iter().map(|r| (*r).to_string()));
        self.add(t,int(bits)?,json!({"clock_domain":"PHEVT_RISE","semantic_sources":sources,"representation":c["representation"],"proof":t}));
        self.applied(t, json!({"sources":sources,"bits":bits}));
        Ok(())
    }
    fn shift(&mut self, c: &Value, store: &Map<&str, &Value>) -> Result<()> {
        let t = "shift_quotient";
        if !truthy(&c["shift_quotient_well_defined"])
            || !truthy(&c["partition_counter_context_independent"])
        {
            self.skip(t, "proof not present/applicable");
            return Ok(());
        }
        let Some(r) = c["shift_register"].as_str().filter(|r| {
            store
                .get(*r)
                .is_some_and(|s| s["recurrence_classes"]["SHIFT"].as_i64().unwrap_or(0) > 0)
        }) else {
            self.skip(t, "certificate source not applicable");
            return Ok(());
        };
        let n = int(&c["quotient_state_count"])?;
        let bits = i64::from((n - 1).unsigned_abs().checked_ilog2().map_or(1, |n| n + 1));
        self.eliminated.insert(r.into());
        self.add("shift_observation_quotient",bits,json!({"clock_domain":"GATED_PHEVT_RISE","semantic_source":r,"quotient_states":n,"proof":t}));
        self.applied(t, json!({"source":r,"bits":bits,"states":n}));
        Ok(())
    }
    fn latch(&mut self, candidates: &[String]) {
        let t = "event_latch";
        let latches = candidates
            .iter()
            .filter(|r| !self.eliminated.contains(*r))
            .cloned()
            .collect::<Vec<_>>();
        for r in &latches {
            self.eliminated.insert(r.clone());
            self.non_dff.push(json!({"role":"event_set_reset_latch","bits":1,"semantic_source":r,"implementation_class":"cross_coupled_latch_candidate","proof":"phase_ir_event_update_structure"}));
        }
        if latches.is_empty() {
            self.skip(t, "no structural candidates");
        } else {
            self.applied(t, json!({"sources":latches}));
        }
    }
    fn output_enable(&mut self, c: &Value, store: &Map<&str, &Value>) {
        let t = "oe_recurrence";
        if truthy(&c["counterexamples"]) || c["checks"].as_i64().unwrap_or(0) <= 0 {
            self.skip(t, "proof not present/applicable");
            return;
        }
        let src = &c["oe_semantic_source"];
        if let (Some(reg), Some(bit)) = (src["register"].as_str(), src["bit"].as_i64())
            && store
                .get(reg)
                .is_some_and(|s| items(&s["stored_bits"]).contains(&json!(bit)))
        {
            self.excluded_gpio.insert((reg.into(), bit));
            let source = json!({"register":reg,"bit":bit});
            self.add("open_drain_oe",1,json!({"clock_domain":"PHEVT_FALL/event-clear","semantic_source":source,"recurrence":c["natural_recurrence"],"proof":t}));
            self.applied(t, json!({"source":source}));
        } else {
            self.skip(t, "certificate source not applicable");
        }
    }
    fn control(&mut self, c: &Value, store: &Map<&str, &Value>) -> Result<()> {
        let t = "control_factorization";
        if ![
            "collision_phase_ok",
            "fall_preserves_rise_code",
            "rise_preserves_fall_code",
        ]
        .iter()
        .all(|k| truthy(&c[k]))
        {
            self.skip(t, "proof not present/applicable");
            return Ok(());
        }
        let support = items(&c["control_registers"])
            .iter()
            .map(name)
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .filter(|r| store.contains_key(*r) && !self.eliminated.contains(*r))
            .collect::<Vec<_>>();
        if support.is_empty() {
            self.skip(t, "proven support already transformed/not applicable");
            return Ok(());
        }
        self.eliminated
            .extend(support.iter().map(|r| (*r).to_string()));
        for (role, key, clock) in [
            ("control_rise_bank", "rise_clocked_bits", "PHEVT_RISE"),
            ("control_fall_bank", "fall_clocked_bits", "PHEVT_FALL"),
        ] {
            self.add(
                role,
                int(&c[key])?,
                json!({"clock_domain":clock,"semantic_support":support,"proof":t}),
            );
        }
        self.applied(t, json!({"sources":support,"bits":c["total_ff_bits"]}));
        Ok(())
    }
    pub(super) fn transform(
        &mut self,
        catalog: &Catalog,
        store: &Map<&str, &Value>,
        latches: &[String],
    ) -> Result<()> {
        let get = |k: &str| catalog.found.get(k).unwrap_or(&Value::Null);
        self.relations(get("storage_relations"), store)?;
        self.canonical(get("canonical_elimination"), store);
        self.snapshot(
            get("observation_local_bit_elimination"),
            get("observation_snapshot"),
            store,
        )?;
        self.shared(get("shared_counter"), store)?;
        self.shift(get("shift_quotient"), store)?;
        self.latch(latches);
        self.output_enable(get("oe_recurrence"), store);
        self.control(get("control_factorization"), store)
    }
}
