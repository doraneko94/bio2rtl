//! Remove unused generated action, enable and predicate wires after phase elision.
use crate::event_relation::{write_json, write_text};
use clap::Parser;
use regex::{Captures, Regex};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    fs,
    path::PathBuf,
    sync::LazyLock,
};

const NAME: &str = r"(?:act_A\d+|en_E\d+|pred_B\d+)";
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"\b{NAME}\b")).unwrap());
fn line(prefix: &str, suffix: &str) -> Regex {
    Regex::new(&format!(r"(?m)^{prefix}\s+({NAME}){suffix}")).unwrap()
}
static DECLARED: LazyLock<Regex> = LazyLock::new(|| line("logic", r"\s*;\s*$"));
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| line("assign", r"\s*=.*?;\s*$"));
static REMOVE_DECL: LazyLock<Regex> = LazyLock::new(|| line("logic", r"\s*;\s*\n"));
static REMOVE_ASSIGN: LazyLock<Regex> = LazyLock::new(|| line("assign", r"\s*=.*?;\s*\n"));

fn filter(source: &str, dead: &Set<String>, regex: &Regex) -> String {
    regex
        .replace_all(source, |m: &Captures<'_>| {
            if dead.contains(&m[1]) {
                String::new()
            } else {
                m[0].into()
            }
        })
        .into_owned()
}

fn eliminate(mut source: String) -> (String, Vec<String>, usize, Map<String, usize>) {
    let mut removed = Vec::new();
    let mut rounds = 0;
    loop {
        let mut counts = Map::new();
        for v in TOKEN.find_iter(&source) {
            *counts.entry(v.as_str()).or_insert(0usize) += 1;
        }
        let declared: Set<_> = DECLARED
            .captures_iter(&source)
            .map(|c| c.get(1).unwrap().as_str())
            .collect();
        let dead: Set<String> = ASSIGNED
            .captures_iter(&source)
            .filter_map(|m| {
                let v = m.get(1)?.as_str();
                (counts.get(v) == Some(&2) && declared.contains(v)).then(|| v.into())
            })
            .collect();
        if dead.is_empty() {
            let remaining = ["act_A", "en_E", "pred_B"]
                .into_iter()
                .map(|p| (p.into(), counts.keys().filter(|n| n.starts_with(p)).count()))
                .collect();
            return (source, removed, rounds, remaining);
        }
        source = filter(&source, &dead, &REMOVE_DECL);
        source = filter(&source, &dead, &REMOVE_ASSIGN);
        removed.extend(dead);
        rounds += 1;
    }
}

#[derive(Parser)]
struct Args {
    #[arg(long)]
    source: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    meta: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> Result<String, String> {
    let a = Args::parse_from(args);
    let raw = fs::read(&a.source).map_err(|e| format!("{}: {e}", a.source.display()))?;
    let text = std::str::from_utf8(&raw)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (output, removed, rounds, left) = eliminate(text);
    let report = format!(
        "BIO2RTL GENERATED DECODE DCE\n{}\nsource bytes: {}\noutput bytes: {}\nrounds: {rounds}\nremoved: {}\nremaining: {{'act_A': {}, 'en_E': {}, 'pred_B': {}}}\nRESULT: PASS\n",
        "=".repeat(88),
        raw.len(),
        output.len(),
        removed.len(),
        left["act_A"],
        left["en_E"],
        left["pred_B"]
    );
    write_text(&a.output, &output)?;
    write_json(
        &a.meta,
        &json!({"version":"generated-decode-dce-v1","source_sha256":format!("{:x}",Sha256::digest(&raw)),"output_sha256":format!("{:x}",Sha256::digest(output.as_bytes())),"rounds":rounds,"removed_count":removed.len(),"removed":removed,"remaining":left,"result":"PASS"}),
    )?;
    write_text(&a.report, &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unused_fanout_is_removed_in_ordered_rounds() {
        let code = "logic act_A1;\nassign act_A1 = pred_B3;\nlogic pred_B3;\nassign pred_B3 = 1;\nlogic en_E4;\nassign en_E4 = 0;\noutput wire y = en_E4;\n";
        let (out, removed, n, left) = eliminate(code.into());
        assert_eq!(n, 2);
        assert_eq!(removed, ["act_A1", "pred_B3"]);
        assert_eq!(left["en_E"], 1);
        assert_eq!(
            out,
            "logic en_E4;\nassign en_E4 = 0;\noutput wire y = en_E4;\n"
        );
    }
}
