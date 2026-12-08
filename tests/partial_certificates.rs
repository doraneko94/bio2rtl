//! Compare the physical mapping used when an optional control proof is absent.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn extract(archive: &Path, dest: &Path, members: &[&str]) {
    assert!(
        Command::new("tar")
            .arg("-xJf")
            .arg(archive)
            .arg("-C")
            .arg(dest)
            .args(members)
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn direct_phase_mapping_matches_fixed_python_without_an_interpreter() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let baselines = repo.join("docs/baseline");
    let temp = Command::new("mktemp")
        .args(["-d", "-t", "bio2rtl-partial-proof.XXXXXXXX"])
        .output()
        .unwrap();
    assert!(temp.status.success());
    let scratch = Scratch(String::from_utf8(temp.stdout).unwrap().trim_end().into());
    let reference = baselines.join("python-dfd4404-partial-certificates.tar.xz");
    let record: Value =
        serde_json::from_slice(&fs::read(baselines.join("rust-direct-update.json")).unwrap())
            .unwrap();
    assert_eq!(
        bio2rtl::file_hash::sha256(&reference).unwrap(),
        record["partial_architecture_proofs"]["archive_sha256"]
    );
    let program = "i2c_gpio_2bit";
    let member = format!("build/release_regression/{program}");
    let root = &scratch.0;
    extract(
        &baselines.join("python-dfd4404.tar.xz"),
        root,
        &[
            &format!("{member}/semantic"),
            &format!("{member}/generated_certificates"),
        ],
    );
    extract(&reference, root, &["release_regression"]);
    let workspace = root.join("workspace");
    let build = workspace.join("build");
    fs::create_dir_all(&build).unwrap();
    for name in ["semantic", "generated_certificates"] {
        fs::rename(root.join(&member).join(name), build.join(name)).unwrap();
    }
    fs::remove_file(build.join("generated_certificates/control_factorization.json")).unwrap();
    let technology = workspace.join("technology");
    fs::create_dir(&technology).unwrap();
    for item in fs::read_dir(repo.join("technology")).unwrap() {
        let item = item.unwrap();
        if item.file_type().unwrap().is_file() {
            fs::copy(item.path(), technology.join(item.file_name())).unwrap();
        }
    }
    let expected = root.join("release_regression");
    let arch = "architecture_ir_v16_stage3_seedless.json";
    fs::copy(expected.join(arch), build.join(arch)).unwrap();
    let architecture: Value = serde_json::from_slice(&fs::read(build.join(arch)).unwrap()).unwrap();
    let request = json!({"op":"map_project","input":{"root":workspace,"config":repo.join("examples").join(program).join("bio2rtl.toml"),"architecture":architecture}});
    let mut child = Command::new(env!("CARGO_BIN_EXE_bio2rtl-rs"))
        .arg("logic-service")
        .env_clear()
        .env("PATH", root.join("no-executables"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["result"]["status"], "PASS", "{response}");
    for f in [
        "stage10_no_cert_composition_proof.json",
        "stage10_no_cert_physical_dhir.json",
        "stage10_no_cert_full_structural.json",
        "physical_dhir_v18_stage7.json",
        "SELECTED_PHYSICAL_MAP_PROOF.json",
        "stage7_declarative_mapper_report.json",
        "i2c_gpio_2bit.structural.v",
    ] {
        let want = bio2rtl::file_hash::sha256(&expected.join(f)).unwrap();
        assert_eq!(
            want,
            bio2rtl::file_hash::sha256(&build.join(f)).unwrap(),
            "{f}"
        );
    }
}
