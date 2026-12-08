//! Encode the serial shift quotient, its logical reset state, and every observed predicate.
use super::super::{neg, var};
use super::*;
use crate::semantic_json::ints;
impl Context<'_> {
    pub(super) fn shift_contract(&self) -> Result<Value> {
        let cert = self.read("generated_certificates/shift_quotient.json")?;
        if cert["status"] != "PASS" {
            return Err("shift quotient certificate not PASS".into());
        }
        let plan = self.interface_binding(Binding::Shift, true)?;
        if !truthy(&plan) {
            return Err(
                "no neutral shift-interface/encoding binding for current quotient shape".into(),
            );
        }
        let count = int(&cert["quotient_state_count"])?;
        let encoding = ints(&plan["encoding"])?;
        let mut codes = encoding.clone();
        codes.sort();
        if codes.into_iter().ne(0..count) {
            return Err("shift encoding is not a permutation of quotient codes".into());
        }
        let n = usize::try_from(count).map_err(|_| "negative quotient size")?;
        if !n.is_power_of_two() {
            return Err(
                "current exact shift lowering requires power-of-two quotient state count".into(),
            );
        }
        let width = n.ilog2() as usize;
        let bits = items(&plan["state_bits"]);
        if bits.len() != width {
            return Err("shift state-bit binding width mismatch".into());
        }
        let read_code = |v: &Value| -> Result<i64> {
            let state = usize::try_from(int(v)?).map_err(|_| "negative quotient state")?;
            encoding
                .get(state)
                .copied()
                .ok_or_else(|| "unknown quotient state".into())
        };
        let q = bits
            .iter()
            .map(|b| Ok(name(&b["net"])?.to_owned()))
            .collect::<Result<Vec<_>>>()?;
        let serial = name(&plan["serial_input"]["net"])?;
        let serial_n = plan["serial_input"]["complement"].as_str().unwrap_or("");
        let reset_state = &plan["reset_quotient_state"];
        let reset_code = read_code(reset_state)?;
        let reset = name(&plan["reset"])?;
        let gate = &plan["clock_gate"];
        let mut vars = q.clone();
        vars.push(serial.into());
        let mut columns = vec![Vec::new(); width];
        for (state, code) in encoding.iter().enumerate() {
            for input in [0, 1] {
                let next = read_code(&cert["shift_transition"][format!("{state},{input}")])?;
                let mut row = predicates::bits(*code, width);
                row.push(input);
                for (bit, ones) in columns.iter_mut().enumerate() {
                    if next >> bit & 1 != 0 {
                        ones.push(row.clone());
                    }
                }
            }
        }
        let mut dffs = Vec::new();
        for (bit, ones) in columns.into_iter().enumerate() {
            let logical = &q[bit];
            let qb = name(&bits[bit]["complement"])?;
            let next = predicates::minimize(vars.clone(), ones, Vec::new())?;
            let level = reset_code >> bit & 1;
            let (pos, neg_net, data) = if level == 0 {
                (logical.as_str(), qb, next)
            } else {
                (qb, logical.as_str(), neg(next))
            };
            dffs.push(json!({"q":pos,"qb":neg_net,"d_expr":data,"clock":gate["clock_net"],"reset":reset,"cell":"DFFR","logical_state_net":logical,"reset_logical_level":level}));
        }
        let classes = items(&cert["quotient_classes"])
            .iter()
            .map(|r| Ok((int(&r["state"])?, &r["observation_vector"])))
            .collect::<Result<Map<_, _>>>()?;
        let observed = strings(&cert["observation_predicates"])?;
        let mut outputs = q.clone();
        let mut comb = Map::new();
        for obs in items(&plan["observation_outputs"]) {
            let pred = name(&obs["predicate_id"])?;
            let i = observed
                .iter()
                .position(|p| p == pred)
                .ok_or_else(|| format!("shift observation predicate {pred} absent from proof"))?;
            let mut ones = Vec::new();
            for (state, code) in encoding.iter().enumerate() {
                let row = classes
                    .get(&(state as i64))
                    .ok_or("unknown observation state")?;
                if (int(&row[i])? != 0) != truthy(&obs["invert"]) {
                    ones.push(predicates::bits(*code, width));
                }
            }
            let net = name(&obs["net"])?;
            comb.insert(net, predicates::minimize(q.clone(), ones, Vec::new())?);
            outputs.push(net.into());
        }
        let source = name(&gate["clock_source"])?;
        let enable = gate
            .get("enable_expression")
            .cloned()
            .map_or_else(|| name(&gate["enable"]).map(var), Ok)?;
        let mut inputs = Set::from([source.into(), serial.into()]);
        input_names(&enable, &mut inputs);
        let mut inputs = inputs.into_iter().collect::<Vec<_>>();
        let mut complements = Map::new();
        if !serial_n.is_empty() {
            inputs.push(serial_n.into());
            complements.insert(serial, serial_n);
            complements.insert(serial_n, serial);
        }
        inputs.push(reset.into());
        Ok(
            json!({"version":"bio2rtl-neutral-shift-quotient-contract-v1","component_class":"shift_observation_quotient","selector_sha256":self.key("shift_observation_quotient")?,
        "neutral_interface_binding":plan,"interface_inputs":unique(inputs),"interface_outputs":unique(outputs),"combinational_outputs":comb,"dffs":dffs,"latches":[],
        "primitives":[{"kind":gate["primitive_kind"],"implementation_class":gate["implementation_class"],"input":gate["raw_net"],"output":gate["clock_net"],"input_expr":["AND",[var(source),enable]],"semantic":"clock_path_buffer_preserved"}],"complements":complements,
        "derivation":{"kind":"fresh-shift-quotient-proof+content-addressed-encoding-plan","shift_certificate_sha256":self.hash_file("generated_certificates/shift_quotient.json")?,"encoded_truth_rows":2*n,"reset_quotient_state":int(reset_state)?,"reset_code":reset_code,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
}
