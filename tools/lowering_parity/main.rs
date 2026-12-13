//! Replay complete frontend outputs previously compared to the independent Python model.
#[path = "../git_reference.rs"]
mod git_reference;
mod rv32_shift;
mod semantic;
use clap::Parser;
use rv32_shift::{ShiftFixture, hash};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap as Map,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Parser)]
struct Args {
    binary: PathBuf,
    disassemblies: Vec<PathBuf>,
    /// Also run the archived, independent Python differential checker for each input.
    #[arg(long)]
    live_reference: bool,
    #[arg(long, default_value = "python3")]
    python: PathBuf,
}
#[derive(Deserialize)]
struct Fixtures {
    oracle_commit: String,
    oracle_archive_sha256: String,
    requests: Map<String, Value>,
    programs: Map<String, Program>,
}
#[derive(Deserialize)]
struct Program {
    filename: String,
    checks: Vec<Check>,
}
#[derive(Deserialize)]
struct Check {
    command: String,
    code: i32,
    blocks: Option<String>,
    request_id: Option<String>,
    result_sha256: Option<String>,
    stderr: Option<String>,
}
fn replay(
    binary: &Path,
    dis: &Path,
    program: &Program,
    requests: &Map<String, Value>,
    shifts: &ShiftFixture,
) -> Result<()> {
    let mut recovered = Value::Null;
    for check in &program.checks {
        let mut command = Command::new(binary);
        command.arg(&check.command);
        let output = match (&check.request_id, &check.blocks) {
            (None, None) => command.arg(dis).output()?,
            (Some(id), Some(section)) => {
                let mut payload = requests.get(id).ok_or("missing frontend request")?.clone();
                payload["blocks"] = recovered
                    .get(section)
                    .and_then(|v| v.get("blocks"))
                    .ok_or("missing recovered blocks")?
                    .clone();
                let mut child = command
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()?;
                {
                    let mut writer =
                        std::io::BufWriter::new(child.stdin.take().ok_or("missing stdin")?);
                    serde_json::to_writer(&mut writer, &payload)?;
                    writer.flush()?;
                }
                child.wait_with_output()?
            }
            _ => return Err("incomplete frontend request".into()),
        };
        let code = output.status.code().ok_or("compiler interrupted")?;
        if code != check.code
            || output.stderr != check.stderr.as_deref().unwrap_or_default().as_bytes()
        {
            return Err(format!(
                "{} {}: unexpected exit {code} or diagnostic: {}",
                dis.display(),
                check.command,
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        if let Some(expected) = &check.result_sha256 {
            let value: Value = serde_json::from_slice(&output.stdout)?;
            let bytes = serde_json::to_vec(&value)?;
            if !shifts.matches(&bytes, expected) {
                let got = hash(&bytes);
                return Err(format!("{} {} differs from the Python-checked result for {} (expected {expected}, got {got})",dis.display(),check.command,program.filename).into());
            }
            if check.command == "recover-state" {
                recovered = value;
            }
        } else if !output.stdout.is_empty() || output.status.success() {
            return Err(format!("{}: expected rejection without a model", check.command).into());
        }
    }
    Ok(())
}

fn layout(dir: &Path, reg: u8) -> Result<PathBuf> {
    let pred = if reg == 15 { 3 } else { 15 };
    let offset = 4 * (i16::from(reg) - 7);
    let dis = dir.join(format!("join_loop_x{reg}.dis"));
    fs::write(
        &dis,
        format!(
            "0: 1111  li x{reg},1\n2: 1111  sw x{reg},{offset}(sp)\n4: 1111  beqz x{pred},c\n6: 1111  lw x{reg},{offset}(sp)\n8: 1111  addi x{reg},x{reg},2\na: 1111  j e\nc: 1111  li x{reg},3\ne: 1111  sw x{reg},{offset}(sp)\n10: 1111  bnez x{reg},4\n12: 1111  j 12\n"
        ),
    )?;
    Ok(dis)
}

fn compare_live(
    python: &Path,
    binary: &Path,
    dis: &Path,
    oracle: &Path,
    fixtures: &Fixtures,
) -> Result<()> {
    let script = oracle.join("tools/test_rust_lowering.py");
    if !script.exists() {
        if std::env::var_os("BIO2RTL_PYTHON_REFERENCE").is_some() {
            git_reference::extract_from(
                oracle,
                &fixtures.oracle_commit,
                &["tools/test_rust_lowering.py", "semantic_frontend/bio2rtl"],
            )?;
        } else {
            let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("docs/baseline/python-lowering-53185d1.tar.xz");
            if hash(&fs::read(&archive)?) != fixtures.oracle_archive_sha256 {
                return Err("archived Python lowering checker digest mismatch".into());
            }
            fs::create_dir_all(oracle)?;
            if !Command::new("tar")
                .arg("-xf")
                .arg(&archive)
                .arg("-C")
                .arg(oracle)
                .status()?
                .success()
            {
                return Err("could not extract archived Python lowering checker".into());
            }
        }
    }
    let result = Command::new(python)
        .current_dir(oracle)
        .env_remove("BIO2RTL_RUST_FRONTEND")
        .env("PYTHONHASHSEED", "0")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/lowering_parity/live.py"))
        .arg(script)
        .arg(binary)
        .arg(dis)
        .output()?;
    if !result.status.success() {
        return Err(format!(
            "Python comparison failed for {}: {}",
            dis.display(),
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(())
}
fn main() -> Result<()> {
    let args = Args::parse();
    let binary = args.binary.canonicalize()?;
    let python = if args.python.components().count() > 1 {
        args.python.canonicalize()?
    } else {
        args.python
    };
    let scratch = git_reference::Scratch::new()?;
    let oracle = scratch.0.join("oracle");
    let fixtures: Fixtures = serde_json::from_str(include_str!("cases.json"))?;
    let semantic = semantic::Cases::load()?;
    let shifts = ShiftFixture::load()?;
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut cases = Vec::new();
    for entry in fs::read_dir(examples)? {
        let dir = entry?.path();
        if dir.is_dir() {
            for source in fs::read_dir(dir)? {
                let source = source?.path();
                if source.extension().is_some_and(|ext| ext == "dis") {
                    cases.push(source);
                }
            }
        }
    }
    cases.sort();
    cases.extend(args.disassemblies);
    for reg in std::iter::once(1).chain(3..16) {
        cases.push(layout(&scratch.0, reg)?);
    }
    for dis in cases {
        let dis = dis.canonicalize()?;
        let key = hash(&fs::read(&dis)?);
        semantic.replay(&binary, &dis, &key, &shifts)?;
        let program = fixtures.programs.get(&key);
        if let Some(p) = program {
            replay(&binary, &dis, p, &fixtures.requests, &shifts)?;
        }
        if program.is_none() || args.live_reference {
            compare_live(&python, &binary, &dis, &oracle, &fixtures)?;
        }
        println!("{} PASS", dis.display());
    }
    Ok(())
}
