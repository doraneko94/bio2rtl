//! Lower recurrence tables that use the rising and falling control banks as inputs.
use super::super::var;
use super::*;
pub(super) struct Bank {
    pub q: Vec<String>,
    pub qb: Vec<String>,
}
pub(super) struct Banks {
    pub rise: Bank,
    pub fall: Bank,
}
impl Banks {
    pub fn read(iface: &Value) -> Result<Self> {
        let bank = |k: &str| -> Result<Bank> {
            let b = &iface["banks"][k];
            Ok(Bank {
                q: strings(&b["q"])?,
                qb: strings(&b["qb"])?,
            })
        };
        Ok(Self {
            rise: bank("rise")?,
            fall: bank("fall")?,
        })
    }
    pub fn all_q(&self) -> Vec<String> {
        [self.rise.q.as_slice(), self.fall.q.as_slice()].concat()
    }
    pub fn interface(&self) -> Vec<String> {
        [
            self.rise.q.as_slice(),
            self.rise.qb.as_slice(),
            self.fall.q.as_slice(),
            self.fall.qb.as_slice(),
        ]
        .concat()
    }
    pub fn complements(&self) -> Map<String, String> {
        [&self.rise, &self.fall]
            .into_iter()
            .flat_map(|bank| bank.q.iter().cloned().zip(bank.qb.iter().cloned()))
            .collect()
    }
    pub fn row(&self, (r, f): (i64, i64)) -> Vec<u8> {
        let mut v = predicates::bits(r, self.rise.q.len());
        v.extend(predicates::bits(f, self.fall.q.len()));
        v
    }
}
pub(super) fn net_expr(p: &Value, expression: &str, net: &str) -> Result<Value> {
    p.get(expression)
        .cloned()
        .map_or_else(|| name(&p[net]).map(var), Ok)
}
pub(super) fn net_names(e: &Value) -> Set<String> {
    let mut inputs = Set::new();
    input_names(e, &mut inputs);
    inputs
}
pub(super) fn replace_nets(
    e: &Value,
    complements: &Map<String, String>,
    replace: Option<(&str, &Value)>,
) -> Value {
    if e[0] == "NOT"
        && e[1][0] == "VAR"
        && let Some(n) = e[1][1].as_str().and_then(|k| complements.get(k))
    {
        return var(n);
    }
    if e[0] == "VAR"
        && let Some((k, v)) = replace
        && e[1] == k
    {
        return v.clone();
    }
    if let Some(v) = e.as_array() {
        Value::Array(
            v.iter()
                .map(|x| replace_nets(x, complements, replace))
                .collect(),
        )
    } else {
        e.clone()
    }
}
pub(super) fn require_plan(p: &Value) -> Result<()> {
    if truthy(p) {
        Ok(())
    } else {
        Err("no physical control encoding plan supplied by mapper".into())
    }
}
impl Context<'_> {
    pub(super) fn oe_contract(&self, plan: &Value) -> Result<Value> {
        let oe = self.read("generated_certificates/oe_recurrence.json")?;
        let ctrl = self.read("generated_certificates/control_factorization.json")?;
        require_plan(plan)?;
        if oe["status"] != "PASS" || truthy(&oe["counterexamples"]) {
            return Err("OE recurrence certificate not PASS".into());
        }
        let cif = self.interface_binding(Binding::Control, true)?;
        let oif = self.interface_binding(Binding::OutputEnable, true)?;
        if !truthy(&cif) || !truthy(&oif) {
            return Err("no neutral OE/control interface binding for current selectors".into());
        }
        let banks = Banks::read(&cif)?;
        let codes = predicates::control_codes(&ctrl, plan)?;
        let oq = name(&oif["state"]["q"])?;
        let qb = name(&oif["state"]["qb"])?;
        let data = name(&oif["data_predicate"]["net"])?;
        let count_expr = oif["count_zero"].get("expression").filter(|x| !x.is_null());
        let count = if count_expr.is_some() {
            "__bio2rtl_count_zero__"
        } else {
            name(&oif["count_zero"]["net"])?
        };
        let mut vars = banks.all_q();
        vars.extend([oq.into(), count.into(), data.into()]);
        let polarity = |row: &Value, k: &str| -> Result<u8> {
            let bit = int(&row[k])?;
            let direct = oif[k]["polarity"].as_str().unwrap_or("direct") == "direct";
            u8::try_from(if direct { bit } else { 1 - bit })
                .map_err(|_| "invalid OE truth bit".into())
        };
        let mut specified = Map::new();
        let table = oe["truth_table_by_control_state"]
            .as_object()
            .ok_or("missing OE truth table")?;
        for (st, entries) in table {
            let code = codes
                .get(&st.parse().map_err(|_| "invalid control state")?)
                .ok_or("unknown OE control state")?;
            for e in items(entries) {
                let mut row = banks.row(*code);
                row.extend([
                    int(&e["oe"])? as u8,
                    polarity(e, "count_zero")?,
                    polarity(e, "data_predicate")?,
                ]);
                let y = int(&e["next_oe"])?;
                if let Some(old) = specified.insert(row.clone(), y)
                    && old != y
                {
                    let detail = row.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
                    return Err(format!(
                        "conflicting OE truth rows ({detail}): {old} vs {y}"
                    ));
                }
            }
        }
        let dc = predicates::states(vars.len())?
            .filter(|r| !specified.contains_key(r))
            .collect::<Vec<_>>();
        let n_dc = dc.len();
        let ones = specified
            .iter()
            .filter(|(_, v)| **v != 0)
            .map(|(k, _)| k.clone())
            .collect();
        let mut complement = banks.complements();
        complement.insert(oq.into(), qb.into());
        let expr = replace_nets(
            &predicates::minimize(vars, ones, dc)?,
            &complement,
            count_expr.map(|e| (count, e)),
        );
        let mut inputs = banks.interface();
        inputs.push(oq.into());
        inputs.extend(count_expr.map_or_else(|| Set::from([count.into()]), net_names));
        let clock = name(&oif["clock"])?;
        let reset = name(&oif["reset"])?;
        inputs.extend([reset.into(), clock.into(), data.into()]);
        let out = oif["next_comb_output"]
            .as_str()
            .map_or_else(|| format!("{oq}_d"), str::to_owned);
        let comp = "open_drain_oe_recurrence";
        Ok(
            json!({"version":"bio2rtl-neutral-boolean-sequential-contract-v3-generic-oe","component_class":comp,"selector_sha256":self.key(comp)?,"neutral_interface_binding":oif,
        "interface_inputs":unique(inputs),"interface_outputs":[oq],"combinational_outputs":{out:&expr},"dffs":[{"q":oq,"qb":qb,"d_expr":expr,"clock":clock,"reset":reset,"cell":"DFFR"}],
        "derivation":{"kind":"fresh-proof-truth-table-minimization+generic-interface-binding","oe_certificate_sha256":self.hash_file("generated_certificates/oe_recurrence.json")?,
        "control_certificate_sha256":self.hash_file("generated_certificates/control_factorization.json")?,"control_encoding_plan":plan,"specified_truth_rows":specified.len(),"dontcare_rows":n_dc,
        "semantic_register_names_used_as_selection_criteria":false,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
}
