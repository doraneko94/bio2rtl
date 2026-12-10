//! Replay optional storage passes on the complete I²C relation from the frozen release archive.
use super::{PythonOutputs, Result, StageManifest, check_hash, load};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Deserialize)]
struct Plan {
    stage: Vec<Stage>,
}
#[derive(Deserialize)]
struct Stage {
    id: String,
    tool: String,
    inputs: BTreeMap<String, String>,
    args: Vec<String>,
    outputs: Vec<String>,
}
type Files = BTreeMap<String, PathBuf>;

fn replay(
    bin: &Path,
    source: &Path,
    temp: &Path,
    selection: &str,
    stages: &[Stage],
    expected: &BTreeMap<String, String>,
) -> Result<()> {
    let manifest: StageManifest = load(&source.join("semantic_frontend_work/manifest.json"))?;
    let mut files = Files::new();
    for stage in &manifest.stages {
        let dir = stage.directory(source)?;
        for name in stage.outputs.keys() {
            files.insert(format!("{}/{name}", stage.stage), dir.join(name));
        }
    }
    // These tests use the original full-width IR and its RTL before phase-local elision.
    // Both are already present in the fixed Python archive.
    for (alias, input) in [
        ("phase40_apply/phase40.sv", "joint44_emit/joint44.sv"),
        ("phase40_apply/phase40.ir.json", "joint44/joint44.json"),
    ] {
        files.insert(alias.into(), files.get(input).ok_or(input)?.clone());
    }
    for (alias, file) in [
        (
            "protocol_counter_proof/proof.json",
            "counter_ownership_proof.json",
        ),
        ("protocol_counter_proof/edges.json", "legal_product.json"),
    ] {
        files.insert(alias.into(), source.join("semantic").join(file));
    }
    for stage in stages {
        if stage.id == "protocol_counter_proof" {
            continue;
        }
        let dest = temp.join(selection).join(&stage.id);
        fs::create_dir_all(&dest)?;
        let mut command = Command::new(bin);
        command
            .arg(&stage.tool)
            .current_dir(&dest)
            .env("PATH", temp.join("no-executables"))
            .env("BIO2RTL_PYTHON", temp.join("no-python"));
        let structural = matches!(stage.id.as_str(), "structural_raw" | "structural_strict");
        for (i, arg) in stage.args.iter().enumerate() {
            let previous = i
                .checked_sub(1)
                .and_then(|j| stage.args.get(j))
                .map(String::as_str);
            let value: OsString = if previous == Some("--recommendation") {
                selection.into()
            } else if previous == Some("--source-storage-bits") {
                let meta: Value = load(&files["protocol33_apply/meta.json"])?;
                meta["candidate_storage_bits"]
                    .as_i64()
                    .ok_or("expected a shared-counter candidate")?
                    .to_string()
                    .into()
            } else if let Some(input) = arg.strip_prefix('@') {
                let key = if stage.id == "corr39_verify" && input == "complete_ir" {
                    "complete44/complete44.json"
                } else {
                    stage.inputs[input].as_str()
                };
                let path = files
                    .get(key)
                    .ok_or_else(|| format!("missing input {key} for {}", stage.id))?;
                if structural {
                    // These public reports include the literal paths. Both implementations use the same relative names.
                    let local = if input == "candidate" {
                        "candidate.v"
                    } else {
                        "behavioral.sv"
                    };
                    fs::copy(path, dest.join(local))?;
                    local.into()
                } else {
                    path.into()
                }
            } else if let Some(path) = arg.strip_prefix("$out/") {
                if structural {
                    path.into()
                } else {
                    dest.join(path).into()
                }
            } else {
                arg.into()
            };
            command.arg(value);
        }
        let output = command.output()?;
        if !output.status.success() {
            return Err(
                format!("{}: {}", stage.id, String::from_utf8_lossy(&output.stderr)).into(),
            );
        }
        fs::write(dest.join("stdout"), output.stdout)?;
        for name in &stage.outputs {
            files.insert(format!("{}/{name}", stage.id), dest.join(name));
        }
    }
    for (file, digest) in expected {
        check_hash(&temp.join(selection).join(file), digest)?;
    }
    println!(
        "{selection}: {} optional outputs byte-identical to Python",
        expected.len()
    );
    Ok(())
}
pub(super) fn check(archive: &PythonOutputs, bin: &Path, repo: &Path) -> Result<()> {
    let bin = fs::canonicalize(bin)?;
    let plan: Plan = toml::from_str(include_str!("../src/production/stages.toml"))?;
    let first = plan
        .stage
        .iter()
        .position(|s| s.id == "phase40_dce")
        .ok_or("missing decode stage")?;
    let last = plan
        .stage
        .iter()
        .position(|s| s.id == "structural_strict")
        .ok_or("missing strict structural verification stage")?;
    let mut expected = BTreeMap::<String, BTreeMap<String, String>>::new();
    for filename in [
        "rust-observed-storage.json",
        "rust-packed-observation.json",
        "rust-shift-projection.json",
        "rust-structural-stages.json",
    ] {
        let reference: Value = load(&repo.join("docs/baseline").join(filename))?;
        let hashes: BTreeMap<String, BTreeMap<String, String>> =
            serde_json::from_value(reference["optional_replay_sha256"].clone())?;
        for (encoding, files) in hashes {
            expected.entry(encoding).or_default().extend(files);
        }
    }
    for selection in ["best_efficiency", "max_savings"] {
        let hashes = expected
            .get(selection)
            .ok_or("missing encoding reference")?;
        if hashes.is_empty() {
            return Err("empty optional output reference".into());
        }
        replay(
            &bin,
            &archive.root().join("i2c_gpio_2bit"),
            &archive.0,
            selection,
            &plan.stage[first..=last],
            hashes,
        )?;
    }
    super::structural_mutations::check(&bin, &archive.0, "max_savings")?;
    Ok(())
}
