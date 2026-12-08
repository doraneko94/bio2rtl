//! Prove single-edge storage against every valuation of retained bits and guard inputs.
use super::*;
use num_bigint::BigInt;
use num_traits::{One, ToPrimitive, Zero};

fn outcome(e: &Value, reg: &str, cur: &BigInt, mask: &BigInt) -> Result<BigInt> {
    let value = match e[0].as_str() {
        Some("CONST") => crate::semantic_json::wide_int(&e[1])?,
        Some("REG") if e[1] == reg => cur.clone(),
        Some("OP") => {
            let op = name(&e[1])?;
            let mut args = items(&e[2]).iter().map(|x| outcome(x, reg, cur, mask));
            let first = match op {
                "ADD" | "OR" | "XOR" => BigInt::zero(),
                "AND" => mask.clone(),
                "SUB" => args.next().ok_or("missing subtraction operand")??,
                "SHL" | "SHR" => {
                    let v = args.next().ok_or("missing shift operand")??;
                    let n = args.next().ok_or("missing shift amount")??;
                    if args.next().is_some() {
                        return Err("invalid shift arity".into());
                    }
                    if n >= BigInt::from(mask.bits()) {
                        return Ok(BigInt::zero());
                    }
                    let n = n.to_usize().ok_or("invalid shift")?;
                    return Ok((if op == "SHL" { v << n } else { v >> n }) & mask);
                }
                _ => return Err("unsupported word operation".into()),
            };
            args.try_fold(first, |v, next| -> Result<BigInt> {
                let x = next?;
                Ok(match op {
                    "ADD" => v + x,
                    "SUB" => v - x,
                    "AND" => v & x,
                    "OR" => v | x,
                    _ => v ^ x,
                })
            })?
        }
        _ => return Err("unsupported storage outcome".into()),
    };
    Ok(value & mask)
}

