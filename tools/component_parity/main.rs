//! Replay logic and I/O tests against the specified binary and fixed Python reference.
#[path = "../fixed_python.rs"]
mod fixed_python;
mod interface;
mod legacy;
mod logic;
use clap::{Parser, ValueEnum};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy, ValueEnum)]
enum Suite {
    All,
    Truth,
    Interfaces,
}
#[derive(Parser)]
struct Args {
    #[arg(value_enum)]
    suite: Suite,
    binary: PathBuf,
    corpora: Vec<PathBuf>,
    #[arg(long, default_value = "python3")]
    python: PathBuf,
}
fn load(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn copy(source: &Path, to: &Path) -> Result<()> {
    if source.is_dir() {
        fs::create_dir_all(to)?;
        for f in fs::read_dir(source)? {
            let f = f?;
            copy(&f.path(), &to.join(f.file_name()))?;
        }
    } else {
        fs::copy(source, to)?;
    }
    Ok(())
}
struct Context {
    binary: PathBuf,
    python: PathBuf,
    reference: PathBuf,
    work: PathBuf,
}
impl Context {
    fn oracle(&self, code: &str, args: &[&Path]) -> Result<Output> {
        Ok(Command::new(&self.python)
            .current_dir(&self.reference)
            .env("PYTHONPATH", &self.reference)
            .env_remove("BIO2RTL_RUST_FRONTEND")
            .env_remove("BIO2RTL_WORKSPACE_CONFIG")
            .arg("-c")
            .arg(code)
            .args(args)
            .output()?)
    }
    fn check_output(output: Output, success: bool) -> Result<Vec<u8>> {
        if output.status.success() != success {
            return Err(format!(
                "unexpected exit {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        Ok(output.stdout)
    }
}
fn main() -> Result<()> {
    let a = Args::parse();
    if a.corpora.is_empty() && !matches!(a.suite, Suite::Truth) {
        return Err("provide a directory containing compiled circuits for I/O checks".into());
    }
    let scratch = fixed_python::Scratch::new()?;
    let ctx = Context {
        binary: a.binary.canonicalize()?,
        python: if a.python.components().count() > 1 {
            a.python.canonicalize()?
        } else {
            a.python
        },
        reference: scratch.0.join("reference"),
        work: scratch.0.join("work"),
    };
    fixed_python::extract(&ctx.reference)?;
    fs::create_dir(&ctx.work)?;
    let mut service = if matches!(a.suite, Suite::All | Suite::Truth) {
        let mut process = logic::Service::new(&ctx.binary)?;
        logic::tables(&mut process)?;
        Some(process)
    } else {
        None
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let library = repo.join("technology/neutral_primitive_recipes_v1.json");
    let primitives = load(&library)?;
    for corpus in a.corpora {
        let mut circuits = fs::read_dir(&corpus)?
            .collect::<std::io::Result<Vec<_>>>()?
            .into_iter()
            .map(|d| d.path())
            .filter(|p| p.join("physical_dhir_v18_stage7.json").is_file())
            .collect::<Vec<_>>();
        if circuits.is_empty() {
            return Err(format!("no circuits under {}", corpus.display()).into());
        }
        circuits.sort();
        for circuit in circuits {
            if let Some(service) = &mut service {
                logic::contracts(&ctx, service, &circuit, &library, &primitives)?;
            }
            if matches!(a.suite, Suite::All | Suite::Interfaces) {
                interface::check(&ctx, repo, &circuit)?;
            }
            println!("{} PASS", circuit.display());
        }
    }
    Ok(())
}
