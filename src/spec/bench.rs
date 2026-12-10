//! Import a finite, instrumented firmware observation independently of modeled rates.
use super::*;
use sha2::{Digest, Sha256};

pub(super) fn observation(path: &Path, machine: &str) -> Result<Value> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let result: Value = serde_json::from_slice(&fs::read(path)?)?;
    let field = |key: &str| result[key].as_str().ok_or("missing bench field");
    let manifest_path = dir.join(field("manifest")?);
    let image: Value = serde_json::from_slice(&fs::read(&manifest_path)?)?;
    let firmware = manifest_path
        .parent()
        .unwrap()
        .join(image["firmware"].as_str().ok_or("missing UF2")?);
    let digest = |p: &Path| -> Result<String> { Ok(format!("{:x}", Sha256::digest(fs::read(p)?))) };
    if result["schema"] != "bio2spec-bench-v1"
        || image["schema"] != "bio2spec-bench-image-v1"
        || field("machine_sha256")? != machine
        || image["machine_sha256"] != machine
        || field("firmware_sha256")? != digest(&firmware)?
        || image["firmware_sha256"] != result["firmware_sha256"]
        || field("capture_sha256")? != digest(&dir.join(field("decoded_capture")?))?
    {
        return Err(
            "Bench evidence does not match the listing, captured data or instrumented UF2".into(),
        );
    }
    let value = |key: &str| result[key].as_u64().ok_or("missing numeric observation");
    let intervals = &result["observed_inter_marker_ns"];
    let gap = intervals[1].as_u64().ok_or("missing observed interval")?;
    let samples = value("samples")?;
    let mismatches = value("mismatches")?;
    let limit = value("max_gap_ns")?;
    let pass = mismatches == 0 && gap <= limit;
    if samples < 2
        || mismatches > samples
        || limit == 0
        || value("resolution_ns")? == 0
        || field("instrument")?.trim().is_empty()
        || intervals[0].as_u64().is_none_or(|lo| lo == 0 || lo > gap)
        || result["status"] != if pass { "PASS" } else { "FAIL" }
    {
        return Err("Inconsistent finite test observation".into());
    }
    Ok(
        json!({"source":"Operator-supplied capture and instrument metadata","scope":"Only the instrumented firmware, tested stimulus, marker interval and wiring","board":image["board"],"method":image["method"],
        "record":result,"guaranteed_hz":null}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_is_bound_to_its_machine_and_instrumented_firmware() {
        let temp = crate::build_cli::TempDir::new(&std::env::temp_dir()).unwrap();
        let d = &temp.path;
        fs::write(d.join("instrument.uf2"), b"test image").unwrap();
        fs::write(d.join("capture.csv"), b"synthetic test capture").unwrap();
        let hash = |data: &[u8]| format!("{:x}", Sha256::digest(data));
        let h = hash(b"test image");
        let record = d.join("result.json");
        fs::write(d.join("manifest.json"),json!({"schema":"bio2spec-bench-image-v1","board":"pico","method":"test","machine_sha256":"source","firmware":"instrument.uf2","firmware_sha256":h}).to_string()).unwrap();
        let mut test = json!({"schema":"bio2spec-bench-v1","status":"PASS","manifest":"manifest.json","decoded_capture":"capture.csv","machine_sha256":"source","firmware_sha256":h,"capture_sha256":hash(b"synthetic test capture"),"instrument":"test-only fixture","resolution_ns":1,"samples":2,"mismatches":0,"max_gap_ns":10,"observed_inter_marker_ns":[10,10]});
        fs::write(&record, test.to_string()).unwrap();
        assert!(observation(&record, "source").is_ok());
        assert!(observation(&record, "other source").is_err());
        test["mismatches"] = 1.into();
        fs::write(&record, test.to_string()).unwrap();
        assert!(observation(&record, "source").is_err());
        test["status"] = "FAIL".into();
        fs::write(&record, test.to_string()).unwrap();
        assert!(observation(&record, "source").is_ok());
        fs::write(d.join("instrument.uf2"), b"new build").unwrap();
        assert!(observation(&record, "source").is_err());
    }
}
