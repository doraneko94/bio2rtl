//! Replay the compiler's storage, control and behavioral differential tests.
mod cache;
mod diagnostics;
#[path = "../fixed_python.rs"]
mod fixed_python;
use clap::{Parser, ValueEnum};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap as Map,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Paths = Map<String, PathBuf>;
#[derive(Clone, Copy, ValueEnum)]
enum Suite {
    All,
    Diagnostics,
    JointDomain,
    LegalProduct,
    Behavioral,
    PhaseElision,
}
#[derive(Clone, Copy, ValueEnum)]
enum Behavior {
    Both,
    Direct,
    Quotient,
}
#[derive(Parser)]
struct Args {
    #[arg(value_enum)]
    suite: Suite,
    binary: PathBuf,
    #[arg(required = true)]
    corpora: Vec<PathBuf>,
    #[arg(long, default_value = "python3")]
    python: PathBuf,
    #[arg(long)]
    require_native: bool,
    #[arg(long, value_enum, default_value = "both")]
    stage: Behavior,
    #[arg(long)]
    check_cache_with: Option<PathBuf>,
}
struct Tool {
    suite: &'static str,
    command: &'static str,
    script: &'static str,
    stage: &'static str,
}
const TOOLS: [Tool; 7] = [
    Tool {
        suite: "joint_domain",
        command: "attach-storage-plan",
        script: "materialize_complete_with_storage_plan.py",
        stage: "15_complete44",
    },
    Tool {
        suite: "joint_domain",
        command: "joint-control-domain",
        script: "analyze_joint_control_domain.py",
        stage: "16_joint_domain44",
    },
    Tool {
        suite: "legal_product",
        command: "legal-event-product",
        script: "build_legal_qualified_edge_product.py",
        stage: "24_legal_phase_product",
    },
    Tool {
        suite: "behavioral",
        command: "behavioral-direct-table",
        script: "build_behavioral_direct_table.py",
        stage: "23_direct_table44",
    },
    Tool {
        suite: "behavioral",
        command: "behavioral-quotient",
        script: "analyze_behavioral_control_quotient.py",
        stage: "22_quotient44",
    },
    Tool {
        suite: "phase_elision",
        command: "phase-elision-analysis",
        script: "analyze_phase_local_state_elision_v2.py",
        stage: "25_phase40_analysis",
    },
    Tool {
        suite: "phase_elision",
        command: "apply-phase-elision",
        script: "build_phase_local_state_elided_sv.py",
        stage: "26_phase40_apply",
    },
];
#[derive(Deserialize)]
struct Fixtures {
    python_reference: String,
    cases: Vec<Case>,
    inputs: Map<String, String>,
}
#[derive(Deserialize)]
struct Case {
    stage: String,
    inputs: Map<String, String>,
    failure: Option<String>,
    #[serde(default)]
    outputs: Map<String, String>,
    stdout: Option<String>,
}
#[derive(Deserialize)]
struct Pipeline {
    stage: Vec<Stage>,
}
#[derive(Deserialize)]
struct Stage {
    tool: String,
    args: Vec<String>,
}
struct Runner {
    python: PathBuf,
    binary: PathBuf,
    reference: PathBuf,
    work: PathBuf,
}
fn hash(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}
fn load(p: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}

