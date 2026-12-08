//! Compare physical DFF recurrences on the complete reachable two-phase state graph.
mod proof;
use clap::Parser;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap as Map,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};
type Contracts = Map<String, Value>;
#[derive(Debug)]
enum Failure {
    Error(String),
    Unsupported(String),
}
type Result<T> = std::result::Result<T, Failure>;
fn require(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Failure::Unsupported(msg.into()))
    }
}
fn parse(data: &[u8]) -> Result<Value> {
    serde_json::from_slice(data).map_err(|e| Failure::Error(e.to_string()))
}
fn io(e: std::io::Error) -> Failure {
    Failure::Error(e.to_string())
}
fn tar(path: &Path, args: &[&str], member: Option<&str>) -> Result<Vec<u8>> {
    let mut cmd = Command::new("tar");
    cmd.args(args).arg(path);
    if let Some(name) = member {
        cmd.arg("--").arg(name);
    }
    let result = cmd.output().map_err(io)?;
    if !result.status.success() {
        return Err(Failure::Error(
            String::from_utf8_lossy(&result.stderr).trim_end().into(),
        ));
    }
    Ok(result.stdout)
}
fn load(path: &Path) -> Result<Contracts> {
    let mut contracts = Map::new();
    if path.is_dir() {
        for entry in fs::read_dir(path).map_err(io)? {
            let file = entry.map_err(io)?.path();
            if file.extension().is_some_and(|x| x == "json") {
                let n = file
                    .file_name()
                    .and_then(|x| x.to_str())
                    .ok_or_else(|| Failure::Error("invalid contract filename".into()))?;
                contracts.insert(n.into(), parse(&fs::read(&file).map_err(io)?)?);
            }
        }
    } else {
        let list = String::from_utf8(tar(path, &["--quoting-style=literal", "-tJf"], None)?)
            .map_err(|e| Failure::Error(e.to_string()))?;
        for n in list.lines().filter(|n| n.ends_with(".json")) {
            contracts.insert(
                n.strip_prefix("./").unwrap_or(n).into(),
                parse(&tar(path, &["-xOJf"], Some(n))?)?,
            );
        }
    }
    Ok(contracts)
}
#[derive(Parser)]
struct Args {
    reference: PathBuf,
    candidate: PathBuf,
}
fn main() -> ExitCode {
    let a = Args::parse();
    let r = (|| proof::compare(&load(&a.reference)?, &load(&a.candidate)?))();
    let output = match r {
        Ok(v) => v,
        Err(Failure::Error(reason)) => json!({"status":"ERROR","reason":reason}),
        Err(Failure::Unsupported(reason)) => json!({"status":"UNSUPPORTED","reason":reason}),
    };
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
    if output["status"] == "PASS" {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
