//! Substitute the proved expression and check removal of the old D cone, reset and update.
pub(crate) mod packed;
use super::*;
use crate::event_sv::storage_comment;
use regex::Regex;
use std::fs;
#[derive(Parser)]
struct Apply {
    #[arg(long)]
    source_sv: PathBuf,
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    analysis: PathBuf,
    #[arg(long)]
    output_sv: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
const VERSION: &str = "observation-local-state-specialized-sv-v1";
fn render(f: &Value, widths: &Map<&str, i64>) -> Result<String> {
    let atom = |a: &Value| -> Result<String> {
        let r = name(&a["register"])?;
        let w = widths
            .get(r)
            .ok_or_else(|| format!("missing width for {r}"))?;
        Ok(format!("(r_{r} == {w}'d{})", int(&a["value"])?))
    };
    match f["kind"].as_str() {
        Some("ATOM") => atom(&f["atom"]),
        Some(k @ ("AND" | "OR")) => Ok(format!(
            "({} {} {})",
            atom(&f["left"])?,
            if k == "AND" { '&' } else { '|' },
            atom(&f["right"])?
        )),
        _ => Err("invalid observation formula".into()),
    }
}
fn remove_one(s: &mut String, pattern: String, reason: String) -> Result<()> {
    let regex = Regex::new(&pattern).map_err(|e| e.to_string())?;
    let span = regex.find(s).ok_or(reason)?.range();
    s.replace_range(span, "");
    Ok(())
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Apply::parse_from(argv);
    let (mut s, ir, analysis) = a.inputs()?;
    let passes = array(&analysis["results"])?
        .iter()
        .filter(|r| r["classification"] == "PASS_CANONICAL_ELIMINATION")
        .collect::<Vec<_>>();
    let mut report = format!(
        "BIO2RTL OBSERVATION-LOCAL STATE SPECIALIZED SV\n{}\n",
        "=".repeat(96)
    );
    let meta = if passes.is_empty() {
        let mut meta = identity(&s, VERSION, &mut report);
        meta["proof_model"] = analysis["proof_model"].clone();
        meta
    } else {
        let widths = array(&ir["architectural_registers"])?
            .iter()
            .map(|r| Ok((name(&r["id"])?, int(&r["width"])?)))
            .collect::<Result<Map<_, _>>>()?;
        let store = &ir["storage_optimization"];
        let plans = array(&store["register_storage"])?
            .iter()
            .map(|r| Ok((name(&r["register"])?, r)))
            .collect::<Result<Map<_, _>>>()?;
        let bound = store
            .get("preoptimization_storage_upper_bound_bits")
            .map(int)
            .transpose()?;
        let plan = storage_comment(&s, bound).ok_or("FAIL storage comment missing")?;
        let mut applied = Vec::new();
        let mut details = String::new();
        for row in passes {
            let rid = name(&row["register"])?;
            let spec = plans
                .get(rid)
                .ok_or_else(|| format!("missing storage plan for {rid}"))?;
            if int(&spec["storage_bits"])? != 1 {
                continue;
            }
            let semw = int(&spec["semantic_width"])?;
            let high = semw - 1;
            let kind = name(&spec["storage_kind"])?;
            let rhs = render(&row["formula"], &widths)?;
            let r = regex::escape(rid);
            if Regex::new(&format!(r"\br_{r}\b"))
                .map_err(|e| e.to_string())?
                .is_match(&rhs)
            {
                return Err(format!("FAIL self-referential replacement {rid}"));
            }
            let (physical, decl, new_value, missing) = match kind {
                "NARROW_ZERO_EXTEND" => (
                    format!("{rid}_store"),
                    format!(
                        "logic [0:0] r_{rid}_store;\nwire [{high}:0] r_{rid} = {{{high}'d0, r_{rid}_store}};"
                    ),
                    format!("{{{high}'d0, {rhs}}}"),
                    "declaration pattern",
                ),
                "DIRECT" if semw == 1 => (
                    rid.into(),
                    format!("logic [0:0] r_{rid};"),
                    rhs.clone(),
                    "declaration",
                ),
                _ => {
                    return Err(format!(
                        "FAIL unsupported storage shape {rid} {kind} semw={semw}"
                    ));
                }
            };
            let i = s
                .find(&decl)
                .ok_or_else(|| format!("FAIL {missing} missing for {rid}"))?;
            s.replace_range(i..i+decl.len(),&format!("// Legal-product canonical specialization: physical {rid} storage removed.\nwire [{high}:0] r_{rid} = {new_value};"));
            let reg = regex::escape(&physical);
            remove_one(
                &mut s,
                format!(r"(?m)^wire \[0:0\] d_{reg};\nassign d_{reg}\[0\] = .*?;\n"),
                format!("FAIL d cone missing for {rid}"),
            )?;
            remove_one(
                &mut s,
                format!(r"(?m)^\s*r_{reg} <= 1'd0;\s*\n"),
                format!("FAIL reset missing for {rid}"),
            )?;
            remove_one(
                &mut s,
                format!(r"(?m)^\s*r_{reg} <= d_{reg};\s*\n"),
                format!("FAIL sequential update missing for {rid}"),
            )?;
            if Regex::new(&format!(r"\br_{r}_store\b|\bd_{r}(?:_store)?\b"))
                .map_err(|e| e.to_string())?
                .is_match(&s)
            {
                return Err(format!("FAIL removed storage residue {rid}"));
            }
            applied.push(json!({"register":rid,"formula":row["formula_text"],"sv_expression":rhs}));
            writeln!(details, "{rid} := {}", name(&row["formula_text"])?).unwrap();
        }
        if applied.is_empty() {
            return Err("FAIL no specialization applied".into());
        }
        let before = plan.current;
        let after = before - applied.len() as i64;
        let span = storage_comment(&s, Some(plan.original))
            .ok_or("FAIL storage comment missing")?
            .span;
        s.replace_range(span,&format!("// Physical storage plan: {} -> {after} bits via fresh legal-product canonical observation specialization.",plan.original));
        writeln!(report, "storage: {before} -> {after} bits").unwrap();
        report.push_str(&details);
        json!({"version":VERSION,"source_storage_bits":before,"candidate_storage_bits":after,"source_sv_sha256":hash(&a.source_sv)?,"ir_sha256":hash(&a.ir)?,"analysis_sha256":hash(&a.analysis)?,"applied":applied,"proof_model":analysis["proof_model"]})
    };
    a.finish(&s, &meta, report)
}

fn identity(source: &str, version: &str, report: &mut String) -> Value {
    // Both v1 no-op reports use zero for annotations outside the original 56-bit format.
    let bits = storage_comment(source, Some(56)).map_or(0, |p| p.current);
    report.push_str("OPTIONAL RESULT: N/A\nidentity transform: PASS\n");
    json!({"version":version,"n_a":true,"source_storage_bits":bits,"candidate_storage_bits":bits,"applied":[]})
}
impl Apply {
    fn inputs(&self) -> Result<(String, Value, Value)> {
        let text = fs::read_to_string(&self.source_sv).map_err(|e| e.to_string())?;
        Ok((
            text.replace("\r\n", "\n").replace('\r', "\n"),
            read_json(&self.ir)?,
            read_json(&self.analysis)?,
        ))
    }
    fn finish(&self, source: &str, meta: &Value, mut report: String) -> Result<String> {
        report.push_str("RESULT: CANDIDATE GENERATED\n");
        write_text(&self.output_sv, source)?;
        write_json(&self.metadata, meta)?;
        write_text(&self.report, &report)?;
        Ok(report)
    }
}
