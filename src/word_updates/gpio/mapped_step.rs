//! Factor mapped induction at the actual observed FF rails. The comparison
//! covers arbitrary common state and inputs, including every next-state bit.
use crate::word_updates::mapping::{self, Result};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

fn expose(mut net: Value, physical: bool) -> Result<(Value, Vec<bool>)> {
    let top = &mut net["modules"]["sampled_loop"];
    let ports = top["ports"].as_object_mut().ok_or("absent ports")?;
    let state = ports.remove("proof_state").ok_or("absent observed state")?;
    let bits = state["bits"].as_array().ok_or("invalid state port")?;
    let mut slots = BTreeMap::new();
    for (i, q) in bits.iter().enumerate() {
        if slots
            .insert(q.as_u64().ok_or("non-wire state bit")?, i)
            .is_some()
        {
            return Err("shared observation bit".into());
        }
    }
    let clk = ports["time_ref"]["bits"].clone();
    let reset = ports["reset"]["bits"].clone();
    ports.insert("prior".into(), json!({"bits":bits,"direction":"input"}));
    let cells = top["cells"].as_object_mut().ok_or("absent cells")?;
    let names: Vec<_> = cells
        .iter()
        .filter(|(_, c)| {
            c["type"]
                .as_str()
                .is_some_and(|t| t.starts_with("$_DFF") || t == "DFFR")
        })
        .map(|(k, _)| k.clone())
        .collect();
    let mut init = vec![false; bits.len()];
    let mut data = vec![Value::Null; bits.len()];
    let mut enable = vec![json!("1"); bits.len()];
    for name in names {
        let ff = cells.remove(&name).unwrap();
        let p = &ff["connections"];
        let (q, high) = if physical {
            if ff["type"] != "DFFR" || p["CK"] != clk || p["RST"] != reset {
                return Err("unsupported physical clock or clear".into());
            }
            let rail = |key: &str| p[key].as_array().filter(|v| !v.is_empty());
            match (rail("Q"), rail("QB")) {
                (Some(q), None) if q.len() == 1 => (&q[0], false),
                (None, Some(q)) if q.len() == 1 => (&q[0], true),
                _ => return Err("mapped FF has ambiguous observation rails".into()),
            }
        } else {
            if p["C"] != clk || p["R"] != reset {
                return Err("unsupported reference clock or clear".into());
            }
            let high = match ff["type"].as_str() {
                Some("$_DFF_PP0_" | "$_DFFE_PP0P_") => false,
                Some("$_DFF_PP1_" | "$_DFFE_PP1P_") => true,
                _ => return Err("unreviewed FF semantics".into()),
            };
            (&p["Q"][0], high)
        };
        let i = slots
            .remove(&q.as_u64().ok_or("absent FF rail")?)
            .ok_or("unpaired FF")?;
        if p["D"].as_array().is_none_or(|v| v.len() != 1) {
            return Err("absent FF D".into());
        }
        data[i] = p["D"][0].clone();
        if !physical && ff["type"].as_str().is_some_and(|t| t.starts_with("$_DFFE")) {
            enable[i] = p["E"]
                .as_array()
                .filter(|v| v.len() == 1)
                .ok_or("absent FF enable")?[0]
                .clone();
        }
        init[i] = high;
    }
    if !slots.is_empty() {
        return Err("observation port includes a non-FF".into());
    }
    for (name, bits) in [("d_step", data), ("en_step", enable)] {
        top["ports"][name] = json!({"direction":"output","bits":bits});
    }
    Ok((net, init))
}

pub(super) fn prove(solver: &Path, dir: &Path, before: Value, after: Value) -> Result<Option<f64>> {
    let (Ok((a, init)), Ok((b, mapped_init))) = (expose(before, false), expose(after, true)) else {
        // Other FF topologies can still be compared by the original sequential miter.
        return Ok(None);
    };
    if init != mapped_init || init.is_empty() {
        return Err("mapped async reset relation differs from the synthesized FFs".into());
    }
    fs::write(dir.join("gold_step.json"), serde_json::to_vec(&a)?)?;
    fs::write(dir.join("mapped_step.json"), serde_json::to_vec(&b)?)?;
    let hi = init.len() - 1;
    let polarity: String = init
        .iter()
        .rev()
        .map(|&v| if v { '1' } else { '0' })
        .collect();
    // Check DATA/OE even between clock edges. On a positive clock with reset
    // low compare every logical next bit. On reset, matching async controls
    // and rail polarities above put both banks in the very same state.
    let bind = |bits: &str, d: &str, e: &str| {
        format!(
            ".time_ref(time_ref),.reset(reset),.gpio_sample(gpio_sample),.data({bits}[31:0]),.oe({bits}[63:32]),.prior(prior),.d_step({d}),.en_step({e})"
        )
    };
    let wrapper=format!("module relation(input time_ref,reset,input [31:0] gpio_sample,input [{hi}:0] prior,output ok);
wire [63:0] x,y; wire [{hi}:0] d,e,m,f;
gold g({}); gate b({});
assign ok=(x==y) && (((d & e) | (prior & ~e)) == (m ^ {}'b{polarity})); endmodule\n",bind("x","d","e"),bind("y","m","f"),init.len());
    fs::write(dir.join("step_relation.v"), wrapper)?;
    mapping::yosys(
        solver,
        dir,
        "induction",
        "read_json gold_step.json\nrename sampled_loop gold\nsetundef -anyseq gold\nread_json mapped_step.json\nrename sampled_loop gate\nread_verilog cells.v step_relation.v\nhierarchy -check -top relation\nproc\nflatten\nopt\ncheck -assert\nsat -prove ok 1 -verify\n",
    ).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapped_polarity_clock_and_observation_must_agree() {
        let net = json!({"modules":{"sampled_loop":{"ports":{
            "time_ref":{"bits":[2]},"reset":{"bits":[3]},"proof_state":{"bits":[4]}
        },"cells":{"r":{"type":"DFFR","connections":{
            "CK":[2],"RST":[3],"D":[5],"QB":[4]
        }}}}}});
        let (step, polarity) = expose(net.clone(), true).unwrap();
        assert_eq!(polarity, [true]);
        let ports = &step["modules"]["sampled_loop"]["ports"];
        assert_eq!(ports["prior"]["bits"], json!([4]));
        assert_eq!(ports["d_step"]["bits"], json!([5]));
        for (port, value) in [("CK", json!([5])), ("Q", json!([6])), ("QB", json!([7]))] {
            let mut invalid = net.clone();
            invalid["modules"]["sampled_loop"]["cells"]["r"]["connections"][port] = value;
            assert!(expose(invalid, true).is_err());
        }
    }
}
