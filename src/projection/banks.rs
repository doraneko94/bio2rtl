//! Derive physical bit polarity, load data, and enable expressions for synchronous storage.
use super::{Context, Result, Value, int, items, name, neg, sha256, truthy, var};
use serde_json::json;

fn bits(bank: &Value, default: i64) -> Result<Vec<i64>> {
    match bank.get("semantic_bits") {
        Some(v) => crate::semantic_json::ints(v),
        None => Ok((0..bank.get("width").map_or(Ok(default), int)?).collect()),
    }
}
pub(super) fn naming(bank: &Value) -> Result<Vec<Value>> {
    let role = name(&bank["role"])?;
    let source = name(&bank["semantic_source"])?;
    let invert = truthy(&bank["data_semantics"]["invert"]);
    let stem = match (role, source, invert) {
        ("selector_context", _, _) => "p12".into(),
        ("observation_snapshot", _, _) => "snap".into(),
        ("gpio_payload", "G_DATA", _) => "gdata".into(),
        ("gpio_payload", "G_DIR", true) => "gdirp".into(),
        ("gpio_payload", "G_DIR", false) => "gdir".into(),
        _ => format!("{role}_{source}").to_lowercase().replace('-', "_"),
    };
    let mut rows = Vec::new();
    for (i, bit) in bits(bank, 0)?.into_iter().enumerate() {
        let q = if matches!(stem.as_str(), "snap" | "gdata" | "gdirp") {
            format!("{stem}{i}")
        } else {
            format!("{stem}_{i}")
        };
        let qb = if role == "gpio_payload" && source == "G_DIR" && invert {
            format!("gdir{i}")
        } else {
            format!("{q}_n")
        };
        rows.push(json!({"semantic_bit":bit,"q":q,"qb":qb,"semantic_on":if invert{"qb"}else{"q"}}));
    }
    Ok(rows)
}
impl Context<'_> {
    pub(super) fn load_data(&self, bank: &Value) -> Result<Vec<Value>> {
        let d = &bank["data_semantics"];
        match d["kind"].as_str() {
            Some("serial_capture_lsb_first_2bit") => {
                let fallback = d.get("width").map_or(Ok(0), int)?;
                let bits = bits(bank, fallback)?;
                if (if bits.is_empty() {
                    fallback
                } else {
                    bits.len() as i64
                }) != 2
                {
                    return Err("serial_capture_lsb_first_2bit requires width=2".into());
                }
                Ok(vec![
                    var(&self.external(int(&d["sampled_input_bit"])?)?),
                    var(&self.bit_net(name(&d["shift_source"])?, int(&d["shift_bit"])?)?),
                ])
            }
            Some("external_input_slice") => (int(&d["lo"])?..=int(&d["hi"])?)
                .map(|b| {
                    let v = var(&self.external(b)?);
                    Ok(if truthy(&d["invert"]) { neg(v) } else { v })
                })
                .collect(),
            _ => Err(format!(
                "unsupported semantic load-data source {}",
                crate::semantic_literal::repr(d)
            )),
        }
    }
    pub(super) fn load_hold(&self) -> Result<Value> {
        let cert = self.cert("load_hold_semantic_recurrence")?;
        if cert["status"] != "PASS" {
            return Ok(Value::Null);
        }
        let cfg = self.project()?;
        let clock = crate::interface::input_net(cfg, &cfg.clock_source);
        let mut rows = Vec::new();
        for bank in items(&cert["banks"]) {
            let source = name(&bank["semantic_source"])?;
            let role = name(&bank["role"])?;
            let mut names = naming(bank)?;
            let data = self.load_data(bank)?;
            if data.len() != names.len() {
                return Err(format!("bank width/data mismatch {source}"));
            }
            for (n, x) in names.iter_mut().zip(data) {
                n["load_data"] = x;
            }
            let pred = &bank["load_semantics"]["minimal_load_predicate"];
            let load = self.predicate(pred, &cert["banks"], false)?;
            let arch_role = match (role, source) {
                ("gpio_payload", "G_DIR") => "gpio_direction_payload",
                ("gpio_payload", _) => "gpio_data_payload",
                _ => role,
            };
            let mapped = match source {
                "G_DATA" => "payload_data",
                "G_DIR" => "payload_direction_complement",
                "selector_context" | "observation_snapshot" => source,
                _ => role,
            };
            rows.push(json!({"role":mapped,"architecture_role":arch_role,"semantic_source":source,"load_expression":load,"semantic_load_predicate":pred,"bits":names}));
        }
        let hash = sha256(
            &self
                .root
                .join("build/generated_certificates/load_hold_semantic_recurrence.json"),
        )
        .map_err(|e| e.to_string())?;
        Ok(
            json!({"version":"bio2rtl-auto-load-hold-bank-plan-v1","clock":clock,"reset":"reset","banks":rows,
            "resolved_from":"semantic_load_hold_recurrence+generic_semantic_projection+project_toml","semantic_authority_sha256":hash,"interface_binding_cache_used":false}),
        )
    }
}
