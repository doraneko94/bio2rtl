//! Portable strict mode. Compose the image-specific official CPU and peripheral
//! proofs with the transfers and clocked RTL of this invocation.
use super::*;

pub(super) fn deploy(
    a: &Args,
    cfg: &crate::project::Project,
    dis: &Path,
    config: &Path,
    evidence: &Path,
    out: &Path,
    provenance: &Value,
) -> Result<String> {
    if !cfg.timing.quantum_sampled
        || !a.board.is_empty()
        || a.testbench.is_some()
        || a.verify_events.is_some()
        || a.requirements.is_some()
        || a.device_db.is_some()
        || !a.hardware_record.is_empty()
    {
        return Err("UNSUPPORTED: strict snapped deployment exports portable RTL with an aligned reference clock; board integration and product qualification require independent timing evidence".into());
    }
    crate::word_updates::gpio::sampled::profile(cfg)?;
    let checker = std::env::current_exe()?
        .with_file_name("examples")
        .join("check-gpio-composition");
    if !checker.is_file() {
        return Err("Build the official timing checker beside the CLI using cargo build --release --example check-gpio-composition".into());
    }
    let evidence = evidence.canonicalize()?;
    for component in [
        "cpu/result.json",
        "peripherals/snap/result.json",
        "peripherals/gpio-writes/result.json",
    ] {
        if !evidence.join(component).is_file() {
            return Err(format!("Missing independent timing proof input {component}").into());
        }
    }
    let build = out.join("tr1um");
    build_clocked(dis, config, &build)?;
    let joined = out.join("timing");
    let firmware = build.join("bio_program.bin");
    let status = std::process::Command::new(checker)
        .arg(evidence.join("cpu"))
        .arg(&build)
        .arg(dis)
        .arg(&firmware)
        .arg(&joined)
        .arg("--peripherals")
        .arg(evidence.join("peripherals"))
        .arg("--portable-pins")
        .arg("--physical")
        .arg(build.join(format!("{}.structural.v", cfg.name)))
        .arg("--yosys")
        .arg(&a.formal_yosys)
        .status()?;
    if !status.success() {
        return Err("UNSUPPORTED: official clock, instruction, deadline or pad induction failed; see timing/".into());
    }
    let mut report = read(&joined.join("result.json"))?;
    let rtl = build.join("sampled_logic/map/source.v");
    if report["mode"] != "timing-equivalent"
        || report["levels"]["L3"] != "PASS"
        || report["program_sha256"] != crate::file_hash::sha256(&firmware)?
        || report["portable_rtl_sha256"] != crate::file_hash::sha256(&rtl)?
    {
        return Err("Timing evidence differs from emitted design".into());
    }
    fs::copy(rtl, out.join("core.sv"))?;
    fs::copy(firmware, out.join("program.bin"))?;
    report["portable_rtl"] = json!({"path":"core.sv","top":"sampled_loop","clock":"time_ref"});
    report["config_sha256"] = json!(crate::file_hash::sha256(config)?);
    report["settings"] = provenance.clone();
    report["hardware"] = json!("NOT_TESTED");
    write_json(&out.join("report.json"), &report)?;
    Ok(format!("{}\n", out.join("report.json").display()))
}

pub(super) fn build_clocked(dis: &Path, config: &Path, build: &Path) -> Result<()> {
    crate::build_cli::build(crate::build_cli::parse(&[
        dis.as_os_str().into(),
        "-c".into(),
        config.as_os_str().into(),
        "--build-dir".into(),
        build.as_os_str().into(),
    ]))?;
    Ok(())
}
