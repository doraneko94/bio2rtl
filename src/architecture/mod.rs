//! Run architectural refinements transactionally against the current semantic model.
mod certificates;
pub(crate) mod core;
pub(crate) mod custom;
pub(crate) mod inventory;
pub(crate) mod maturation;
pub(crate) mod observation_bits;
mod passes;
pub(crate) mod storage;
use crate::{build_cli, dynamic, file_hash::sha256, xschem::write_file};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::{fs, path::Path, time::Instant};

type Result<T> = std::result::Result<T, String>;
type Hashes = BTreeMap<String, String>;
enum Kind {
    ObservationBits,
    Core,
    Storage,
    Shared,
    Snapshot,
    Oe,
}
struct Pass {
    kind: Kind,
    name: &'static str,
    description: &'static str,
    optional: &'static [&'static str],
}

fn hashes(root: &Path) -> Result<Hashes> {
    fn walk(root: &Path, dir: &Path, out: &mut Hashes) -> Result<()> {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let p = entry.map_err(|e| e.to_string())?.path();
            if p.is_dir() {
                walk(root, &p, out)?;
            } else if p.is_file() {
                let name = p
                    .strip_prefix(root)
                    .map_err(|e| e.to_string())?
                    .to_string_lossy()
                    .into_owned();
                out.insert(name, sha256(&p).map_err(|e| e.to_string())?);
            }
        }
        Ok(())
    }
    let mut out = Hashes::new();
    if root.exists() {
        walk(root, root, &mut out)?;
    }
    Ok(out)
}
fn write_report(path: &Path, report: &Value) -> Result<String> {
    let text = serde_json::to_string_pretty(report).map_err(|e| e.to_string())? + "\n";
    write_file(path, &text)?;
    Ok(text)
}
fn tail(s: &str, n: usize) -> &str {
    s.char_indices()
        .rev()
        .nth(n.saturating_sub(1))
        .map_or(s, |(i, _)| &s[i..])
}

impl Pass {
    fn execute(
        &self,
        build: &Path,
        tx: &Path,
        sequence: &mut dynamic::ProofSequence,
    ) -> Result<String> {
        match self.kind {
            Kind::Core => core::prove(build, tx),
            Kind::Storage => storage::prove(build, tx),
            Kind::ObservationBits => observation_bits::prove(build, tx),
            Kind::Shared => sequence.prove(tx, "shared", false),
            Kind::Snapshot => sequence.prove(tx, "snapshot", false),
            Kind::Oe => sequence.prove(tx, "oe", false),
        }
    }
}
pub fn generate(root: &Path) -> Result<String> {
    let root = crate::project::absolute(root)?;
    let build = root.join("build");
    generate_in(&build, &mut dynamic::ProofSequence::new(&build))
}

pub(crate) fn generate_in(build: &Path, sequence: &mut dynamic::ProofSequence) -> Result<String> {
    let sem = build.join("semantic");
    let committed = build.join("generated_certificates");
    let work = build.join("generic_pass_work");
    let report = build.join("generic_pass_manager_report.json");
    let inputs = hashes(&sem)?;
    let mut authorities = BTreeMap::new();
    for (what, n) in [
        ("phase40_ir_sha256", "phase40.ir.json"),
        ("behavioral_quotient_sha256", "behavioral_quotient.json"),
        ("direct_fsm_sha256", "directfsm_table.json"),
        ("legal_product_sha256", "legal_product.json"),
        ("corrected_relation_sha256", "corrected_relation.json"),
    ] {
        authorities.insert(
            what,
            inputs
                .get(n)
                .ok_or_else(|| format!("missing fresh semantic artifact {n}"))?,
        );
    }
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let empty = work.join("empty");
    fs::create_dir_all(&empty).map_err(|e| e.to_string())?;
    build_cli::replace_directory(&empty, &committed)?;
    fs::remove_dir(&empty).map_err(|e| e.to_string())?;
    let pass_report = run_passes(
        passes::PASSES,
        &committed,
        &work,
        &report,
        &inputs,
        true,
        |pass, tx| Ok(native_status(pass.execute(build, tx, sequence))),
    )?;
    let actions = crate::semantic_json::items(&pass_report["passes"])
        .iter()
        .map(|row| json!({"pass":row["pass"],"action":row["action"],"status":row["status"]}))
        .collect::<Vec<_>>();
    let certs = certificates::discover(&committed)?;
    write_report(
        &build.join("stage6_certificate_generation_report.json"),
        &json!({"version":"bio2rtl-generic-architecture-certificates-g1-v1","status":"PASS","pre_generated_architecture_certificates_read":false,"semantic_authorities":authorities,
        "certificate_count":certs.found.len(),"schemas":certs.found.keys().collect::<Vec<_>>(),"certificate_audit":certs.audit,"pass_manager_report":"generic_pass_manager_report.json","pass_actions":actions}),
    )
}

trait PassInfo {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn failure_action(&self, message: &str) -> &'static str;
}

impl PassInfo for Pass {
    fn name(&self) -> &str {
        self.name
    }
    fn description(&self) -> &str {
        self.description
    }
    fn failure_action(&self, message: &str) -> &'static str {
        failure_action(self.optional, message)
    }
}

