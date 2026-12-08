//! Collect proven semantic stages and publish the relation used for circuit recovery.
use crate::event_relation::{write_json, write_text};
use crate::production::{Options, Runner};
use crate::xschem::read_json;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, String>;

pub(crate) fn hash(path: &Path) -> Result<String> {
    crate::file_hash::sha256(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn latest<'a>(manifest: &'a Value, stage: &str) -> Result<&'a Value> {
    let row = manifest["stages"]
        .as_array()
        .and_then(|rows| rows.iter().rev().find(|r| r["stage"] == stage))
        .ok_or_else(|| format!("missing frontend stage {stage}"))?;
    if row.get("status").is_some_and(|s| s != "PASS")
        || (row.get("status").is_none() && row["cached"] != true)
    {
        return Err(format!("frontend stage {stage} not PASS"));
    }
    Ok(row)
}

fn artifact(manifest: &Value, stage: &str, file: &str) -> Result<PathBuf> {
    latest(manifest, stage)?["outputs"][file]["path"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| format!("missing {stage} output {file}"))
}

fn copy(src: &Path, dst: &Path) -> Result<()> {
    fs::copy(src, dst)
        .map(|_| ())
        .map_err(|e| format!("{} -> {}: {e}", src.display(), dst.display()))
}

fn canonicalize(phase: &mut Value) -> Result<()> {
    phase
        .as_object_mut()
        .ok_or("invalid phase40 IR")?
        .remove("production_stage_metadata");
    if let Some(guard) = phase
        .get_mut("semantic_guard_minimization")
        .and_then(Value::as_object_mut)
    {
        guard.remove("joint_control_domain_stage_separate");
    }
    let version = phase["version"].as_str().unwrap_or_default();
    if !version.contains("+derived-state-v1") {
        if !version.contains("+semguard-v1") {
            return Err(format!("unexpected phase40 version {version}"));
        }
        phase["version"] = json!(version.replace("+semguard-v1", "+derived-state-v1+semguard-v1"));
    }
    Ok(())
}

fn promote(build: &Path, out: &Path, product: &Path) -> Result<()> {
    let phase: Value = read_json(product)?;
    let legal = out.join("legal_product.json");
    let proof = out.join("counter_ownership_proof.json");
    let report = out.join("counter_ownership_proof.txt");
    let log = build.join("legal_product_stdout.txt");
    let errors = build.join("legal_product_stderr.txt");
    write_text(&errors, "")?;
    if phase["proof_model"] == "RECOVERED_PHASE_AUTOMATON_PLUS_QUALIFIED_EDGE_STABILITY" {
        let paths = crate::counter_ownership::Paths {
            direct_table: out.join("directfsm_table.json"),
            quotient: out.join("behavioral_quotient.json"),
            ir: out.join("phase40.ir.json"),
            legal_phase_product: product.into(),
            output: proof.clone(),
            report,
            edge_cache: Some(legal.clone()),
        };
        let inputs = paths.fingerprints()?;
        if legal.is_file()
            && read_json::<Value>(&proof)
                .is_ok_and(|p| p["result"] == "PASS" && p["inputs"] == inputs)
        {
            return write_text(&log, "counter ownership proof: CACHE PASS\n");
        }
        match crate::counter_ownership::prove(&paths, &phase, inputs) {
            Ok(text) => write_text(&log, &text),
            Err(e) => {
                write_text(&log, "")?;
                write_text(&errors, &e)?;
                Err(e)
            }
        }
    } else {
        copy(product, &legal)?;
        write_json(
            &proof,
            &json!({"version":"generic-counter-ownership-n-a-v1","result":"PASS","n_a":true,
            "n_a_reason":"stage24 legal product has no I2C-style framed counter topology",
            "legal_product_proof_model":phase["proof_model"],"legal_product_sha256":hash(&legal)?}),
        )?;
        write_text(
            &report,
            "GENERIC COUNTER OWNERSHIP\nOPTIONAL RESULT: N/A\nRESULT: PASS\n",
        )?;
        write_text(&log, "generic stage24 legal product promoted: PASS\n")
    }
}

