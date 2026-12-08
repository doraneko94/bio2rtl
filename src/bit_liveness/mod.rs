//! Compute the observable source bits of direct registers from predicates and non-self writes.
pub(crate) mod apply;
use crate::{
    event_relation::{write_json, write_text},
    semantic_json::{array, int, items, name, refs},
    semantic_literal::repr,
    xschem::read_json,
};
use clap::Parser;
use num_bigint::BigInt;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    fmt::Write,
    path::PathBuf,
};
type Result<T> = std::result::Result<T, String>;
const NOTES: [&str; 3] = [
    "Only contiguous high suffixes of DIRECT storage are proposed.",
    "Predicate support is conservative; BIT_VALUE and AND-with-constant are refined.",
    "Self-update recurrence is not itself an observation and does not make a bit live; candidate builder must prove kept next-state bits do not depend on removed bits.",
];
#[derive(Parser)]
struct Analyze {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
fn support(expr: &Value, register: &str, width: i64) -> Result<Set<i64>> {
    let mut bits = Set::new();
    match expr.get(0).and_then(Value::as_str) {
        Some("REG") => {
            if expr[1] == register {
                bits.extend(0..width)
            }
        }
        Some("BIT_VALUE") => {
            if expr[1][0] == "REG" && expr[1][1] == register {
                bits.insert(int(&expr[2])?);
            } else {
                return support(&expr[1], register, width);
            }
        }
        Some("OP") => {
            let args = items(&expr[2]);
            for arg in args {
                bits.extend(support(arg, register, width)?);
            }
            if expr[1] == "AND" {
                for c in args.iter().filter(|arg| arg[0] == "CONST") {
                    let v = &c[1];
                    let mask = if let Some(b) = v.as_bool() {
                        BigInt::from(u8::from(b))
                    } else {
                        v.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| v.to_string())
                            .parse::<BigInt>()
                            .map_err(|_| format!("invalid bit mask {v}"))?
                    };
                    if bits.first().is_some_and(|&b| b < 0) {
                        return Err("negative bit selection in mask".into());
                    }
                    bits.retain(|b| *b < width && mask.bit(*b as u64));
                }
            }
        }
        _ => {
            for x in items(expr).iter().skip(1) {
                bits.extend(support(x, register, width)?);
            }
        }
    }
    Ok(bits)
}
struct Reads<'a> {
    expr: &'a Value,
    kind: &'static str,
    id: &'a Value,
    target: Option<&'a Value>,
}
fn analyze(ir: &Value) -> Result<Value> {
    let mut work: Map<&str, (i64, Set<i64>, Vec<Value>)> = Map::new();
    for plan in array(&ir["storage_optimization"]["register_storage"])? {
        if plan["storage_kind"] != "DIRECT" {
            continue;
        }
        let bits = plan.get("storage_bits").map(int).transpose()?.unwrap_or(0);
        let width = plan
            .get("semantic_width")
            .map(int)
            .transpose()?
            .unwrap_or(bits);
        if bits > 1 && bits == width {
            work.insert(name(&plan["register"])?, (width, Set::new(), Vec::new()));
        }
    }
    let predicates = items(&ir["predicate_basis"]).iter().map(|r| Reads {
        expr: &r["expression"],
        kind: "predicate",
        id: &r["id"],
        target: None,
    });
    let outcomes = items(&ir["update_rules"]).iter().map(|r| Reads {
        expr: &r["outcome"],
        kind: "outcome",
        id: &r["rule_id"],
        target: Some(&r["target"]),
    });
    for read in predicates.chain(outcomes) {
        let mut registers = Set::new();
        refs(read.expr, &mut registers);
        for register in registers {
            if read.target.is_some_and(|t| t == &register) {
                continue;
            }
            if let Some((width, live, evidence)) = work.get_mut(register.as_str()) {
                let bits = support(read.expr, &register, *width)?;
                live.extend(&bits);
                let mut row = json!({"kind":read.kind,"id":read.id,"bits":bits});
                if let Some(t) = read.target {
                    row["target"] = t.clone();
                }
                evidence.push(row);
            }
        }
    }
    let candidates=work.into_iter().filter_map(|(r,(width,live,evidence))|{
        let kept=live.range(0..width).next_back().map_or(1,|b|b+1);
        (kept<width).then(||json!({"register":r,"source_bits":width,"candidate_bits":kept,"removed_high_bits":(kept..width).collect::<Vec<_>>(),"live_nonself_bits":live,"evidence":evidence,"proof":"SEMANTIC_NONSELF_BIT_SUPPORT_CONSERVATIVE_HIGH_SUFFIX"}))
    }).collect::<Vec<_>>();
    Ok(json!({"version":"register-bit-liveness-v1","candidates":candidates,"notes":NOTES}))
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Analyze::parse_from(argv);
    let report = analyze(&read_json(&a.ir)?)?;
    write_json(&a.output, &report)?;
    let candidates = items(&report["candidates"]);
    let mut s = format!("BIO2RTL REGISTER BIT LIVENESS\n{}\n", "=".repeat(80));
    for r in candidates {
        writeln!(
            s,
            "{}: {} -> {} live={}",
            name(&r["register"])?,
            r["source_bits"],
            r["candidate_bits"],
            repr(&r["live_nonself_bits"])
        )
        .unwrap();
    }
    writeln!(s, "candidates {}", candidates.len()).unwrap();
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_masks_and_nonself_observations_choose_only_a_high_suffix() {
        let ir = json!({"storage_optimization":{"register_storage":[{"register":"buffer","storage_kind":"DIRECT","storage_bits":6}]},
            "predicate_basis":[{"id":"test","expression":["OP","AND",[["REG","buffer"],["CONST",-2],["CONST",11]]]}],
            "update_rules":[{"rule_id":"retain","target":"buffer","outcome":["REG","buffer"]},{"rule_id":"observe","target":"pin","outcome":["BIT_VALUE",["REG","buffer"],2]}]});
        let c = &analyze(&ir).unwrap()["candidates"][0];
        assert_eq!(c["live_nonself_bits"], json!([1, 2, 3]));
        assert_eq!(c["removed_high_bits"], json!([4, 5]));
        assert_eq!(items(&c["evidence"]).len(), 2);
    }
}
