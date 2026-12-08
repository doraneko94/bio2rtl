use super::*;
impl Context<'_> {
    pub(super) fn hold_plan(&self) -> Result<Value> {
        let key = &self.keys()?["selector_snapshot_gpio_payload"];
        if let Ok(mut p) = self.load_hold()
            && !p.is_null()
        {
            p["component_selector"] = key.clone();
            return Ok(p);
        }
        let mut p = self.cached_plan(
            "neutral_load_hold_bank_binding_cache",
            &[("component_selector", key)],
        )?;
        if !p.is_null() {
            p["resolved_from"] = json!("neutral_load_hold_bank_binding_cache");
            p["component_selector"] = key.clone();
        }
        Ok(p)
    }
    pub(in crate::projection) fn bank_shapes(&self) -> Result<Value> {
        let arch = self.read("architecture_ir_v16_stage3_seedless.json")?;
        let cert = self.cert("direct_state_recurrence")?;
        let direct = (cert["status"] == "PASS").then_some(&cert["semantic_source"]);
        let mut banks = Vec::new();
        for x in items(&arch["physical_state"]) {
            if !x["semantic_source"].is_null() && Some(&x["semantic_source"]) == direct {
                continue;
            }
            if !matches!(
                x["proof"].as_str(),
                Some("phase_ir_natural_storage" | "observation_snapshot")
            ) {
                continue;
            }
            let width = x
                .get("realization_dff_bits")
                .or_else(|| x.get("bits"))
                .map_or(Ok(0), int)?;
            if width <= 0 {
                continue;
            }
            let bits = if x["semantic_bits"].is_null() {
                (0..width).collect()
            } else {
                crate::semantic_json::ints(&x["semantic_bits"])?
            };
            let role = name(&x["role"])?;
            if bits.len() as i64 != width {
                return Err(format!(
                    "load/hold candidate {role} semantic_bits width mismatch"
                ));
            }
            banks.push(json!({"architecture_role":role,"semantic_source":x["semantic_source"].as_str().unwrap_or("None"),"semantic_bits":bits,"width":width,
                "clock_domain":x["clock_domain"].as_str().unwrap_or(""),"proof":x["proof"]}));
        }
        Ok(
            json!({"version":"bio2rtl-load-hold-bank-shape-discovery-v1","status":"PASS","banks":banks,"source":"architecture recovery + proof kind; no interface binding cache"}),
        )
    }
}
