use super::*;
use crate::event_expr::{Expression, Registers};
const PROOF: &str = "FSE_PAIRWISE_CARTESIAN_INVARIANT_V1";
#[derive(Parser)]
struct Apply {
    #[arg(long)]
    complete_ir: PathBuf,
    #[arg(long)]
    baseline_ir: PathBuf,
    #[arg(long)]
    analysis_json: Option<PathBuf>,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
pub(crate) fn apply(args: &[OsString]) -> Result<String> {
    let a = Apply::parse_from(args);
    let complete: Value = read_json(&a.complete_ir)?;
    let mut base: Value = read_json(&a.baseline_ir)?;
    let candidate = if let Some(p) = a.analysis_json {
        let raw: Value = read_json(&p)?;
        items(&raw["candidates"])
            .first()
            .cloned()
            .map(|v| serde_json::from_value::<Candidate>(v).map_err(|e| e.to_string()))
            .transpose()?
    } else {
        analyze(&complete, &base, 1)?
            .0
            .candidates
            .into_iter()
            .next()
    };
    let plan = &mut base["storage_optimization"];
    let report = if let Some(c) = candidate {
        let row = plan["register_storage"]
            .as_array_mut()
            .ok_or("missing storage rows")?
            .iter_mut()
            .find(|r| r["register"] == c.target)
            .ok_or("missing derived register")?;
        let old = int(&row["storage_bits"])?;
        if old != c.removed_storage_bits {
            return Err("candidate storage-bit count does not match baseline".into());
        }
        row["storage_kind"] = json!("DERIVED_EXPR");
        row["storage_bits"] = json!(0);
        row["derived_expression"] = c.expression.clone();
        row["derived_from"] = json!([c.source]);
        row["derived_expression_kind"] = json!(c.expression_kind);
        row["proof"] = json!(PROOF);
        row["reachable_pairs_upper_bound"] = json!(c.reachable_pairs);
        row["derived_mapping"] = json!(c.mapping);
        let before = int(&plan["natural_storage_bits"])?;
        let after = before - old;
        plan["natural_storage_bits"] = json!(after);
        plan["policy"]["derived_state_elimination"] = json!(true);
        plan["derived_state_elimination"] = json!({"version":1,"target":c.target,"source":c.source,"removed_storage_bits":old,"expression":c.expression,
            "expression_kind":c.expression_kind,"reachable_pairs_upper_bound":c.reachable_pairs,"mapping":c.mapping,"transition_checks":c.transition_checks,"iterations":c.iterations,
            "proof_context":c.proof_context,"source_relation_preserved":true,"proof_model":PROOF});
        base["version"] = json!(format!(
            "{}+derived-state-v1",
            base["version"].as_str().unwrap_or("dedicated-event-ir")
        ));
        format!(
            "DEDICATED EVENT DERIVED47 CANDIDATE\n{}\ntarget/source              : {} <- {}\nexpression kind            : {}\nexpression                 : {}\nmapping                    : {}\nproof context              : {}\nreachable pair upper bound : {}\nremoved storage bits       : {old}\nbaseline storage bits      : {before}\ncandidate storage bits     : {after}\npredicate users            : {}\narchitectural readers      : {}\n",
            "=".repeat(88),
            c.target,
            c.source,
            c.expression_kind,
            crate::semantic_literal::repr(&c.expression),
            pairs_repr(c.mapping.iter(), false),
            names_repr(&c.proof_context, false),
            pairs_repr(c.reachable_pairs.iter(), false),
            names_repr(&c.predicate_users, false),
            names_repr(&c.outcome_readers, false)
        )
    } else {
        plan["derived_state_elimination"] =
            json!({"status":"N_A","reason":"no proof-backed simple derived-state candidate"});
        format!(
            "DEDICATED EVENT DERIVED-STATE CANDIDATE\n{}\ncandidate                  : N/A\nsemantic relation rewrite  : NONE\nstorage plan rewrite       : NONE\nRESULT: PASS / N_A\n",
            "=".repeat(88)
        )
    };
    write_json(&a.output, &base)?;
    write_text(&a.report, &report)?;
    Ok(report)
}
#[derive(Parser)]
struct Verify {
    #[arg(long)]
    complete_ir: PathBuf,
    #[arg(long)]
    baseline_ir: PathBuf,
    #[arg(long)]
    candidate_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
fn semantics(v: &Value) -> Result<Map<&str, &Value>> {
    Ok(v.as_object()
        .ok_or("invalid dedicated IR")?
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "version" | "storage_optimization"))
        .map(|(k, v)| (k.as_str(), v))
        .collect())
}
pub(crate) fn verify(args: &[OsString]) -> Result<String> {
    let a = Verify::parse_from(args);
    let complete: Value = read_json(&a.complete_ir)?;
    let baseline: Value = read_json(&a.baseline_ir)?;
    let cand: Value = read_json(&a.candidate_ir)?;
    let mut errors = Vec::new();
    let same = semantics(&baseline)? == semantics(&cand)?;
    if !same {
        errors.push("abstract Dedicated Event semantic relation changed".into());
    }
    let analysis = analyze(&complete, &baseline, 1)?.0;
    let plan = &cand["storage_optimization"];
    let meta = &plan["derived_state_elimination"];
    let before = int(&baseline["storage_optimization"]["natural_storage_bits"])?;
    let after = int(&plan["natural_storage_bits"])?;
    let mut checks = 0;
    let mut reset_ok = true;
    if let Some(c) = analysis.candidates.first() {
        if meta["target"] != c.target || meta["source"] != c.source {
            errors.push("selected candidate differs from deterministic analysis ranking".into());
        }
        if meta["expression"] != c.expression {
            errors.push("derived expression differs from analysis".into());
        }
        if meta["mapping"] != json!(c.mapping) {
            errors.push("derived mapping differs from analysis".into());
        }
        if !items(&plan["register_storage"]).iter().any(|r| {
            r["register"] == c.target
                && r["storage_kind"] == "DERIVED_EXPR"
                && int(&r["storage_bits"]) == Ok(0)
        }) {
            errors.push("derived target is still physically stored".into());
        }
        let expr = Expression::parse(&c.expression)?;
        let empty = Registers::new();
        for &(x, y) in &c.mapping {
            checks += 1;
            let got = expr.eval(&Registers::from([(c.source.clone(), x)]), &empty, 0)?;
            if got != y {
                errors.push(format!(
                    "expression mismatch source={x}: got={got} expected={y}"
                ));
            }
        }
        let initial: Map<_, _> = array(&complete["startup"]["register_values"])?
            .iter()
            .map(|r| Ok((name(&r["register"])?, int(&r["value"][1])?)))
            .collect::<Result<_>>()?;
        let pair = (
            *initial
                .get(c.source.as_str())
                .ok_or("missing source reset")?,
            *initial
                .get(c.target.as_str())
                .ok_or("missing target reset")?,
        );
        reset_ok = c.mapping.contains(&pair);
        if !reset_ok {
            errors.push("reset does not satisfy derived invariant".into());
        }
        if after != before - c.removed_storage_bits {
            errors.push("candidate storage bit accounting mismatch".into());
        }
    } else {
        if after != before {
            errors.push("N/A candidate changed storage bit accounting".into());
        }
        if meta["status"] != "N_A" {
            errors.push("N/A candidate metadata absent".into());
        }
    }
    let verdict = |v| if v { "PASS" } else { "FAIL" };
    let field = |s: &str| meta[s].as_str().unwrap_or("None");
    let mut report = format!(
        "DERIVED47 INDEPENDENT VERIFICATION\n{}\nsource transitions                 : {}\npair candidates checked            : {}\nreproduced candidates              : {}\nselected target/source             : {} <- {}\nproof model                        : {}\nexpression checks                  : {checks}\nreset invariant                    : {}\nbaseline/candidate storage bits    : {before} / {after}\nsemantic relation unchanged        : {}\nerrors                             : {}\nRESULT: {}\n",
        "=".repeat(88),
        analysis.source_transitions,
        analysis.pair_candidates_checked,
        analysis.candidates.len(),
        field("target"),
        field("source"),
        field("proof_model"),
        verdict(reset_ok),
        verdict(same),
        errors.len(),
        verdict(errors.is_empty())
    );
    for e in &errors {
        writeln!(report, "ERROR: {e}").unwrap();
    }
    write_text(&a.output, &report)?;
    if errors.is_empty() {
        Ok(report)
    } else {
        Err(report)
    }
}
