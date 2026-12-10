//! Resolve true/complement net pairs using independently recovered storage and naming plans.
use super::{Context, Pair, Result, Value, banks::naming, int, items, name, truthy};

fn named_bits(v: &Value) -> Result<Vec<Pair>> {
    items(v)
        .iter()
        .enumerate()
        .map(|(i, r)| {
            Ok((
                i as i64,
                name(&r["net"])?.into(),
                name(&r["complement"])?.into(),
            ))
        })
        .collect()
}
pub(super) fn oriented(bits: &[Value]) -> Result<Vec<Pair>> {
    bits.iter()
        .map(|r| {
            let (q, qb) = (name(&r["q"])?.into(), name(&r["qb"])?.into());
            Ok(if r["semantic_on"] == "qb" {
                (int(&r["semantic_bit"])?, qb, q)
            } else {
                (int(&r["semantic_bit"])?, q, qb)
            })
        })
        .collect()
}

impl Context<'_> {
    fn counter(&self, source: &str) -> Result<Vec<Pair>> {
        let proof = self.cert("shared_counter")?;
        if !proof.is_null() && proof["semantic_sources"]["increment_source"] == source {
            let c = self.contract("shared_counter_and_event_latch")?;
            let plan = if truthy(&c) {
                c["neutral_interface_binding"].clone()
            } else {
                self.binding("shared_counter_and_event_latch", "shared_counter")
                    .unwrap_or(Value::Null)
            };
            return named_bits(&plan["counter_bits"]);
        }
        Ok(Vec::new())
    }
    fn direct(&self, source: &str) -> Result<Vec<Pair>> {
        let proof = self.cert("direct_state_recurrence")?;
        if proof["semantic_source"] == source {
            let c = self.contract("direct_protocol_state")?;
            if truthy(&c) {
                return items(&c["dffs"])
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        Ok((
                            r.get("semantic_state_bit").map_or(Ok(i as i64), int)?,
                            name(&r["q"])?.into(),
                            name(&r["qb"])?.into(),
                        ))
                    })
                    .collect();
            }
            let plan = self
                .binding("direct_protocol_state", "direct_state")
                .unwrap_or(Value::Null);
            return named_bits(&plan["state_bits"]);
        }
        Ok(Vec::new())
    }
    fn natural(&self, source: &str) -> Result<Vec<Pair>> {
        let arch = self.optional("architecture_ir_v16_stage3_seedless.json")?;
        let rows = items(&arch["physical_state"])
            .iter()
            .filter(|r| {
                r["semantic_source"] == source
                    && r["proof"] == "phase_ir_natural_storage"
                    && r["clock_domain"] == "EVENT_ONLY"
            })
            .collect::<Vec<_>>();
        let [r] = rows.as_slice() else {
            return Ok(Vec::new());
        };
        let mut bits = items(&r["semantic_bits"])
            .iter()
            .map(int)
            .collect::<Result<Vec<_>>>()?;
        if bits.is_empty() {
            bits = (0..r.get("bits").map_or(Ok(0), int)?).collect();
        }
        let src = source
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>();
        Ok(bits
            .into_iter()
            .map(|b| {
                let q = format!("nat_{src}_b{b}");
                (b, q.clone(), format!("{q}_n"))
            })
            .collect())
    }
    pub(super) fn pairs(&self, source: &str, banks: &Value) -> Result<Vec<Pair>> {
        for resolve in [Self::counter, Self::direct, Self::natural] {
            let mut pairs = resolve(self, source)?;
            if !pairs.is_empty() {
                pairs.sort();
                return Ok(pairs);
            }
        }
        if let Some(b) = items(banks).iter().find(|b| b["semantic_source"] == source) {
            return oriented(&naming(b)?);
        }
        Ok(Vec::new())
    }
    pub(super) fn latch(&self, source: Option<&str>) -> Result<Option<(String, String, String)>> {
        let arch = self.read("architecture_ir_v16_stage3_seedless.json")?;
        let mut rows = Vec::new();
        for r in items(&arch["non_dff_state"]) {
            if r.get("bits").map_or(Ok(0), int)? == 1
                && source.is_none_or(|n| r["semantic_source"] == n)
            {
                rows.push(r);
            }
        }
        let [r] = rows.as_slice() else {
            return Ok(None);
        };
        let src = r["semantic_source"].as_str().unwrap_or("").trim();
        if src.is_empty() {
            return Ok(None);
        }
        let mut q = String::new();
        let mut sep = false;
        for c in src.chars() {
            if c.is_ascii_alphanumeric() || c == '_' {
                if sep {
                    q.push('_');
                    sep = false;
                }
                q.push(c.to_ascii_lowercase());
            } else {
                sep = true;
            }
        }
        let q = q.trim_matches('_');
        let q = if q.is_empty() { "state_latch" } else { q };
        Ok(Some((src.into(), q.into(), format!("{q}_n"))))
    }
}
