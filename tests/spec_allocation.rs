use serde_json::Value;
use std::{fs, process::Command};
#[test]
fn standalone_spec_accepts_machine_only_and_never_invokes_a_tool_on_path() {
    let root = std::env::temp_dir().join(format!("bio2rtl-spec-cli-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let image = root.join("unknown-purpose.dis");
    fs::write(
        &image,
        include_str!("spec/parallel.dis").replace("tick", "elsewhere"),
    )
    .unwrap();
    let invoke = |output: &str| {
        Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
            .env("PATH", "")
            .arg("spec")
            .arg(&image)
            .arg("-o")
            .arg(root.join(output))
            .output()
            .unwrap()
    };
    let result = invoke("parallel");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value =
        serde_json::from_slice(&fs::read(root.join("parallel/report.json")).unwrap()).unwrap();
    let features = report["functions"]["features"].as_object().unwrap();
    assert_eq!(features.len(), 3);
    let all = report["allocation"]["configurations"].as_array().unwrap();
    let pi = all.iter().find(|v| v["devices"]["RP2040"] == 1).unwrap();
    assert_eq!(pi["assignments"].as_array().unwrap().len(), 3);
    assert_eq!(pi["block_words_used"], 15);
    assert!(all.iter().any(|v| v["devices"]["SN74LV393A"] == 1
        && v["devices"]["SN74LV273A"] == 2
        && v["chip_count"] == 5
        && v["status"] == "CONDITIONAL MATCH"));
    assert!(report["clock"].is_null());
    fs::write(
        &image,
        include_str!("../examples/i2c_gpio_2bit/i2c-gpio-hw.dis"),
    )
    .unwrap();
    let target = invoke("i2c");
    assert!(target.status.success());
    assert!(
        String::from_utf8(target.stdout)
            .unwrap()
            .contains("MCU products (conditional / design candidates): 0/5")
    );
    let i2c: Value =
        serde_json::from_slice(&fs::read(root.join("i2c/report.json")).unwrap()).unwrap();
    let tiny = i2c["semiconductor_selection"]["microcontrollers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["part"] == "ATtiny402")
        .unwrap();
    let bus = tiny["attempts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["unit"] == "TWI0")
        .unwrap();
    assert_eq!(tiny["status"], "DESIGN_CANDIDATE");
    assert_eq!(bus["routing_complete_for_observed_pads"], true);
    assert_eq!(
        bus["byte_service_estimate"]["scenarios"][1]["body_fits_byte_interval"],
        false
    );
    let pads = i2c["allocation"]["event_pad_interface"]["pads"]
        .as_array()
        .unwrap();
    assert!(pads.iter().any(|p| p["driver"] == "open drain"));
    for chip in pads.iter().flat_map(|p| p["packages"].as_array().unwrap()) {
        assert!(chip["part"].as_str().unwrap().contains("74HC"));
        assert_eq!(chip["pins"].as_object().unwrap().len(), 14);
    }
    fs::write(&image, "0: 00000013  mv gpset,x7\n").unwrap();
    assert!(!invoke("invalid").status.success());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn associated_host_clock_preserves_publication_deadline_and_cycle_contract() {
    let root = std::env::temp_dir().join(format!("bio2rtl-spec-host-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let image = root.join("image.dis");
    fs::write(&image, include_str!("spec/parallel.dis")).unwrap();
    let project = include_str!("timing/pulse_width/bio2rtl.toml").replace("meter.dis", "image.dis");
    let run = |output: &str, config: &str| {
        fs::write(root.join("bio2rtl.toml"), config).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
            .env("PATH", "")
            .arg("spec")
            .arg(&image)
            .arg("-o")
            .arg(root.join(output))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let report: Value =
            serde_json::from_slice(&fs::read(root.join(output).join("report.json")).unwrap())
                .unwrap();
        let pi = report["allocation"]["configurations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["devices"]["RP2040"] == 1)
            .unwrap()
            .clone();
        (report, pi)
    };
    let (r, pi) = run("timed", &project);
    assert_eq!(r["clock"]["bio_clock_hz"], 1_000_000);
    assert_eq!(pi["status"], "NO MATCH");
    let fast = r["allocation"]["configurations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["devices"]["RP2040"] == 1
                && c["implementation"] == "PWM sample strobe and full-speed PIO"
        })
        .unwrap();
    assert_eq!(fast["status"], "PARTIAL MATCH");
    assert_eq!(fast["timing"]["settings"]["TOP"], 30719);
    assert_eq!(
        fast["timing"]["logical_sample_to_publication_ps"]["denominator"],
        120_000_000
    );
    assert_eq!(fast["timing"]["uniform_period_match"], "EXACT");
    let relaxed = project.replace("tolerance_ps = 0", "");
    let (_, pi) = run("relaxed", &relaxed);
    assert_eq!(pi["status"], "CONDITIONAL MATCH");
    assert_eq!(pi["required_clkdiv"]["integer_clkdiv"], "6144");
    assert_eq!(pi["clk_sys_hz_proposed"], 120_000_000);
    let (_, pi) = run(
        "cycle",
        &relaxed.replace("timing-equivalent", "cycle-equivalent"),
    );
    assert_eq!(pi["status"], "PARTIAL MATCH");
    let (r, _) = run(
        "unrelated",
        &relaxed.replace("image.dis", "unrelated/image.dis"),
    );
    assert!(r["clock"].is_null());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn edge_clocked_capture_keeps_separate_events_and_honors_the_requested_scope() {
    let dir = std::env::temp_dir().join(format!("bio2rtl-two-edges-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let listing = dir.join("unknown.dis");
    fs::write(
        &listing,
        include_str!("../examples/counter_capture_8bit/program.dis"),
    )
    .unwrap();
    let inspect = |output: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_bio2rtl"))
            .env("PATH", "")
            .arg("spec")
            .arg(&listing)
            .arg("-o")
            .arg(dir.join(output))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let r: Value =
            serde_json::from_slice(&fs::read(dir.join(output).join("report.json")).unwrap())
                .unwrap();
        let specialist = r["semiconductor_selection"]["specialist_ics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| {
                row["devices"]["SN74HC393N"] == 1
                    && row["devices"]["SN74HC273N"] == 1
                    && row["devices"]["SN74HC04N"] == 1
            });
        let graph = &r["functions"];
        let link = graph["connections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["role"] == "count bus")
            .unwrap();
        assert_eq!(link["width"], 8);
        assert_eq!(link["simultaneous_order"], "count then capture");
        assert_eq!(
            graph["features"][link["from"].as_str().unwrap()]["edge"],
            "falling"
        );
        assert_eq!(
            graph["features"][link["to"].as_str().unwrap()]["edge"],
            "rising"
        );
        let checks = r["allocation"]["specialist_checks"].as_array().unwrap();
        assert!(checks.iter().any(|c| c["part"] == "SN74HC590AN"
            && c["classification"] == "INCOMPATIBLE"
            && c["missing_storage_clear"] == true
            && c["count_or_capture_edge_differs"] == true));
        specialist.map(|option| {
            assert_eq!(option["packages"], 3);
            option["coverage"].as_str().unwrap().to_owned()
        })
    };
    assert_eq!(inspect("sample").as_deref(), Some("CONDITIONAL_WHOLE"));
    let config = include_str!("timing/pulse_width/bio2rtl.toml")
        .replace("meter.dis", "unknown.dis")
        .replace("tolerance_ps = 0", "");
    fs::write(dir.join("bio2rtl.toml"), &config).unwrap();
    assert_eq!(inspect("relaxed").as_deref(), Some("PARTIAL"));
    fs::write(
        dir.join("bio2rtl.toml"),
        config.replace("timing-equivalent", "cycle-equivalent"),
    )
    .unwrap();
    assert_eq!(inspect("cycle"), None);
    fs::remove_dir_all(dir).unwrap();
}
