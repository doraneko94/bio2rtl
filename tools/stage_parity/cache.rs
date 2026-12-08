use super::*;

pub(super) fn check(run: &Runner, second: &Path) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dis = repo.join("examples/clock_divider_by4/clock_divider_by4.dis");
    assert_ne!(
        bio2rtl::file_hash::sha256(&run.binary)?,
        bio2rtl::file_hash::sha256(second)?
    );
    for wrapper in [true, false] {
        let work = run.work.join(if wrapper {
            "wrapped-cache"
        } else {
            "native-cache"
        });
        let mut fingerprints = Map::new();
        let mut previous = Map::new();
        for binary in [
            None,
            Some(run.binary.as_path()),
            Some(second),
            Some(second),
            Some(run.binary.as_path()),
            None,
        ] {
            let mut cmd = match binary {
                None => {
                    let mut c = Command::new(&run.python);
                    c.arg(
                        run.reference
                            .join("semantic_frontend/tools/run_bio2rtl_production.py"),
                    )
                    .env_remove("BIO2RTL_RUST_FRONTEND")
                    .env("PYTHONPATH", run.reference.join("semantic_frontend"));
                    c
                }
                Some(b) if wrapper => {
                    let mut c = Command::new(&run.python);
                    c.arg(repo.join("semantic_frontend/tools/run_bio2rtl_production.py"))
                        .env("BIO2RTL_RUST_FRONTEND", b);
                    c
                }
                Some(b) => {
                    let mut c = Command::new(b);
                    c.arg("production");
                    c
                }
            };
            // The Python runner starts its frontend with python -m bio2rtl.cli.
            let result = cmd
                .current_dir(run.reference.join("semantic_frontend"))
                .env("PYTHONHASHSEED", "0")
                .arg("--dis")
                .arg(&dis)
                .arg("--workdir")
                .arg(&work)
                .arg("--output")
                .arg(work.join("result.sv"))
                .args(["--stop-after", "phase40_apply"])
                .output()?;
            if !result.status.success() {
                return Err(format!(
                    "cache replay failed: {}",
                    String::from_utf8_lossy(&result.stderr)
                )
                .into());
            }
            let manifest = load(&work.join("manifest.json"))?;
            for tool in &TOOLS {
                let row = manifest["stages"]
                    .as_array()
                    .ok_or("missing stages")?
                    .iter()
                    .find(|r| r["stage"] == tool.stage[3..])
                    .ok_or("missing cached stage")?;
                let f = row["fingerprint"].as_str().ok_or("missing fingerprint")?;
                let key = (binary, tool.command);
                if let Some(saved) = fingerprints.get(&key) {
                    assert_eq!(row["cached"], true);
                    assert_eq!(f, saved);
                } else {
                    assert_ne!(row["cached"], true);
                    assert!(!fingerprints.values().any(|s| s == f));
                    fingerprints.insert(key, f.to_owned());
                }
                let output: Map<_, _> = row["outputs"]
                    .as_object()
                    .ok_or("missing outputs")?
                    .iter()
                    .map(|(k, v)| (k.clone(), v["sha256"].clone()))
                    .collect();
                assert_eq!(
                    previous
                        .entry(tool.command)
                        .or_insert_with(|| output.clone()),
                    &output
                );
            }
        }
    }
    println!("Behavioral proof cache: both Rust executables and Python PASS");
    Ok(())
}
