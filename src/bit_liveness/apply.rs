//! Remove only the high suffix whose surviving next-state equations exclude the removed bits.
use super::*;
use crate::{event_sv::storage_comment, semantic_json::ints};
use regex::{Captures, Regex};
use std::fs;
#[derive(Parser)]
struct Apply {
    #[arg(long)]
    source_sv: PathBuf,
    #[arg(long)]
    analysis: PathBuf,
    #[arg(long)]
    source_storage_bits: i64,
    #[arg(long)]
    output_sv: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
fn pattern(p: String) -> Result<Regex> {
    Regex::new(&p).map_err(|e| e.to_string())
}
fn narrow(s: &mut String, row: &Value) -> Result<bool> {
    let rid = name(&row["register"])?;
    let r = regex::escape(rid);
    let old = int(&row["source_bits"])?;
    let new = int(&row["candidate_bits"])?;
    let removed = ints(&row["removed_high_bits"])?;
    if new < 1 || old <= new || removed.iter().copied().ne(new..old) {
        return Err(format!("invalid high suffix for {rid}"));
    }
    let old_hi = old - 1;
    let new_hi = new - 1;
    let decl = pattern(format!(r"logic\s+\[{old_hi}:0\]\s+r_{r}\s*;"))?;
    if !decl.is_match(s) {
        return Ok(false);
    }
    let selects = pattern(format!(r"\br_{r}\[(\d+)\]"))?;
    let vector = pattern(format!(r"\br_{r}\b"))?;
    for b in 0..new {
        let d = pattern(format!(r"(?s)assign\s+d_{r}\[{b}\]\s*=\s*(.*?);"))?;
        let rhs = d
            .captures(s)
            .ok_or_else(|| format!("FAIL missing d_{rid}[{b}]"))?;
        let rhs = &rhs[1];
        let reads: Set<_> = selects
            .captures_iter(rhs)
            .filter_map(|c| c[1].parse::<i64>().ok())
            .collect();
        if let Some(bit) = removed.iter().find(|b| reads.contains(b)) {
            return Err(format!("FAIL kept d_{rid}[{b}] reads removed bit {bit}"));
        }
        if vector.is_match(&selects.replace_all(rhs, "")) {
            return Err(format!(
                "FAIL kept d_{rid}[{b}] has whole-vector source reference"
            ));
        }
    }
    *s = decl
        .replace(s, regex::NoExpand(&format!("logic [{new_hi}:0] r_{rid};")))
        .into_owned();
    let nd = pattern(format!(r"wire\s+\[{old_hi}:0\]\s+d_{r}\s*;"))?;
    let span = nd
        .find(s)
        .ok_or_else(|| format!("FAIL d_{rid} declaration"))?
        .range();
    s.replace_range(span, &format!("wire [{new_hi}:0] d_{rid};"));
    for b in &removed {
        let eq = pattern(format!(r"(?m)^assign\s+d_{r}\[{b}\]\s*=.*?;\s*\n"))?;
        let span = eq
            .find(s)
            .ok_or_else(|| format!("FAIL remove d_{rid}[{b}]"))?
            .range();
        s.replace_range(span, "");
    }
    let reset = pattern(format!(r"(r_{r}\s*<=\s*){old}'d0\s*;"))?;
    let m = reset
        .captures(s)
        .ok_or_else(|| format!("FAIL zero reset for {rid}"))?;
    let val = format!("{}{new}'d0;", &m[1]);
    s.replace_range(m.get(0).unwrap().range(), &val);
    let alias = pattern(format!(r"wire\s+\[{old_hi}:0\]\s+(\w+)\s*=\s*r_{r}\s*;"))?;
    *s = alias
        .replace_all(s.as_str(), |m: &Captures| {
            format!(
                "wire [{old_hi}:0] {} = {{{}'d0, r_{rid}}};",
                &m[1],
                old - new
            )
        })
        .into_owned();
    let remaining: Set<_> = selects
        .captures_iter(s)
        .filter_map(|c| c[1].parse::<i64>().ok())
        .collect();
    if let Some(bit) = removed.iter().find(|b| remaining.contains(b)) {
        return Err(format!("FAIL remaining removed bit reference {rid}[{bit}]"));
    }
    Ok(true)
}
fn generate(mut s: String, analysis: &Value, before: i64) -> Result<(String, Value, String)> {
    let mut applied = Vec::new();
    let mut after = before;
    for row in items(&analysis["candidates"]) {
        if narrow(&mut s, row)? {
            after -= int(&row["source_bits"])? - int(&row["candidate_bits"])?;
            applied.push(row);
        }
    }
    let mut text = format!(
        "BIO2RTL DEAD HIGH-BIT ELISION\n{}\nstorage: {before} -> {after} bits\n",
        "=".repeat(88)
    );
    let mut meta = json!({"version":"dead-high-bit-elided-sv-v1","source_storage_bits":before,"candidate_storage_bits":after,"applied":applied});
    if applied.is_empty() {
        meta["n_a"] = true.into();
        meta["checks"] = json!(["no candidate applicable; identity transform"]);
        text.push_str("OPTIONAL RESULT: N/A\nidentity transform: PASS\n");
    } else {
        if let Some(plan) = storage_comment(&s, None) {
            s.replace_range(plan.span,&format!("// Physical storage plan: {} -> {after} bits via proof-backed state specialization + dead high-bit elision.",plan.original));
        }
        meta["checks"] = json!([
            "non-self semantic bit-support",
            "kept emitted next-state equations do not read removed bit",
            "zero-reset high suffix",
            "no explicit removed-bit references remain"
        ]);
        for c in applied {
            writeln!(
                text,
                "{}: {} -> {}",
                name(&c["register"])?,
                c["source_bits"],
                c["candidate_bits"]
            )
            .unwrap();
        }
    }
    text.push_str("RESULT: CANDIDATE GENERATED\n");
    Ok((s, meta, text))
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Apply::parse_from(argv);
    let source = fs::read_to_string(&a.source_sv)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (sv, meta, report) = generate(source, &read_json(&a.analysis)?, a.source_storage_bits)?;
    write_text(&a.output_sv, &sv)?;
    write_json(&a.metadata, &meta)?;
    write_text(&a.report, &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn high_suffix_needs_safe_feedback_and_zero_reset() {
        let row = json!({"register":"delay","source_bits":3,"candidate_bits":1,"removed_high_bits":[1,2]});
        let original = "logic [2:0] r_delay;\nwire [2:0] d_delay;\nassign d_delay[0] = r_delay[0];\nassign d_delay[1] = r_delay[0];\nassign d_delay[2] = r_delay[1];\nr_delay <= 3'd0;\nwire [2:0] shadow = r_delay;\n";
        let mut sv = original.to_owned();
        assert!(narrow(&mut sv, &row).unwrap());
        assert!(sv.contains("shadow = {2'd0, r_delay}"));
        for (old, bad, reason) in [
            (
                "d_delay[0] = r_delay[0]",
                "d_delay[0] = r_delay[2]",
                "reads removed bit 2",
            ),
            (
                "d_delay[0] = r_delay[0]",
                "d_delay[0] = r_delay",
                "whole-vector",
            ),
            ("3'd0", "3'd4", "zero reset"),
            (
                "shadow = r_delay",
                "shadow = r_delay[1]",
                "remaining removed bit",
            ),
        ] {
            assert!(
                narrow(&mut original.replace(old, bad), &row)
                    .unwrap_err()
                    .contains(reason)
            );
        }
    }
}