fn publish(build: &Path, dis: &Path, manifest: &Value) -> Result<String> {
    let out = build.join("semantic");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    for stage in [
        "frontend",
        "corrected_relation_verify",
        "derived47_verify",
        "exprmin44_verify",
        "joint44_verify",
        "quotient44",
        "direct_table44",
        "legal_phase_product",
        "phase40_apply",
    ] {
        latest(manifest, stage)?;
    }
    for (stage, source, dest) in [
        (
            "corrected_relation_verify",
            "corrected.json",
            "corrected_relation.json",
        ),
        ("quotient44", "quotient.json", "behavioral_quotient.json"),
        (
            "direct_table44",
            "direct_table.json",
            "directfsm_table.json",
        ),
        ("phase40_apply", "phase40.ir.json", "phase40.raw.json"),
        ("phase40_apply", "phase40.sv", "phase40.sv"),
        (
            "derived47_apply",
            "derived47.json",
            "directed_reference_ir.json",
        ),
    ] {
        copy(&artifact(manifest, stage, source)?, &out.join(dest))?;
    }
    let raw = out.join("phase40.raw.json");
    let canonical = out.join("phase40.ir.json");
    let original: Value = read_json(&raw)?;
    let mut phase = original.clone();
    canonicalize(&mut phase)?;
    let unchanged = ["update_rules", "storage_optimization", "predicate_basis"]
        .iter()
        .all(|&k| phase.get(k) == original.get(k));
    if !unchanged {
        return Err("phase40 canonicalization changed the relation".into());
    }
    write_json(&canonical, &phase)?;
    promote(
        build,
        &out,
        &artifact(manifest, "legal_phase_product", "legal_phase.json")?,
    )?;
    let report = json!({"status":"PASS","version":"bio2rtl-v17-stage5-semantic-frontend-v1",
        "input_dis_sha256":hash(dis)?,"corrected_relation_sha256":hash(&out.join("corrected_relation.json"))?,
        "behavioral_quotient_sha256":hash(&out.join("behavioral_quotient.json"))?,
        "directfsm_sha256":hash(&out.join("directfsm_table.json"))?,
        "phase40_raw_sha256":hash(&raw)?,"phase40_canonical_sha256":hash(&canonical)?,
        "legal_product_sha256":hash(&out.join("legal_product.json"))?,
        "phase40_relation_unchanged_by_canonicalization":unchanged,
        "runner_patch":"quotient44 consumes complete exprmin44 relation rather than sparse joint44",
        "pre_generated_phase40_input_read":false});
    write_json(&build.join("stage5_semantic_report.json"), &report)?;
    Ok(format!("{report:#}\n"))
}

pub(crate) fn run(root: &Path, binary: &Path) -> Result<String> {
    let dis = crate::project::workspace_dis(root)?;
    let build = root.join("build");
    let work = build.join("semantic_frontend_work");
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let runner = Runner::new(binary)?;
    let mut log = String::new();
    let stop = "phase40_apply";
    let options = Options {
        dis: dis.clone(),
        workdir: work.clone(),
        output: work.join("semantic_stage.sv"),
        timeout: 600.0,
        stop_after: Some(stop.into()),
    };
    let result = runner.run(&options, &mut log);
    write_text(&build.join("semantic_frontend_stdout.txt"), &log)?;
    write_text(
        &build.join("semantic_frontend_stderr.txt"),
        result.as_ref().err().map(String::as_str).unwrap_or(""),
    )?;
    result.map_err(|e| format!("semantic frontend failed at {stop}: {e}"))?;
    publish(&build, &dis, &read_json(&work.join("manifest.json"))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_the_last_verified_stage_or_verified_cache_hit() {
        for row in [
            json!({"stage":"verify","status":"FAIL"}),
            json!({"stage":"verify","cached":false}),
            json!({"stage":"verify","status":null,"cached":true}),
        ] {
            let manifest = json!({"stages":[{"stage":"verify","status":"PASS"},row]});
            assert!(latest(&manifest, "verify").is_err());
        }
        assert!(
            latest(
                &json!({"stages":[{"stage":"verify","cached":true}]}),
                "verify"
            )
            .is_ok()
        );
    }
    #[test]
    fn canonicalizes_only_lineage_and_handles_missing_optional_metadata() {
        let original = json!({"update_rules":[1],"storage_optimization":{"register_storage":[]},"version":"test+semguard-v1"});
        let mut ir = original.clone();
        canonicalize(&mut ir).unwrap();
        ir["version"] = original["version"].clone();
        assert_eq!(ir, original);
        ir["version"] = json!("unknown");
        assert!(canonicalize(&mut ir).is_err());
    }
}