impl Runner {
    fn command(&self, reference: bool, script: &str, command: &str) -> Command {
        let mut cmd = if reference {
            let mut c = Command::new(&self.python);
            c.arg(self.reference.join("semantic_frontend/tools").join(script))
                .env("PYTHONPATH", self.reference.join("semantic_frontend"))
                .env_remove("BIO2RTL_RUST_FRONTEND");
            c
        } else {
            let mut c = Command::new(&self.binary);
            c.arg(command).env("PATH", self.work.join("no-executables"));
            c
        };
        cmd.current_dir(&self.work).env("PYTHONHASHSEED", "0");
        cmd
    }
    fn check(
        &self,
        tool: &Tool,
        inputs: &Paths,
        output_names: &Map<String, String>,
        failure: Option<&str>,
    ) -> Result<Map<String, Vec<u8>>> {
        self.check_diagnostic(
            tool.script,
            tool.command,
            inputs,
            output_names,
            failure.is_none().then_some(0),
            failure,
        )
    }
    fn check_diagnostic(
        &self,
        script: &str,
        command: &str,
        inputs: &Paths,
        output_names: &Map<String, String>,
        code: Option<i32>,
        failure: Option<&str>,
    ) -> Result<Map<String, Vec<u8>>> {
        let mut reference = Map::new();
        for py in [true, false] {
            let mut cmd = self.command(py, script, command);
            for (flag, path) in inputs {
                cmd.arg(flag).arg(path);
            }
            for (flag, name) in output_names {
                let path = self.work.join(name);
                if path.exists() {
                    fs::remove_file(&path)?;
                }
                cmd.arg(flag).arg(&path);
            }
            let result = cmd.output()?;
            let stderr = String::from_utf8_lossy(&result.stderr);
            if code.is_some_and(|code| result.status.code() != Some(code)) {
                return Err(format!(
                    "{command}: expected exit {code:?}, got {}: {stderr}",
                    result.status
                )
                .into());
            }
            if let Some(reason) = failure {
                if result.status.success()
                    || !stderr.contains(reason)
                    || output_names.values().any(|n| self.work.join(n).exists())
                {
                    return Err(format!("{command} expected rejection {reason}: {stderr}").into());
                }
                continue;
            }
            let mut actual = Map::from([("stdout.log".into(), result.stdout)]);
            for (flag, name) in output_names {
                actual.insert(flag.to_owned(), fs::read(self.work.join(name))?);
            }
            if py {
                reference = actual;
            } else if actual != reference {
                return Err(format!("{command} returned different artifacts from Python").into());
            }
        }
        Ok(reference)
    }
}
fn outputs(command: &str, pipeline: &Pipeline) -> Result<Map<String, String>> {
    let row = pipeline
        .stage
        .iter()
        .find(|s| s.tool == command)
        .ok_or("missing pipeline tool")?;
    Ok(row
        .args
        .windows(2)
        .filter_map(|p| {
            p[1].strip_prefix("$out/")
                .map(|s| (p[0].clone(), s.to_owned()))
        })
        .collect())
}

