//! Run user-supplied tools in the same isolated certificate transaction as native passes.
use super::*;
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf, process::Command};

#[derive(Deserialize)]
pub(crate) struct Manager {
    root: PathBuf,
    passes: Vec<CommandPass>,
    fail_on_internal_error: bool,
    environment: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct CommandPass {
    name: String,
    command: Vec<String>,
    optional_patterns: Vec<String>,
    description: String,
}

impl PassInfo for CommandPass {
    fn name(&self) -> &str {
        &self.name
    }
    fn description(&self) -> &str {
        &self.description
    }
    fn failure_action(&self, message: &str) -> &'static str {
        failure_action(&self.optional_patterns, message)
    }
}

impl CommandPass {
    fn execute(
        &self,
        root: &Path,
        tx: &Path,
        env: &BTreeMap<String, String>,
    ) -> Result<(i32, String)> {
        let arguments = self
            .command
            .iter()
            .map(|arg| arg.replace("{CERT_OUT}", &tx.to_string_lossy()))
            .collect::<Vec<_>>();
        let (program, args) = arguments.split_first().ok_or("empty pass command")?;
        let semantic = root.join("semantic_frontend");
        let use_semantic = args
            .iter()
            .map(Path::new)
            .filter(|p| p.is_absolute())
            .any(|p| {
                crate::project::absolute(p).is_ok_and(|p| p != semantic && p.starts_with(&semantic))
            });
        let package = if use_semantic { &semantic } else { root };
        let mut paths = vec![package.to_owned()];
        if let Some(prior) = env.get("PYTHONPATH").filter(|p| !p.is_empty()) {
            paths.extend(std::env::split_paths(prior));
        }
        let output = Command::new(program)
            .args(args)
            .current_dir(root)
            .env_clear()
            .envs(env)
            .env("BIO2RTL_CERT_OUT", tx)
            .env(
                "PYTHONPATH",
                std::env::join_paths(paths).map_err(|e| e.to_string())?,
            )
            .output()
            .map_err(|e| crate::file_hash::input_error(Path::new(program), &e))?;
        #[cfg(unix)]
        let rc = {
            use std::os::unix::process::ExitStatusExt;
            output
                .status
                .code()
                .unwrap_or_else(|| -output.status.signal().unwrap_or(1))
        };
        #[cfg(not(unix))]
        let rc = output.status.code().unwrap_or(1);
        let normalize = |s: Vec<u8>| {
            String::from_utf8(s)
                .map(|s| s.replace("\r\n", "\n").replace('\r', "\n"))
                .map_err(|e| e.to_string())
        };
        Ok((
            rc,
            format!(
                "{}\n{}",
                normalize(output.stdout)?,
                normalize(output.stderr)?
            ),
        ))
    }
}

pub(crate) fn run(job: Manager) -> Result<Value> {
    let root = crate::project::absolute(&job.root)?;
    let build = root.join("build");
    let work = build.join("generic_pass_work");
    let committed = build.join("generated_certificates");
    fs::create_dir_all(&committed).map_err(|e| e.to_string())?;
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let inputs = hashes(&build.join("semantic"))?;
    let report = build.join("generic_pass_manager_report.json");
    if job.passes.is_empty() {
        let mut sequence = dynamic::ProofSequence::new(&build);
        run_passes(
            passes::PASSES,
            &committed,
            &work,
            &report,
            &inputs,
            job.fail_on_internal_error,
            |pass, tx| Ok(native_status(pass.execute(&build, tx, &mut sequence))),
        )
    } else {
        run_passes(
            &job.passes,
            &committed,
            &work,
            &report,
            &inputs,
            job.fail_on_internal_error,
            |pass, tx| pass.execute(&root, tx, &job.environment),
        )
    }
}

pub(crate) fn descriptions() -> Value {
    json!(passes::PASSES.iter().map(|p| json!({"name":p.name,"description":p.description,"optional_patterns":p.optional})).collect::<Vec<_>>())
}

// Keep the command tuples exposed by the original Python API in native pass order.
pub(crate) fn legacy_commands(root: &Path, interpreter: &str) -> Value {
    let semantic = root.join("build/semantic");
    let rows = passes::PASSES.iter().map(|p| {
        let mut command = vec![interpreter.to_owned()];
        let path = |s: &str| root.join(s).to_string_lossy().into_owned();
        match p.kind {
            Kind::ObservationBits => {
                command.push(path("semantic_frontend/tools/analyze_observation_local_packed_bit_specialization.py"));
                for (flag, input) in [("--ir", "phase40.ir.json"), ("--quotient", "behavioral_quotient.json"),
                    ("--direct-table", "directfsm_table.json"), ("--legal-product", "legal_product.json")] {
                    command.extend([flag.into(), semantic.join(input).to_string_lossy().into_owned()]);
                }
                for (flag, extension) in [("--output", "json"), ("--report", "txt")] {
                    command.extend([flag.into(), format!("{{CERT_OUT}}/{}.{extension}", p.name)]);
                }
            }
            Kind::Core => command.push(path("generate_stage6_core_certificates.py")),
            Kind::Storage => command.push(path("generate_storage_relations_certificate.py")),
            Kind::Shared | Kind::Snapshot | Kind::Oe => {
                let step = match p.kind { Kind::Shared => "shared", Kind::Snapshot => "snapshot", _ => "oe" };
                command.extend([path("generate_stage7_dynamic_certificates.py"), "--stop-after".into(), step.into()]);
            }
        }
        json!({"name":p.name, "command":command, "description":p.description, "optional_patterns":p.optional})
    }).collect::<Vec<_>>();
    Value::Array(rows)
}
