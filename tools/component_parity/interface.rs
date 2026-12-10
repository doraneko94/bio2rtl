use super::*;
const ORACLE: &str = r#"from bio2rtl.physical_interface import infer_physical_intent, resolve_core_interface, resolve_physical_support
from pathlib import Path
import json, sys
root=Path(sys.argv[2])
if sys.argv[1] == 'io-intent': result=infer_physical_intent(root)
elif sys.argv[1] == 'report-core-interface': result=resolve_core_interface(root,write_report=True)
else: result=resolve_physical_support(root)
print(json.dumps(result))"#;

fn compare(
    ctx: &Context,
    root: &Path,
    command: &str,
    report: Option<&str>,
    success: bool,
) -> Result<()> {
    let reference = ctx.oracle(ORACLE, &[Path::new(command), root])?;
    if !success {
        assert!(String::from_utf8_lossy(&reference.stderr).contains("ValueError"));
    }
    let reference = Context::check_output(reference, success)?;
    let mut files = Vec::new();
    if let Some(f) = report {
        for file in [f, "io_report.json"] {
            let path = root.join("build").join(file);
            files.push((path.clone(), fs::read(&path)?));
            fs::remove_file(path)?;
        }
    }
    let output = Command::new(&ctx.binary)
        .arg(command)
        .arg(root)
        .env_remove("BIO2RTL_WORKSPACE_CONFIG")
        .output()?;
    let bytes = Context::check_output(output, success)?;
    if success {
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes)?,
            serde_json::from_slice::<Value>(&reference)?
        );
    }
    for (file, expected) in files {
        assert_eq!(fs::read(file)?, expected);
    }
    Ok(())
}
pub(super) fn check(ctx: &Context, repo: &Path, circuit: &Path) -> Result<()> {
    let root = ctx.work.join("interface");
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    let build = root.join("build");
    let input = root.join("input");
    fs::create_dir_all(&input)?;
    fs::create_dir_all(build.join("semantic"))?;
    let dhir = "physical_dhir_v18_stage7.json";
    let mut physical = load(&circuit.join(dhir))?;
    let name = physical["module"].as_str().ok_or("missing module")?;
    let config = input.join("bio2rtl.toml");
    copy(
        &repo.join("examples").join(name).join("bio2rtl.toml"),
        &config,
    )?;
    copy(&repo.join("technology"), &root.join("technology"))?;
    for path in [
        dhir,
        "semantic/phase40.ir.json",
        "architecture_ir_v16_stage3_seedless.json",
        "semantic_neutral_contracts",
    ] {
        copy(&circuit.join(path), &build.join(path))?;
    }
    super::legacy::check(ctx, repo, &root, circuit)?;
    compare(ctx, &root, "io-intent", None, true)?;
    for natural in [false, true] {
        if natural {
            physical["mapping_mode"] = "phase40-direct-no-architecture-certificate".into();
            fs::write(build.join(dhir), serde_json::to_vec(&physical)?)?;
        }
        compare(
            ctx,
            &root,
            "report-core-interface",
            Some("core_interface_inferred.json"),
            true,
        )?;
        compare(
            ctx,
            &root,
            "report-physical-support",
            Some("physical_support_inferred.json"),
            true,
        )?;
    }
    let original = fs::read_to_string(&config)?;
    let invalid = original.replacen("support = \"direct\"", "support = \"gpio_o\"", 1);
    assert_ne!(original, invalid);
    fs::write(&config, invalid)?;
    compare(ctx, &root, "io-intent", None, false)
}
