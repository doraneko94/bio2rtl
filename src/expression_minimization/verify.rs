use super::*;
use crate::event_expr::{Expression, Registers};
use crate::event_relation::quoted_name;
use crate::semantic_json::name;
use num_bigint::BigUint;

#[derive(Parser)]
struct Check {
    #[arg(long)]
    source_ir: PathBuf,
    #[arg(long)]
    optimized_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
fn refs(e: &Value, regs: &mut Set<String>, sched: &mut Set<String>) -> Result<()> {
    match e[0].as_str() {
        Some("REG") => {
            regs.insert(name(&e[1])?.into());
        }
        Some("SCHED_REG") => {
            sched.insert(name(&e[1])?.into());
        }
        Some("OP") => {
            for a in items(&e[2]) {
                refs(a, regs, sched)?;
            }
        }
        _ => {
            for a in items(e).iter().skip(1).filter(|a| a.is_array()) {
                refs(a, regs, sched)?;
            }
        }
    }
    Ok(())
}
fn repr(regs: &Registers) -> String {
    format!(
        "{{{}}}",
        regs.iter()
            .map(|(k, v)| format!("{}: {v}", quoted_name(k)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
struct Proof {
    domains: Domains,
    schedulers: Set<String>,
    changes: [usize; 3],
    evaluated: u64,
    failures: Vec<String>,
}
impl Proof {
    fn expression(&mut self, a: &Value, b: &Value, kind: usize, label: String) -> Result<()> {
        if a == b {
            return Ok(());
        }
        self.changes[kind] += 1;
        if let Some(err) = self.assignments(a, b)? {
            self.failures.push(format!("{label}: {err}"));
        }
        Ok(())
    }
    fn assignments(&mut self, a: &Value, b: &Value) -> Result<Option<String>> {
        let mut regs = Set::new();
        let mut sched = Set::new();
        let mut gpio = 0;
        for e in [a, b] {
            refs(e, &mut regs, &mut sched)?;
            gpio |= crate::event_dependencies::gpio(e, u32::MAX)?;
        }
        let bits: Vec<_> = (0..32).filter(|i| gpio & (1 << i) != 0).collect();
        if bits.len() > 14 {
            return Ok(Some(format!(
                "GPIO dependency too wide ({} bits): {bits:?}",
                bits.len()
            )));
        }
        let mut domains = Vec::new();
        for n in &regs {
            domains.push(
                self.domains
                    .values
                    .get(n)
                    .ok_or_else(|| format!("no proof domain for {n}"))?
                    .as_slice(),
            );
        }
        for n in &sched {
            if !self.schedulers.contains(n) {
                return Err(format!("unknown scheduler register {n}"));
            }
            domains.push(&[0, 1]);
        }
        let gpio_count = 1usize << bits.len();
        let count = domains
            .iter()
            .fold(BigUint::from(gpio_count), |p, d| p * d.len());
        if count > BigUint::from(2_000_000u32) {
            return Ok(Some(format!(
                "Cartesian equivalence domain too large ({count} > 2000000)"
            )));
        }
        if domains.iter().any(|values| values.is_empty()) {
            return Ok(None);
        }
        let before = Expression::parse(a)?;
        let after = Expression::parse(b)?;
        let nvars = domains.iter().map(|d| d.len()).product::<usize>();
        let mut variables = Registers::new();
        let mut sources = Registers::new();
        let reg_ids: Vec<_> = regs.into_iter().collect();
        let source_ids: Vec<_> = sched.into_iter().collect();
        for assignment in 0..nvars {
            let mut idx = assignment;
            for (i, d) in domains.iter().enumerate().rev() {
                let value = i64::from(d[idx % d.len()]);
                idx /= d.len();
                if i < reg_ids.len() {
                    variables.insert(reg_ids[i].clone(), value);
                } else {
                    sources.insert(source_ids[i - reg_ids.len()].clone(), value);
                }
            }
            for p in 0..gpio_count {
                let gpio = bits
                    .iter()
                    .enumerate()
                    .fold(0i64, |g, (i, b)| g | (((p >> i) & 1) as i64) << b);
                let x = before.eval(&variables, &sources, gpio)? as u32;
                let y = after.eval(&variables, &sources, gpio)? as u32;
                self.evaluated += 1;
                if x != y {
                    return Ok(Some(format!(
                        "mismatch regs={} sched={} gpio=0x{gpio:08x} before=0x{x:08x} after=0x{y:08x}",
                        repr(&variables),
                        repr(&sources)
                    )));
                }
            }
        }
        Ok(None)
    }
}
fn rows<'a>(ir: &'a Value, kind: &str, key: &str) -> Result<Map<&'a str, &'a Value>> {
    let mut by = Map::new();
    for r in crate::semantic_json::array(&ir[kind])? {
        if kind != "update_rules" || truthy(&r["materialize"]) {
            by.insert(name(&r[key])?, r);
        }
    }
    Ok(by)
}
pub(crate) fn verify(args: &[OsString]) -> Result<String> {
    let args = Check::parse_from(args);
    let src: Value = read_json(&args.source_ir)?;
    let dst: Value = read_json(&args.optimized_ir)?;
    let mut proof = Proof {
        domains: Domains::read(&src, true)?,
        schedulers: items(&src["scheduler_owned_sources"])
            .iter()
            .map(|r| Ok(name(&r["id"])?.into()))
            .collect::<Result<_>>()?,
        changes: [0; 3],
        evaluated: 0,
        failures: Vec::new(),
    };
    let src_preds = rows(&src, "predicate_basis", "id")?;
    let dst_preds = rows(&dst, "predicate_basis", "id")?;
    if !src_preds.keys().eq(dst_preds.keys()) {
        return Err("predicate basis IDs changed during expression minimization".into());
    }
    let src_rules = rows(&src, "update_rules", "rule_id")?;
    let dst_rules = rows(&dst, "update_rules", "rule_id")?;
    if !src_rules.keys().eq(dst_rules.keys()) {
        return Err("materialized rule IDs changed during expression minimization".into());
    }
    for (k, p) in &src_preds {
        proof.expression(
            &p["expression"],
            &dst_preds[k]["expression"],
            0,
            format!("predicate {k}"),
        )?;
    }
    for (k, r) in &src_rules {
        if ["event_class", "target", "enable", "source_transition_ids"]
            .iter()
            .any(|&field| r[field] != dst_rules[k][field])
        {
            proof
                .failures
                .push(format!("rule {k}: non-expression structure changed"));
            continue;
        }
        proof.expression(
            &r["outcome"],
            &dst_rules[k]["outcome"],
            1,
            format!("outcome {k}/{}", name(&r["target"])?),
        )?;
    }
    let startup = items(&src["startup"]["startup_run_predicates"]);
    let other = items(&dst["startup"]["startup_run_predicates"]);
    if startup.len() != other.len() {
        proof.failures.push("startup group count changed".into());
    } else {
        for (i, (g, h)) in startup.iter().zip(other).enumerate() {
            if items(g).len() != items(h).len() {
                proof
                    .failures
                    .push(format!("startup group {i} item count changed"));
                continue;
            }
            for (j, (a, b)) in items(g).iter().zip(items(h)).enumerate() {
                if truthy(&a["polarity"]) != truthy(&b["polarity"]) {
                    proof
                        .failures
                        .push(format!("startup {i}/{j} polarity changed"));
                    continue;
                }
                proof.expression(
                    &a["expression"],
                    &b["expression"],
                    2,
                    format!("startup {i}/{j}"),
                )?;
            }
        }
    }
    let totals = [
        src_preds.len(),
        src_rules.len(),
        startup.iter().map(|g| items(g).len()).sum(),
    ];
    let changes = proof.changes;
    let count = proof.failures.len();
    proof.failures.truncate(20);
    let data = json!({"predicate_rows":totals[0],"outcome_rows":totals[1],"startup_rows":totals[2],
        "changed_predicates":changes[0],"changed_outcomes":changes[1],"changed_startup":changes[2],
        "evaluated_assignments":proof.evaluated,"failures":count,"failure_examples":proof.failures});
    let mut json_path = args.output.as_os_str().to_owned();
    json_path.push(".json");
    write_json(std::path::Path::new(&json_path), &data)?;
    let mut report = format!(
        "DEDICATED EVENT EXPRESSION EQUIVALENCE PROOF\n{}\npredicate rows          : {}\noutcome rows            : {}\nstartup rows            : {}\nchanged predicates      : {}\nchanged outcomes        : {}\nchanged startup         : {}\nevaluated assignments   : {}\nfailures                : {count}\n",
        "=".repeat(88),
        totals[0],
        totals[1],
        totals[2],
        changes[0],
        changes[1],
        changes[2],
        proof.evaluated
    );
    if count > 0 {
        report.push_str("\nFailure examples\n");
        for e in proof.failures {
            report.push_str(&format!("- {e}\n"));
        }
    }
    report.push_str(if count == 0 {
        "RESULT                  : PASS\n"
    } else {
        "RESULT                  : FAIL\n"
    });
    write_text(&args.output, &report)?;
    if count > 0 { Err(report) } else { Ok(report) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_both_original_and_rewritten_inputs_and_reports_a_counterexample() {
        let ir = json!({"architectural_registers":[{"id":"r","width":2}],"scheduler_owned_sources":[{"id":"s"}]});
        let mut proof = Proof {
            domains: Domains::read(&ir, true).unwrap(),
            schedulers: Set::from(["s".into()]),
            changes: [0; 3],
            evaluated: 0,
            failures: Vec::new(),
        };
        let lhs = json!(["OP", "ADD", [["REG", "r"], ["CONST", -1]]]);
        let rhs = proof.domains.simplify(&lhs).unwrap();
        assert_eq!(rhs, json!(["OP", "SUB", [["REG", "r"], ["CONST", 1]]]));
        assert!(proof.assignments(&lhs, &rhs).unwrap().is_none());
        assert_eq!(proof.evaluated, 4);
        let a = json!(["BIT_VALUE", ["GPIO_INPUT"], 9]);
        let b = json!(["SCHED_REG", "s"]);
        assert_eq!(
            proof.assignments(&a, &b).unwrap().as_deref(),
            Some(
                "mismatch regs={} sched={'s': 0} gpio=0x00000200 before=0x00000001 after=0x00000000"
            )
        );
        assert_eq!(proof.evaluated, 6);
        assert!(
            proof
                .assignments(&json!(["GPIO_INPUT"]), &b)
                .unwrap()
                .unwrap()
                .starts_with("GPIO dependency too wide (32 bits)")
        );
    }
}
