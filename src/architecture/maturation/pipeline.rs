//! Publish recurrence and role certificates in dependency order for the current architecture.
use super::*;
use crate::projection::maturation as roles;

const DIRECT: &str = "direct_state_recurrence";
const OBSERVATION: &str = "observation_source_projection";
const LOAD_HOLD: &str = "load_hold_semantic_recurrence";

pub(crate) fn generate(root: &Path, config: &Path) -> Result<Value> {
    let build = root.join("build");
    let out = build.join("generated_certificates");
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    for name in [DIRECT, OBSERVATION, LOAD_HOLD]
        .into_iter()
        .chain(roles::names())
    {
        let path = out.join(format!("{name}.json"));
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    let files = Files::new(&build);
    let direct = direct::discover(&files)?;
    write_json(&out.join(format!("{DIRECT}.json")), &direct)?;
    let observation = optional(observation::VERSION, observation::discover(&files))?;
    write_json(&out.join(format!("{OBSERVATION}.json")), &observation)?;
    let load_hold = optional(load_hold::VERSION, load_hold::discover(&files))?;
    write_json(&out.join(format!("{LOAD_HOLD}.json")), &load_hold)?;
    let arch_hash = files.architecture.hash()?.to_owned();
    let phase = files.phase.into_parts().map_err(String::from);
    let phase_hash = phase
        .as_ref()
        .map(|(_, hash)| hash.clone())
        .map_err(Clone::clone);
    let role_inputs = roles::Inputs {
        phase,
        legal: files.legal.into_parts()?.0,
        quotient: files.quotient.into_parts()?.0,
    };
    let rows = [
        (DIRECT, direct),
        (OBSERVATION, observation),
        (LOAD_HOLD, load_hold),
    ]
    .into_iter()
    .chain(roles::generate(root, config, role_inputs)?)
    .map(|(name, cert)| json!({"certificate":name,"status":cert["status"],"reason":cert["reason"]}))
    .collect::<Vec<_>>();
    let report = json!({"version":"bio2rtl-post-architecture-maturation-v1","status":"PASS","certificates":rows,"phase40_ir_sha256":phase_hash?,
        "architecture_ir_sha256":arch_hash,"free_running_clock_created":false,"synthetic_polling_phase_created":false});
    write_json(
        &build.join("post_architecture_maturation_report.json"),
        &report,
    )?;
    Ok(report)
}
