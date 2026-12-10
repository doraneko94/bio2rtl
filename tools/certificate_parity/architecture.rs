use super::*;
use serde_json::json;

fn manager(build: &Path) -> Result<Value> {
    let mut report = load(&build.join("generic_pass_manager_report.json"))?;
    for row in report["passes"].as_array_mut().ok_or("missing passes")? {
        let row = row.as_object_mut().ok_or("invalid pass")?;
        let elapsed = row
            .remove("elapsed_s")
            .and_then(|v| v.as_f64())
            .ok_or("missing elapsed_s")?;
        if elapsed < 0. {
            return Err(format!(
                "{}: {} reported a negative duration ({elapsed}s)",
                build.display(),
                row["pass"]
            )
            .into());
        }
        if row["returncode"] != 0
            && row
                .remove("diagnostic_tail")
                .and_then(|v| v.as_str().map(str::to_owned))
                .is_none_or(|s| s.is_empty())
        {
            return Err("missing diagnostic on failed pass".into());
        }
    }
    Ok(report)
}

pub(super) fn check(pair: &Pair) -> Result<()> {
    let py = pair.oracle.join("build");
    let rs = pair.native.join("build");
    let stage = |reference, success| {
        pair.call(
            reference,
            "generate_architecture_certificates.py",
            "architecture-certificates",
            false,
            &[],
            success,
        )
    };
    let expected = stage(true, true)?;
    let cert = rs.join("generated_certificates");
    fs::create_dir_all(&cert)?;
    fs::write(cert.join("old.json"), r#"{"status":"PASS"}"#)?;
    assert_eq!(stage(false, true)?.stdout, expected.stdout);
    assert_eq!(
        fs::read(rs.join("stage6_certificate_generation_report.json"))?,
        expected.stdout
    );
    same(
        &rs.join("stage6_core_certificate_report.json"),
        &py.join("stage6_core_certificate_report.json"),
    )?;
    let proof = manager(&py)?;
    assert_eq!(manager(&rs)?, proof);
    assert!(!cert.join("old.json").exists());
    let fixed = load(&pair.original.join("semantic/phase40.ir.json"))?;
    if proof["certificate_hashes"]
        .get("shift_quotient.json")
        .is_some()
    {
        let preceding = load(&py.join("stage6_core_certificate_report.json"))?;
        let shift = load(&cert.join("shift_quotient.json"))?;
        let mut invalid = fixed.clone();
        invalid["predicate_basis"].as_array_mut().ok_or("predicate basis")?.push(json!({"id":"test_invalid_observation","expression":["UNKNOWN_OP",["REG",shift["shift_register"]]]}));
        for (reference, build) in [(true, &py), (false, &rs)] {
            write(&build.join("semantic/phase40.ir.json"), &invalid)?;
            stage(reference, false)?;
            let failed = manager(build)?;
            let passes = failed["passes"].as_array().ok_or("missing passes")?;
            let last = passes.last().ok_or("missing failed pass")?;
            assert_eq!(last["pass"], "legacy_stage6_core_bundle");
            assert_eq!(last["status"], "FAIL");
            assert_eq!(failed["status"], "FAIL");
            assert_eq!(
                failed["certificate_hashes"],
                passes[0]["output_certificate_hashes"]
            );
            for item in preceding["generated"]
                .as_array()
                .ok_or("missing core certificates")?
            {
                let name = item.as_str().ok_or("invalid certificate name")?;
                if name != "shift_quotient" {
                    assert!(
                        build
                            .join("generic_pass_work/01_legacy_stage6_core_bundle/certificates")
                            .join(format!("{name}.json"))
                            .is_file()
                    );
                    assert!(
                        !build
                            .join("generated_certificates")
                            .join(format!("{name}.json"))
                            .exists()
                    );
                }
            }
            assert!(
                !build
                    .join("generated_certificates/shift_quotient.json")
                    .exists()
            );
        }
    }
    if proof["applied"]
        .as_array()
        .ok_or("applied passes")?
        .contains(&json!("legacy_storage_relations_bundle"))
    {
        let relations = load(
            &pair
                .original
                .join("generated_certificates/storage_relations.json"),
        )?;
        let reg = &relations["gpio_mirror_fusion"]["history_capture_registers"][0];
        let mut broken = fixed;
        let rules = broken["update_rules"]
            .as_array_mut()
            .ok_or("update rules")?;
        let mut bad = rules
            .iter()
            .find(|v| v["target"] == *reg)
            .ok_or("missing history rule")?
            .clone();
        bad["event_class"] = json!("OTHER_EVENT");
        bad["source_transition_ids"] = json!([]);
        rules.push(bad);
        for (reference, build) in [(true, &py), (false, &rs)] {
            write(&build.join("semantic/phase40.ir.json"), &broken)?;
            let failed = pair.call(
                reference,
                "generate_storage_relations_certificate.py",
                "storage-relations",
                true,
                &[],
                false,
            )?;
            assert!(
                String::from_utf8_lossy(&failed.stderr)
                    .contains("structural mirror preservation failed")
            );
        }
    }
    Ok(())
}
