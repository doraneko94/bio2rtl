//! Differential checks for architecture transactions and dynamic certificates against the fixed Python source.
mod architecture;
mod dynamic;
use clap::{Parser, ValueEnum};
use serde_json::Value;
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "../fixed_python.rs"]
mod fixed_python;
use fixed_python::Scratch;

#[derive(Clone, Copy, ValueEnum)]
enum Suite {
    Architecture,
    Dynamic,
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
}

fn load(p: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
fn write(p: &Path, v: &Value) -> Result<()> {
    Ok(fs::write(p, serde_json::to_vec(v)?)?)
}
fn same(a: &Path, b: &Path) -> Result<()> {
    if fs::read(a)? != fs::read(b)? {
        return Err(format!("{} differs from {}", a.display(), b.display()).into());
    }
    Ok(())
}

fn seed(original: &Path, build: &Path) -> Result<()> {
    if build.exists() {
        fs::remove_dir_all(build)?;
    }
    let sem = build.join("semantic");
    fs::create_dir_all(&sem)?;
    for entry in fs::read_dir(original.join("semantic"))? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::copy(entry.path(), sem.join(entry.file_name()))?;
        }
    }
    Ok(())
}

struct Pair<'a> {
    original: &'a Path,
    oracle: &'a Path,
    native: &'a Path,
    python: &'a Path,
    binary: &'a Path,
}
impl Pair<'_> {
    fn call(
        &self,
        reference: bool,
        script: &str,
        stage: &str,
        use_build: bool,
        args: &[&str],
        success: bool,
    ) -> Result<Output> {
        let root = if reference { self.oracle } else { self.native };
        let mut command = if reference {
            let mut c = Command::new(self.python);
            c.arg(root.join(script)).env("PYTHONPATH", root);
            c
        } else {
            let mut c = Command::new(self.binary);
            let arg = if use_build {
                root.join("build")
            } else {
                root.to_path_buf()
            };
            c.arg(stage)
                .arg(arg)
                .env("PATH", root.join("no-executables"))
                .env("BIO2RTL_PYTHON", root.join("no-python"));
            c
        };
        let out = command
            .current_dir(root)
            .args(args)
            .env_remove("BIO2RTL_CERT_OUT")
            .env_remove("BIO2RTL_RUST_FRONTEND")
            .output()?;
        if out.status.success() != success {
            return Err(format!(
                "{}: {command:?} exited with {}\n{}",
                self.original.display(),
                out.status,
                String::from_utf8_lossy(&out.stderr)
            )
            .into());
        }
        Ok(out)
    }
}

fn main() -> Result<()> {
    let a = Args::parse();
    let temp = Scratch::new()?;
    let oracle = temp.0.join("python");
    fixed_python::extract(&oracle)?;
    let binary = a.binary.canonicalize()?;
    let python = if a.python.components().count() > 1 {
        a.python.canonicalize()?
    } else {
        a.python
    };
    let native = temp.0.join("native");
    let report = match a.suite {
        Suite::Architecture => "stage6_certificate_generation_report.json",
        Suite::Dynamic => "stage7_generic_dynamic_certificate_report.json",
    };
    for corpus in &a.corpora {
        let mut cases = Vec::new();
        for entry in fs::read_dir(corpus)? {
            let entry = entry?;
            if entry.path().join(report).is_file() {
                cases.push(entry.path().canonicalize()?);
            }
        }
        if cases.is_empty() {
            return Err(format!("no {report} under {}", corpus.display()).into());
        }
        cases.sort();
        for original in cases {
            for root in [&native, &oracle] {
                seed(&original, &root.join("build"))?;
            }
            let pair = Pair {
                original: &original,
                oracle: &oracle,
                native: &native,
                python: &python,
                binary: &binary,
            };
            match a.suite {
                Suite::Architecture => architecture::check(&pair)?,
                Suite::Dynamic => dynamic::check(&pair)?,
            }
            println!(
                "{} PASS",
                original.file_name().unwrap_or_default().to_string_lossy()
            );
        }
    }
    Ok(())
}