pub(crate) fn failure_action(patterns: &[impl AsRef<str>], message: &str) -> &'static str {
    if patterns
        .iter()
        .any(|pattern| message.contains(pattern.as_ref()))
    {
        "N_A"
    } else {
        "FAIL"
    }
}

fn native_status(result: Result<String>) -> (i32, String) {
    match result {
        Ok(_) => (0, String::new()),
        Err(error) => (1, error),
    }
}

fn run_passes<P: PassInfo>(
    passes: &[P],
    committed: &Path,
    work: &Path,
    report: &Path,
    inputs: &Hashes,
    fail_on_internal_error: bool,
    mut execute: impl FnMut(&P, &Path) -> Result<(i32, String)>,
) -> Result<Value> {
    let mut failed = Vec::new();
    let mut applied = Vec::new();
    let mut skipped = Vec::new();
    let mut rows = Vec::new();
    let mut before = hashes(committed)?;
    for (i, pass) in passes.iter().enumerate() {
        let tx = work
            .join(format!("{i:02}_{}", pass.name()))
            .join("certificates");
        build_cli::copy_tree(committed, &tx, false)?;
        let start = Instant::now();
        let (rc, diagnostic) = execute(pass, &tx)?;
        let elapsed = start.elapsed().as_secs_f64();
        let mut row = json!({"pass":pass.name(),"description":pass.description(),"returncode":rc,"elapsed_s":elapsed,"input_semantic_hashes":inputs,"input_certificate_hashes":before});
        let (status, action) = if rc == 0 {
            let after = hashes(&tx)?;
            let changed: Vec<_> = after
                .iter()
                .filter_map(|(k, v)| (before.get(k) != Some(v)).then_some(k))
                .collect();
            let action = if changed.is_empty() { "N_A" } else { "APPLIED" };
            row["changed_outputs"] = json!(changed);
            row["output_certificate_hashes"] = json!(after);
            if after != before {
                build_cli::replace_directory(&tx, committed)?;
                before = after;
            }
            ("PASS", action)
        } else {
            let action = pass.failure_action(&diagnostic);
            row["diagnostic_tail"] = json!(tail(&diagnostic, 8000));
            row["output_certificate_hashes"] = json!(before);
            row["changed_outputs"] = json!([]);
            (if action == "N_A" { "PASS" } else { "FAIL" }, action)
        };
        row["status"] = json!(status);
        row["action"] = json!(action);
        rows.push(row);
        if status == "FAIL" && fail_on_internal_error {
            write_report(
                report,
                &json!({"version":"bio2rtl-generic-pass-manager-v1","status":"FAIL","passes":rows,"semantic_hashes":inputs,"certificate_hashes":before}),
            )?;
            return Err(format!(
                "generic pass {} failed internally\n{}",
                pass.name(),
                tail(&diagnostic, 4000)
            ));
        }
        if action == "APPLIED" {
            applied.push(pass.name());
        } else if action == "N_A" {
            skipped.push(pass.name());
        } else {
            failed.push(pass.name());
        }
    }
    let result = json!({"version":"bio2rtl-generic-pass-manager-v1","status":"PASS","passes":rows,"semantic_hashes":inputs,"certificate_hashes":before,"applied":applied,"not_applicable":skipped,"failed":failed});
    write_report(report, &result)?;
    Ok(result)
}

#[cfg(test)]
mod release_tests {
    use super::*;

    #[test]
    fn release_regression_logic_pass_manager_protects_committed_proofs() {
        let temp = crate::build_cli::TempDir::new(&std::env::temp_dir()).unwrap();
        let root = &temp.path;
        let certs = root.join("certificates");
        let work = root.join("transactions");
        fs::create_dir_all(&certs).unwrap();
        fs::create_dir_all(&work).unwrap();
        let sem = root.join("semantic");
        fs::create_dir_all(&sem).unwrap();
        fs::write(sem.join("authority.json"), "{\"semantic\":\"dummy\"}\n").unwrap();
        let inputs = hashes(&sem).unwrap();
        let anchor = certs.join("anchor.json");
        fs::write(&anchor, "{\"status\":\"PASS\",\"kind\":\"anchor\"}\n").unwrap();
        let expected = hashes(&certs).unwrap();
        let report = root.join("report.json");
        let pass = Pass {
            kind: Kind::Core,
            name: "intentional_na",
            description: "",
            optional: &["canonical elimination ambiguity"],
        };
        for (diagnostic, status, action) in [
            ("canonical elimination ambiguity: []", "PASS", "N_A"),
            ("unexpected internal bug", "FAIL", "FAIL"),
        ] {
            let result = run_passes(
                std::slice::from_ref(&pass),
                &certs,
                &work,
                &report,
                &inputs,
                true,
                |_, tx| {
                    fs::write(tx.join("anchor.json"), "partial result").unwrap();
                    Ok((1, diagnostic.into()))
                },
            );
            assert_eq!(result.is_ok(), status == "PASS");
            let logged: Value = crate::xschem::read_json(&report).unwrap();
            assert_eq!(logged["status"], status);
            assert_eq!(logged["passes"][0]["action"], action);
            assert_eq!(hashes(&certs).unwrap(), expected);
        }
        println!("GENERIC_PASS_MANAGER_OPTIONALITY_TEST: PASS");
    }
}
