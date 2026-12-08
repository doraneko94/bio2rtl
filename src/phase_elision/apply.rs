use super::{Map, Result, json, name, python_value, quoted_name};
use crate::event_relation::{write_json, write_text};
use crate::semantic_json::{array, int, truthy};
use crate::xschem::read_json;
use clap::Parser;
use indexmap::IndexMap;
use regex::{NoExpand, Regex};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{ffi::OsString, fmt::Write, fs, path::PathBuf};

type Replacements = IndexMap<String, IndexMap<String, Value>>;

#[derive(Deserialize, Serialize)]
struct Candidate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    predicate_replacements: Option<Replacements>,
    #[serde(flatten)]
    fields: Map<String, Value>,
}
impl Candidate {
    fn reg(&self) -> Result<&str> {
        self.fields
            .get("register")
            .ok_or_else(|| "missing candidate register".into())
            .and_then(name)
    }
    fn replacements(&self) -> Result<&Replacements> {
        self.predicate_replacements
            .as_ref()
            .ok_or_else(|| "missing predicate replacements".into())
    }
}

#[derive(Deserialize)]
struct Analysis {
    #[serde(default)]
    candidates: Vec<Candidate>,
    #[serde(default = "empty_object")]
    legal_product: Value,
}
fn empty_object() -> Value {
    json!({})
}