fn replay_build(
    run: &Runner,
    tool: &Tool,
    stages: &Path,
    output_names: &Map<String, String>,
    digest: Option<&str>,
) -> Result<()> {
    let dir = stages.join(tool.stage);
    let candidates = fs::read_dir(&dir)?
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .map(|d| d.path())
        .filter(|p| p.join("done.json").is_file())
        .collect::<Vec<_>>();
    let [original] = candidates.as_slice() else {
        return Err(format!("expected a single completed stage in {}", dir.display()).into());
    };
    let done = load(&original.join("done.json"))?;
    if let Some(digest) = digest {
        assert_eq!(done["status"], "PASS");
        assert_eq!(done["command"][1], tool.command);
        assert_eq!(done["inputs"]["rust_frontend"]["sha256"], digest);
    }
    let mut inputs = Paths::new();
    let args = done["command"]
        .as_array()
        .ok_or("missing stage arguments")?;
    // Locate each published input by its stage directory and fingerprint.
    for pair in args.windows(2) {
        let flag = pair[0].as_str().ok_or("invalid flag")?;
        let value = pair[1].as_str().ok_or("invalid argument")?;
        if flag.starts_with('-')
            && !output_names.contains_key(flag)
            && let Some((_, relative)) = value.rsplit_once("/stages/")
        {
            let path = stages.join(relative);
            if !path.is_file() {
                return Err(format!("missing {} input {}", tool.command, path.display()).into());
            }
            inputs.insert(flag.to_owned(), path);
        }
    }
    let actual = run.check(tool, &inputs, output_names, None)?;
    for (flag, data) in actual {
        let file = original.join(
            output_names
                .get(&flag)
                .map_or(flag.as_str(), String::as_str),
        );
        if fs::read(&file)? != data {
            return Err(format!("generated artifact differs: {}", file.display()).into());
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let a = Args::parse();
    let scratch = fixed_python::Scratch::new()?;
    let reference = scratch.0.join("python");
    fixed_python::extract(&reference)?;
    let work = scratch.0.join("results");
    fs::create_dir(&work)?;
    let run = Runner {
        reference,
        work,
        binary: a.binary.canonicalize()?,
        python: if a.python.components().count() > 1 {
            a.python.canonicalize()?
        } else {
            a.python
        },
    };
    if let Some(second) = a.check_cache_with {
        cache::check(&run, &second.canonicalize()?)?;
    }
    let fixtures: Fixtures = serde_json::from_str(include_str!("fixtures.json"))?;
    assert_eq!(fixtures.python_reference, fixed_python::REFERENCE);
    let pipeline: Pipeline = toml::from_str(include_str!("../../src/production/stages.toml"))?;
    let selected = match a.suite {
        Suite::All => "",
        Suite::Diagnostics => "diagnostics",
        Suite::JointDomain => "joint_domain",
        Suite::LegalProduct => "legal_product",
        Suite::Behavioral => "behavioral",
        Suite::PhaseElision => "phase_elision",
    };
    let digest = bio2rtl::file_hash::sha256(&run.binary)?;
    let tools: Vec<_> = TOOLS
        .iter()
        .filter(|t| {
            (selected.is_empty() || selected == t.suite)
                && !matches!(
                    (t.command, a.stage),
                    ("behavioral-direct-table", Behavior::Quotient)
                        | ("behavioral-quotient", Behavior::Direct)
                )
        })
        .collect();
    for &tool in &tools {
        let names = outputs(tool.command, &pipeline)?;
        for case in fixtures.cases.iter().filter(|c| c.stage == tool.command) {
            let mut inputs = Paths::new();
            for (flag, key) in &case.inputs {
                let data = fixtures.inputs.get(key).ok_or("fixture input missing")?;
                assert_eq!(hash(data.as_bytes()), *key);
                let path = run.work.join(key);
                fs::write(&path, data)?;
                inputs.insert(flag.clone(), path);
            }
            let produced = run.check(tool, &inputs, &names, case.failure.as_deref())?;
            if let Some(stdout) = &case.stdout {
                assert_eq!(hash(&produced["stdout.log"]), *stdout, "{}", tool.command);
                for (flag, sha) in &case.outputs {
                    assert_eq!(hash(&produced[flag]), *sha, "{} {flag}", tool.command);
                }
            }
        }
    }
    let diagnostics = matches!(a.suite, Suite::Diagnostics | Suite::All);
    if diagnostics {
        diagnostics::netlist_fixtures(&run)?;
    }
    for corpus in a.corpora {
        let mut designs = fs::read_dir(&corpus)?
            .collect::<std::io::Result<Vec<_>>>()?
            .into_iter()
            .map(|e| e.path())
            .filter(|p| p.join("semantic_frontend_work/stages").is_dir())
            .collect::<Vec<_>>();
        if designs.is_empty() {
            return Err(format!("no stage outputs under {}", corpus.display()).into());
        }
        designs.sort();
        for design in designs {
            if diagnostics {
                diagnostics::design(&run, &design.canonicalize()?)?;
            }
            let stages = design
                .join("semantic_frontend_work/stages")
                .canonicalize()?;
            for &tool in &tools {
                replay_build(
                    &run,
                    tool,
                    &stages,
                    &outputs(tool.command, &pipeline)?,
                    a.require_native.then_some(digest.as_str()),
                )?;
            }
            println!(
                "{} PASS",
                design.file_name().unwrap_or_default().to_string_lossy()
            );
        }
    }
    Ok(())
}
