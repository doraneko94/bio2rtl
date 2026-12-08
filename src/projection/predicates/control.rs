//! Map control-register comparisons and observed shift bits onto their proven state encodings.
use super::{Context, Result, Value, int, items, minimize, name, states, truthy};
use crate::semantic_json::{ints, names};
use std::collections::BTreeMap as Map;

impl Context<'_> {
    pub(super) fn shift_predicate(&self, id: &str) -> Result<Option<Value>> {
        let c = self.cert("shift_quotient")?;
        let preds = items(&c["observation_predicates"]);
        let Some(index) = preds.iter().position(|p| p == id) else {
            return Ok(None);
        };
        if c["status"] != "PASS" {
            return Ok(None);
        }
        let plan = self.binding("shift_observation_quotient", "shift")?;
        if !truthy(&plan) {
            return Ok(None);
        }
        let n = int(&c["quotient_state_count"])?;
        let enc = ints(&plan["encoding"])?;
        let mut check = enc.clone();
        check.sort();
        if check.into_iter().ne(0..n) {
            return Err("invalid shift encoding".into());
        }
        let vars = items(&plan["state_bits"])
            .iter()
            .map(|p| name(&p["net"]).map(str::to_string))
            .collect::<Result<Vec<_>>>()?;
        let classes = items(&c["quotient_classes"])
            .iter()
            .map(|r| Ok((int(&r["state"])?, &r["observation_vector"])))
            .collect::<Result<Map<_, _>>>()?;
        let mut ones = Vec::new();
        for (st, code) in enc.into_iter().enumerate() {
            let v = classes.get(&(st as i64)).ok_or("missing quotient state")?;
            if int(&v[index])? != 0 {
                ones.push(bits(code, vars.len()))
            }
        }
        minimize(vars, ones, Vec::new()).map(Some)
    }

    pub(super) fn control_eq(&self, source: &str, value: i64) -> Result<Option<Value>> {
        let ctrl = self.cert("control_factorization")?;
        let Some(bi) = items(&ctrl["control_registers"])
            .iter()
            .position(|n| n == source)
        else {
            return Ok(None);
        };
        let c = self.contract("phase_factorized_control")?;
        let (plan, bind) = if !c.is_null() {
            let p = &c["control_encoding_plan"];
            (
                if truthy(p) {
                    p.clone()
                } else {
                    c["derivation"]["control_encoding_plan"].clone()
                },
                c["neutral_interface_binding"].clone(),
            )
        } else {
            let Ok(p) = crate::recipe_keys::encoding_plan(self.root) else {
                return Ok(None);
            };
            let Ok(b) = self.control_binding() else {
                return Ok(None);
            };
            (p, b)
        };
        if !truthy(&plan) || !truthy(&bind) {
            return Ok(None);
        }
        let q = |bank: &str| -> Result<Vec<String>> {
            bind["banks"][bank]
                .get("q")
                .map_or_else(|| Ok(Vec::new()), names)
        };
        let rise = q("rise")?;
        let mut vars = rise.clone();
        vars.extend(q("fall")?);
        if vars.is_empty() {
            return Ok(None);
        }
        let codes = control_codes(&ctrl, &plan)?;
        let mut seen = Map::new();
        for r in items(&ctrl["state_rows"]) {
            let &(rc, fc) = codes
                .get(&int(&r["state"])?)
                .ok_or("missing control state code")?;
            let mut key = bits(rc, rise.len());
            key.extend(bits(fc, vars.len() - rise.len()));
            let got = int(&r["pattern"][bi])? == value;
            if seen.insert(key, got).is_some_and(|v| v != got) {
                return Ok(None);
            }
        }
        let dcs = states(vars.len())?
            .filter(|row| !seen.contains_key(row))
            .collect();
        let ones = seen
            .into_iter()
            .filter_map(|(k, v)| v.then_some(k))
            .collect();
        minimize(vars, ones, dcs).map(Some)
    }

    pub(in crate::projection) fn control_binding(&self) -> Result<Value> {
        let wanted = crate::recipe_keys::control_selector(self.root)?;
        self.cached_plan(
            "neutral_interface_binding_cache",
            &[
                ("kind", &Value::from("phase_factorized_control")),
                ("semantic_selector", &Value::from(wanted)),
            ],
        )
    }
}
pub(in crate::projection) fn bits(code: i64, width: usize) -> Vec<u8> {
    (0..width)
        .map(|i| ((code.checked_shr(i as u32).unwrap_or(0)) & 1) as u8)
        .collect()
}
pub(crate) fn control_codes(ctrl: &Value, plan: &Value) -> Result<Map<i64, (i64, i64)>> {
    let mapping = |bank: &str| -> Result<Map<i64, i64>> {
        let mut m = Map::new();
        let codes = ints(&plan[format!("{bank}_component_codes")])?;
        for (i, group) in items(&ctrl[format!("{bank}_components")])
            .iter()
            .enumerate()
        {
            for s in ints(group)? {
                m.insert(
                    s,
                    *codes
                        .get(i)
                        .ok_or("control encoding lacks component code")?,
                );
            }
        }
        Ok(m)
    };
    let rise = mapping("rise")?;
    let fall = mapping("fall")?;
    items(&ctrl["state_rows"])
        .iter()
        .map(|r| {
            let s = int(&r["state"])?;
            Ok((
                s,
                (
                    *rise.get(&s).ok_or("missing rise component")?,
                    *fall.get(&s).ok_or("missing fall component")?,
                ),
            ))
        })
        .collect()
}
