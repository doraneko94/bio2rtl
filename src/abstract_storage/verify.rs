use super::*;
use crate::event_relation::quoted_name;
#[derive(Parser)]
struct Check {
    #[arg(long)]
    source_ir: PathBuf,
    #[arg(long)]
    storage_ir: PathBuf,
    #[arg(long)]
    expect_before: Option<i64>,
    #[arg(long)]
    expect_after: Option<i64>,
    #[arg(long)]
    output: PathBuf,
}
fn ranges(plan: &Value) -> Result<Vec<String>> {
    let mut errors = Vec::new();
    for r in items(&plan["register_storage"]) {
        let id = quoted_name(name(&r["register"])?);
        let b = int(&r["storage_bits"])?;
        let vs = r
            .get("reachable_values_upper_bound")
            .or_else(|| r.get("reachable_values"))
            .map(ints)
            .transpose()?
            .unwrap_or_default();
        let err = match name(&r["storage_kind"])? {
            "NARROW_ZERO_EXTEND" if b < 0 => return Err("invalid negative storage width".into()),
            "NARROW_ZERO_EXTEND" if b < 63 && vs.iter().any(|v| *v >= 1_i64 << b) => {
                Some(format!("({id}, 'NARROW', {b}, {vs:?})"))
            }
            "CONST" if !vs.is_empty() && vs.iter().any(|&v| int(&r["constant_value"]) != Ok(v)) => {
                Some(format!("({id}, 'CONST', {b}, {vs:?})"))
            }
            "PACKED_MASK_BITS" => {
                let bits = |k: &str| items(&r[k]).iter().map(int).collect::<Result<Set<_>>>();
                let stored = bits("stored_bits")?;
                let zero = bits("constant_zero_bits")?;
                let one = bits("constant_one_bits")?;
                let width = int(&r["semantic_width"])?;
                let mut issue = None;
                for v in vs {
                    let code = if zero.iter().any(|&b| count_bits(v, b))
                        || one.iter().any(|&b| !count_bits(v, b))
                    {
                        "PACKED_CONST"
                    } else if (0..width)
                        .any(|b| count_bits(v, b) && !one.contains(&b) && !stored.contains(&b))
                    {
                        "PACKED_DROP"
                    } else {
                        continue;
                    };
                    issue = Some(format!("({id}, '{code}', {b}, {v})"));
                    break;
                }
                issue
            }
            _ => None,
        };
        if let Some(e) = err {
            errors.push(e);
        }
    }
    Ok(errors)
}
pub(crate) fn verify(args: &[OsString]) -> Result<String> {
    let a = Check::parse_from(args);
    let mut src: Value = read_json(&a.source_ir)?;
    let mut dst: Value = read_json(&a.storage_ir)?;
    let p = dst
        .as_object_mut()
        .ok_or("invalid storage IR")?
        .remove("storage_optimization")
        .unwrap_or(Value::Null);
    src.as_object_mut()
        .ok_or("invalid source IR")?
        .remove("storage_optimization");
    let mut checks = vec![
        ("semantic_ir_unchanged", src == dst),
        ("proof_model", p["proof_model"] == MODEL),
        ("safe_storage_proof", truthy(&p["safe_storage_proof"])),
        (
            "source_transitions_preserved",
            number(&p, "source_transitions", -1)?
                == number(&src["verification"], "source_transitions", -2)?,
        ),
        (
            "relation_checks_3465_or_positive",
            number(&dst["verification"], "relation_checks", 0)? > 0,
        ),
    ];
    for (label, field) in [
        ("relation_misses_zero", "relation_misses"),
        ("relation_conflicts_zero", "relation_conflicts"),
        (
            "scheduler_relation_failures_zero",
            "scheduler_relation_failures",
        ),
    ] {
        checks.push((label, number(&dst["verification"], field, -1)? == 0));
    }
    for (label, field) in [
        (
            "scheduler_not_used_for_elimination",
            "scheduler_reachability_used_for_elimination",
        ),
        ("no_sparse_encoding", "sparse_value_encoding"),
        ("no_derived_elimination", "derived_state_elimination"),
        ("no_joint_fsm_reencoding", "joint_fsm_reencoding"),
    ] {
        checks.push((label, p["policy"].get(field).is_some_and(|v| !truthy(v))));
    }
    let before = number(&p, "preoptimization_storage_upper_bound_bits", -1)?;
    let after = number(&p, "natural_storage_bits", -1)?;
    checks.push(("storage_not_increased", (0..=before).contains(&after)));
    if let Some(v) = a.expect_before {
        checks.push(("fixture_before", before == v));
    }
    if let Some(v) = a.expect_after {
        checks.push(("fixture_after", after == v));
    }
    let mut errors = ranges(&p)?;
    checks.push(("all_applied_ranges_fit", errors.is_empty()));
    errors.truncate(8);
    let passed = checks.iter().all(|(_, v)| *v);
    let verdict = |ok| if ok { "PASS" } else { "FAIL" };
    let mut report = format!(
        "CORRECTED ABSTRACT STORAGE VERIFICATION\n{}\n",
        "=".repeat(84)
    );
    for (k, v) in checks {
        writeln!(report, "{k:46}: {}", verdict(v)).unwrap();
    }
    writeln!(
        report,
        "storage: {before} -> {after} bit\nproof_model: {}\nrange_errors: [{}]\nRESULT: {}",
        p["proof_model"].as_str().unwrap_or("None"),
        errors.join(", "),
        verdict(passed)
    )
    .unwrap();
    write_text(&a.output, &report)?;
    if passed { Ok(report) } else { Err(report) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_a_dropped_or_wrong_constant_bit() {
        let mut p = json!({"register_storage":[{"register":"count","storage_kind":"PACKED_MASK_BITS","storage_bits":1,"semantic_width":4,"stored_bits":[1],"constant_one_bits":[0],"reachable_values_upper_bound":[1,3,7]}]});
        assert_eq!(ranges(&p).unwrap(), ["('count', 'PACKED_DROP', 1, 7)"]);
        p["register_storage"][0]["constant_zero_bits"] = json!([2]);
        assert_eq!(ranges(&p).unwrap(), ["('count', 'PACKED_CONST', 1, 7)"]);
    }
}