pub(super) fn derive(phase: &Value, entry: &Value, reset: &str) -> Result<Value> {
    let Some(reg) = entry["semantic_source"].as_str() else {
        return Ok(json!({"status":"UNSUPPORTED","reason":"non-scalar semantic_source"}));
    };
    let bits = semantic_bits(entry)?;
    let domain = domain(phase, reg, &bits, entry)?;
    let [edge] = items(&domain["phase_edges"]) else {
        return Ok(
            json!({"status":"UNSUPPORTED_MULTI_EDGE","semantic_source":reg,"domain":domain}),
        );
    };
    let edge = name(edge)?;
    let row = storage(phase, reg)?;
    let width = row
        .get("semantic_width")
        .filter(|v| truthy(v))
        .map(int)
        .transpose()?
        .unwrap_or_else(|| bits.iter().max().copied().unwrap_or(-1) + 1);
    let width = usize::try_from(width).map_err(|_| "negative semantic width")?;
    let mask = (BigInt::one() << width) - BigInt::one();
    let mut missing = mask.clone();
    for &b in &bits {
        missing.set_bit(u64::try_from(b).map_err(|_| "negative bit index")?, false);
    }
    let rules: Vec<_> = items(&phase["update_rules"])
        .iter()
        .filter(|r| {
            r["target"] == reg
                && r["event_class"]
                    .as_str()
                    .unwrap_or("")
                    .split('+')
                    .any(|s| s == edge)
        })
        .collect();
    let basis = rules
        .iter()
        .flat_map(|r| items(&r["enable"]))
        .map(|e| name(&e["basis"]))
        .collect::<Result<Set<_>>>()?
        .into_iter()
        .collect::<Vec<_>>();
    let guards = rules
        .iter()
        .map(|r| {
            items(&r["enable"])
                .iter()
                .map(|g| {
                    Ok((
                        basis
                            .binary_search(&name(&g["basis"])?)
                            .map_err(|_| "unknown guard")?,
                        u8::from(truthy(&g["polarity"])),
                    ))
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let qvars: Vec<_> = bits.iter().map(|b| format!("{reg}_b{b}")).collect();
    let bvars: Vec<_> = basis.iter().map(|b| format!("basis_{b}")).collect();
    let vars = [qvars.as_slice(), bvars.as_slice()].concat();
    let mut ones = vec![Vec::new(); bits.len()];
    let mut conflicts = Vec::new();
    let mut conflict_count = 0usize;
    let mut rows = 0usize;
    for q in predicates::states(bits.len())? {
        let mut base = BigInt::zero();
        for (&b, &v) in bits.iter().zip(&q) {
            base.set_bit(b as u64, v != 0);
        }
        let mut variants = vec![base.clone()];
        if !missing.is_zero() {
            variants.push(base | &missing);
        }
        for guard in predicates::states(basis.len())? {
            let active = rules
                .iter()
                .zip(&guards)
                .filter(|(_, g)| g.iter().all(|&(i, b)| guard[i] == b))
                .map(|(&r, _)| r)
                .collect::<Vec<_>>();
            let mut projected = Set::new();
            let project = |x: &BigInt| {
                bits.iter()
                    .map(|&b| u8::from(x.bit(b as u64)))
                    .collect::<Vec<_>>()
            };
            for cur in &variants {
                if active.is_empty() {
                    projected.insert(project(cur));
                }
                for r in &active {
                    let Ok(value) = outcome(&r["outcome"], reg, cur, &mask) else {
                        return Ok(
                            json!({"status":"UNSUPPORTED_OUTCOME","semantic_source":reg,"rule_id":r["rule_id"],"outcome":r["outcome"]}),
                        );
                    };
                    projected.insert(project(&value));
                }
            }
            if projected.len() != 1 {
                conflict_count += 1;
                if conflicts.len() < 8 {
                    let env = basis.iter().zip(&guard).collect::<Map<_, _>>();
                    let ids = active.iter().map(|r| &r["rule_id"]).collect::<Vec<_>>();
                    conflicts.push(json!({"q":q,"basis":env,"rules":ids,"projected":projected}));
                }
                continue;
            }
            rows += 1;
            let row = [q.as_slice(), guard.as_slice()].concat();
            for (&on, dst) in projected.first().unwrap().iter().zip(&mut ones) {
                if on != 0 {
                    dst.push(row.clone());
                }
            }
        }
    }
    if conflict_count != 0 {
        return Ok(
            json!({"status":"NEEDS_FEASIBILITY_REFINEMENT","semantic_source":reg,"edge":edge,"basis":basis,"conflict_count":conflict_count,"first_conflicts":conflicts}),
        );
    }
    let dffs = qvars
        .iter()
        .zip(&bits)
        .zip(ones)
        .map(|((q, &bit), o)| {
            Ok(dff(
                q,
                bit,
                predicates::minimize(vars.clone(), o, vec![])?,
                edge,
                reset,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let outputs = pins(&qvars);
    let inputs = [bvars, vec![reset.into(), edge.into()], outputs.clone()].concat();
    Ok(
        json!({"version":"bio2rtl-neutral-natural-storage-contract-v1","status":"PASS","component_class":"natural_storage","semantic_source":reg,"semantic_bits":bits,"clock_domain":edge,"clock":edge,
        "async_event_candidates":items(&domain["async_event_candidates"]),"basis_inputs":basis,"interface_inputs":inputs,"interface_outputs":outputs,"combinational_outputs":{},"dffs":dffs,"abstract_truth_rows":rows,"proof_note":"full abstract basis cube conflict-free; HOLD used where no update rule matches"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_input_bits_can_make_the_same_retained_value_ambiguous() {
        let phase = json!({"storage_optimization":{"register_storage":[{"register":"word","semantic_width":130}]},"update_rules":[{"target":"word","event_class":"edge","rule_id":"copy","outcome":["OP","SHR",[["REG","word"],["CONST",80]]]}]});
        let entry = json!({"semantic_source":"word","bits":1,"semantic_bits":[0],"natural_update_domain":{"phase_edges":["edge"]}});
        let report = derive(&phase, &entry, "reset").unwrap();
        assert_eq!(report["conflict_count"], 2);
        assert_eq!(report["first_conflicts"][0]["projected"], json!([[0], [1]]));
    }
}
