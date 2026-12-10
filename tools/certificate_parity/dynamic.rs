use super::*;
use serde_json::json;

const CERTS: [&str; 6] = [
    "shared_counter",
    "shared_counter_index_projection",
    "shared_counter_sync_exit",
    "shared_counter_terminal_hold",
    "observation_snapshot",
    "oe_recurrence",
];

pub(super) fn check(pair: &Pair) -> Result<()> {
    let py = pair.oracle.join("build");
    let rs = pair.native.join("build");
    for build in [&py, &rs] {
        let cert = build.join("generated_certificates");
        fs::create_dir_all(&cert)?;
        for name in [
            "control_factorization",
            "storage_relations",
            "observation_local_bit_elimination",
        ] {
            let file = format!("{name}.json");
            let p = pair.original.join("generated_certificates").join(&file);
            if p.exists() {
                fs::copy(p, cert.join(file))?;
            }
        }
    }
    let run = |reference, args: &[&str], success| {
        pair.call(
            reference,
            "generate_stage7_dynamic_certificates.py",
            "dynamic-certificates",
            true,
            args,
            success,
        )
    };
    let expected = run(true, &["--optional"], true)?;
    let actual = run(false, &["--optional"], true)?;
    const REPORT: &str = "stage7_generic_dynamic_certificate_report.json";
    assert_eq!(expected.stdout, actual.stdout);
    assert_eq!(fs::read(rs.join(REPORT))?, expected.stdout);
    same(&rs.join(REPORT), &py.join(REPORT))?;
    for name in CERTS {
        let rel = format!("generated_certificates/{name}.json");
        same(&rs.join(&rel), &py.join(rel))?;
    }
    if load(&rs.join(REPORT))?["dynamic_status"] == "N_A" {
        run(false, &[], false)?;
        return Ok(());
    }
    for (stage, completed) in [
        ("shared", json!(["shared_counter"])),
        (
            "snapshot",
            json!(["shared_counter", "observation_snapshot"]),
        ),
    ] {
        let out = run(false, &["--stop-after", stage], true)?;
        let msg: Value = serde_json::from_slice(&out.stdout)?;
        assert_eq!(msg["completed"], completed);
    }
    for (reference, build) in [(true, &py), (false, &rs)] {
        let cert = build.join("generated_certificates");
        let local = cert.join("observation_local_bit_elimination.json");
        let previous = fs::read(&local)?;
        write(&local, &json!({"results":[]}))?;
        let invoke = || -> Result<Value> {
            Ok(serde_json::from_slice(
                &run(reference, &["--optional"], true)?.stdout,
            )?)
        };
        assert_eq!(invoke()?["stopped_at"], "snapshot");
        run(reference, &[], false)?;
        fs::remove_file(&local)?;
        assert!(
            invoke()?["reason"]
                .as_str()
                .ok_or("missing reason")?
                .ends_with("observation_local_bit_elimination.json")
        );
        fs::write(local, previous)?;
        let path = build.join("semantic/legal_product.json");
        let mut table = load(&path)?;
        let shared = load(&cert.join("shared_counter.json"))?;
        let inc = shared["semantic_sources"]["increment_source"]
            .as_str()
            .ok_or("increment source")?;
        let columns = table["edge_tuple"].as_array().ok_or("edge tuple")?;
        let idx = columns
            .iter()
            .position(|v| v == inc)
            .ok_or("increment column")?;
        let next = columns
            .iter()
            .position(|v| v == &format!("next_{inc}"))
            .or_else(|| columns.iter().position(|v| v == "next_inc"))
            .ok_or("next increment column")?;
        let row = table["unique_edges"]
            .as_array_mut()
            .ok_or("unique edges")?
            .iter_mut()
            .find(|r| r[idx] == 1 && r[next] == 2)
            .ok_or("no reachable increment")?;
        row[next] = json!(3);
        write(&path, &table)?;
        run(reference, &["--optional"], false)?;
    }
    Ok(())
}