#[derive(Parser)]
struct Arguments {
    #[arg(long)]
    source_sv: PathBuf,
    #[arg(long)]
    storage_ir: PathBuf,
    #[arg(long)]
    analysis: PathBuf,
    #[arg(long)]
    output_sv: PathBuf,
    #[arg(long)]
    output_ir: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
fn pattern(s: &str) -> Result<Regex> {
    Regex::new(s).map_err(|e| e.to_string())
}
fn replace_predicates(text: &mut String, c: &Candidate) -> Result<()> {
    for (pid, r) in c.replacements()? {
        let value = match r.get("kind").and_then(Value::as_str) {
            Some("CONST") => {
                if r.get("constant").map(int).transpose()?.unwrap_or(0) != 0 {
                    "1'b1".into()
                } else {
                    "1'b0".into()
                }
            }
            Some("PRED") => {
                let other = r
                    .get("predicate")
                    .and_then(Value::as_str)
                    .ok_or("missing replacement predicate")?;
                let prefix = if r.get("invert").is_some_and(truthy) {
                    "~"
                } else {
                    ""
                };
                format!("{prefix}pred_{other}")
            }
            _ => return Err("invalid replacement kind".into()),
        };
        let re = pattern(&format!(r"assign\s+pred_{}\s*=\s*.*?;", regex::escape(pid)))?;
        let m = re
            .find(text)
            .ok_or_else(|| format!("FAIL predicate assignment not found: {pid}"))?;
        text.replace_range(m.range(), &format!("assign pred_{pid} = {value};"));
    }
    Ok(())
}
fn remove_storage(text: &mut String, reg: &str) -> Result<()> {
    let r = regex::escape(reg);
    for s in [
        format!(r"(?m)^logic\s+\[0:0\]\s+r_{r};\s*\n"),
        format!(r"(?m)^wire\s+\[0:0\]\s+d_{r};\s*\n"),
        format!(r"(?m)^assign\s+d_{r}\[0\]\s*=.*?;\s*\n"),
        format!(r"(?m)^\s*r_{r}\s*<=\s*[^;]+;\s*\n"),
        format!(r"(?m)^wire\s+\[[^\]]+\]\s+\w+\s*=\s*r_{r};\s*\n"),
    ] {
        let re = pattern(&s)?;
        if re.is_match(text) {
            *text = re.replace_all(text, NoExpand("")).into_owned();
        }
    }
    for (prefix, detail) in [("r", ""), ("d", "d ")] {
        let re = pattern(&format!(r"\b{prefix}_{r}\b"))?;
        if re.is_match(text) {
            let hits = text
                .lines()
                .filter(|line| re.is_match(line))
                .take(8)
                .collect::<Vec<_>>();
            return Err(format!(
                "FAIL remaining {detail}references for {reg}: {hits:?}"
            ));
        }
    }
    Ok(())
}
fn replacement_text(replacements: &Replacements) -> String {
    let fields = replacements
        .iter()
        .map(|(id, r)| {
            let literals = r
                .iter()
                .map(|(k, v)| format!("{}: {}", quoted_name(k), python_value(v)))
                .collect::<Vec<_>>()
                .join(", ");
            format!("{}: {{{literals}}}", quoted_name(id))
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("{{{fields}}}")
}

pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Arguments::parse_from(args);
    let mut text = fs::read_to_string(&a.source_sv)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut ir: Value = read_json(&a.storage_ir)?;
    let analysis: Analysis = read_json(&a.analysis)?;
    let storage = &mut ir["storage_optimization"];
    let old = int(&storage["natural_storage_bits"])?;
    let mut selected = Vec::new();
    if !analysis.candidates.is_empty() {
        let plans = array(&storage["register_storage"])?
            .iter()
            .map(|p| Ok((name(&p["register"])?, p)))
            .collect::<Result<Map<_, _>>>()?;
        for c in &analysis.candidates {
            let r = c.reg()?;
            if let Some(plan) = plans.get(r)
                && plan.get("storage_bits").map(int).transpose()?.unwrap_or(0) == 1
            {
                if c.fields.get("outcome_readers").is_some_and(truthy) {
                    return Err(format!("FAIL {r}: outcome readers present"));
                }
                selected.push(c);
            }
        }
    }

    let mut report = format!(
        "BIO2RTL PHASE-LOCAL STATE-ELIDED CANDIDATE\n{}\n",
        "=".repeat(96)
    );
    let meta = if selected.is_empty() {
        report.push_str("candidate                : N/A\nsemantic/storage rewrite : NONE\nRESULT                   : PASS / N_A\n");
        json!({"version":"phase-local-state-elided-candidate-v2","status":"N_A","source_storage_bits":old,"candidate_storage_bits":old,
               "removed_registers":[],"candidates":[],"proof_model":analysis.legal_product})
    } else {
        for c in &selected {
            replace_predicates(&mut text, c)?;
        }
        let removed = selected
            .iter()
            .map(|c| c.reg())
            .collect::<Result<Vec<_>>>()?;
        for reg in &removed {
            remove_storage(&mut text, reg)?;
        }
        let bits = old - removed.len() as i64;
        storage["natural_storage_bits"] = json!(bits);
        for row in storage["register_storage"]
            .as_array_mut()
            .ok_or("invalid storage rows")?
        {
            if let Some(i) = removed.iter().position(|&r| row["register"] == r) {
                row["storage_bits"] = json!(0);
                row["storage_kind"] = json!("PHASE_LOCAL_ELIDED");
                row["phase_local_elision"] = json!(selected[i].replacements()?);
            }
        }
        let notes = ir
            .as_object_mut()
            .ok_or("storage IR must be an object")?
            .entry("notes")
            .or_insert_with(|| json!([]));
        notes.as_array_mut().ok_or("invalid IR notes")?.push(json!("Phase-local state-elision annotations are proof-derived from the legal sampled-I2C consumer contexts; eliminated registers have no non-self outcome readers."));
        let comment = pattern(r"// Physical storage plan: \d+ -> \d+ bits[^\n]*")?;
        text=comment.replace(&text,NoExpand(&format!("// Physical storage plan: {old} -> {bits} bits via proof-backed phase-local state elision."))).into_owned();
        writeln!(
            report,
            "storage                 : {old} -> {bits} bits\nremoved registers       : {}",
            removed.join(",")
        )
        .unwrap();
        for c in &selected {
            writeln!(
                report,
                "  {}: {}",
                c.reg()?,
                replacement_text(c.replacements()?)
            )
            .unwrap();
        }
        report.push_str("\nNo register name is selected by the builder; all removals come from the proof-backed analyzer output.\nRESULT: CANDIDATE GENERATED\n");
        json!({"version":"phase-local-state-elided-candidate-v1","source_storage_bits":old,"candidate_storage_bits":bits,
               "removed_registers":removed,"candidates":selected,"proof_model":analysis.legal_product})
    };
    write_text(&a.output_sv, &text)?;
    write_json(&a.output_ir, &ir)?;
    write_json(&a.metadata, &meta)?;
    write_text(&a.report, &report)?;
    Ok(report)
}
