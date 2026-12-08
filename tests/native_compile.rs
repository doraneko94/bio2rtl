//! A public build must compile, map and verify with no executable on PATH.
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn normal_cli_builds_and_verifies_with_only_technology_assets() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scratch = Scratch(
        std::env::temp_dir().join(format!("bio2rtl-native-compile-{}", std::process::id())),
    );
    fs::create_dir(&scratch.0).unwrap();
    let work = scratch.0.join("work");
    let build = scratch.0.join("build");
    let name = "clock_divider_by4";
    let dis = repo.join("examples").join(name).join(format!("{name}.dis"));
    let absent = scratch.0.join("unavailable");
    let output = Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
        .arg(&dis)
        .arg("--build-dir")
        .arg(&build)
        .arg("--work-dir")
        .arg(&work)
        .current_dir(&scratch.0)
        .env_remove("BIO2RTL_RUST_FRONTEND")
        .env("PATH", &absent)
        .env("BIO2RTL_PYTHON", &absent)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
        fs::read_to_string(work.join("build/bio2rtl_cli.log")).unwrap_or_default()
    );
    assert!(!work.join("semantic_frontend").exists() && !work.join("bio2rtl").exists());
    let json =
        |path: PathBuf| -> Value { serde_json::from_slice(&fs::read(path).unwrap()).unwrap() };
    let stages = json(build.join("semantic_frontend_work/manifest.json"));
    let stages = stages["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 27);
    assert!(stages.iter().all(|s| s["status"] == "PASS"));
    let reference = json(repo.join("docs/baseline/python-dfd4404.json"));
    assert_eq!(
        bio2rtl::file_hash::sha256(&build.join(format!("{name}.structural.v"))).unwrap(),
        reference["examples"][name]["structural_v_sha256"]
            .as_str()
            .unwrap()
    );
    assert_eq!(
        json(build.join("xschem/BIO2RTL_CLI_MANIFEST.json"))["verified"],
        true
    );
    // The optional pipeline resumes the same verified prefix, also without an interpreter.
    let stage_work = work.join("build/semantic_frontend_work");
    let output = Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
        .arg("production")
        .arg("--dis")
        .arg(&dis)
        .arg("--workdir")
        .arg(&stage_work)
        .arg("--output")
        .arg(work.join("optional.sv"))
        .env_remove("BIO2RTL_RUST_FRONTEND")
        .env("PATH", &absent)
        .env("BIO2RTL_PYTHON", &absent)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let completion = json(work.join("optional.sv.production.json"));
    assert_eq!(completion["strict"]["result"], "PASS");
    assert_eq!(
        completion["output_sha256"],
        bio2rtl::file_hash::sha256(&work.join("optional.sv")).unwrap()
    );
    let manifest = json(stage_work.join("manifest.json"));
    let stages = manifest["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 48);
    assert!(stages[..27].iter().all(|s| s["cached"] == true));
    assert!(stages[27..].iter().all(|s| s["status"] == "PASS"));
}

#[test]
fn historical_mapping_policies_reproduce_the_python_netlists_and_cost_reports() {
    use sha2::{Digest, Sha256};
    let scratch =
        Scratch(std::env::temp_dir().join(format!("bio2rtl-legacy-map-{}", std::process::id())));
    fs::create_dir(&scratch.0).unwrap();
    fs::write(
        scratch.0.join("input.sv"),
        include_bytes!("fixtures/historical_mapping.sv"),
    )
    .unwrap();
    for (command, verilog, metadata, report) in [
        (
            "map-tr1um-structural-sv",
            "171924acbb0b5adc85bb732e7097bf140886e3c606acb0f71c42aec47fe3ffa4",
            "0d340b259f218dcf4f54de7c319c6499654cedf410dba33c10370cd0ac689d38",
            "685a1a210812237933ab800982fcf745381aa74dc7ac8646451dd04e1203bde6",
        ),
        (
            "map-tr1um-structural-sv-v2",
            "99465ee9211121113adcd85835a5c48a202202128248276c2dd185fa935d1a3e",
            "c0469ef710884b8332f7a4544cbe7ddc93cbb0cfb0c17517ed0bad9b49d41a12",
            "07a23db8f1ab11ad55dfdaf40c2bad9d863474fe0bb2e60c685a51b147df7acf",
        ),
        (
            "map-tr1um-structural-sv-v3",
            "e653ed171f27bd4a2b1a4e866ab7f63523a19fb053c10052d282bf5b8485fd69",
            "622198cdc8cafa4a9266fff7dff29a948dadd7f04c0f947794eaa2b385320d0d",
            "93e43673391860493eaa7a1701f5cdcb7d2108762958d0aae4ee8ac81a54722e",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
            .args([
                command,
                "--source",
                "input.sv",
                "--output",
                "out.v",
                "--meta",
                "meta.json",
                "--report",
                "report",
            ])
            .current_dir(&scratch.0)
            .env("PATH", scratch.0.join("absent"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{command}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let log = fs::read(scratch.0.join("report")).unwrap();
        assert_eq!(output.stdout, log);
        for (file, expected) in [
            ("out.v", verilog),
            ("meta.json", metadata),
            ("report", report),
        ] {
            let bytes = fs::read(scratch.0.join(file)).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(bytes)),
                expected,
                "{command}: {file}"
            );
        }
    }
}

#[test]
fn host_image_preserves_halfwords_and_respects_the_selected_load_extent() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("bio2rtl-host-image-{}", std::process::id())));
    fs::create_dir(&scratch.0).unwrap();
    let dis = scratch.0.join("prog.dis");
    let bin = scratch.0.join("prog.bin");
    // End halfway through the last bus word.
    fs::write(&dis, "0: 00000013  nop\n4: a001  j 4\n").unwrap();
    let program = [0x13, 0, 0, 0, 1, 0xa0];
    fs::write(&bin, program).unwrap();
    let run = |layout: &str, core: &str, output: &str| {
        Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
            .current_dir(&scratch.0)
            .args([
                "prepare-imem",
                "prog.dis",
                "--firmware",
                "prog.bin",
                "--core",
                core,
                "--layout",
                layout,
                "--out",
                output,
            ])
            .output()
            .unwrap()
    };
    for (layout, len, fill) in [
        ("full-bank", 4096, [1, 0xa0]),
        ("dabao-console", 0xf00, [0, 0]),
    ] {
        let result = run(layout, "3", layout);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let meta: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            meta["image"]["outside_image"],
            serde_json::json!([len, 4096])
        );
        let bytes = fs::read(scratch.0.join(layout)).unwrap();
        assert_eq!(bytes.len(), len);
        assert_eq!(&bytes[..program.len()], program);
        assert!(
            bytes[program.len()..]
                .as_chunks::<2>()
                .0
                .iter()
                .all(|v| *v == fill)
        );
        assert_eq!(
            meta["host"]["written_resources"],
            serde_json::json!(["imem3"])
        );
        assert!(run(layout, "3", layout).status.success());
    }
    assert!(!run("full-bank", "4", "invalid").status.success());
    assert!(!run("full-bank", "0", "dabao-console").status.success());
    fs::write(&bin, [0; 6]).unwrap();
    assert!(!run("full-bank", "0", "invalid").status.success());
    assert!(!scratch.0.join("invalid").exists());
}
