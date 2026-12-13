//! Execute the semantic production DAG and validate content-addressed stage outputs.
use crate::event_relation::write_json;
use crate::project::absolute;
use crate::semantic_frontend::hash;
use crate::xschem::read_json;
use clap::Parser;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap as Map;
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, String>;
const VERSION: &str = "bio2rtl-production-runner-generic-v0.3";
#[derive(Deserialize)]
struct Pipeline {
    stage: Vec<Stage>,
}
#[derive(Deserialize)]
struct Stage {
    id: String,
    tool: String,
    inputs: Map<String, String>,
    outputs: Vec<String>,
    args: Vec<String>,
    #[serde(default)]
    params: Map<String, Value>,
    #[serde(default)]
    verify: Vec<String>,
    #[serde(default)]
    minimum_timeout: u64,
}
#[derive(Parser)]
pub(crate) struct Options {
    #[arg(long)]
    pub dis: PathBuf,
    #[arg(long)]
    pub workdir: PathBuf,
    #[arg(long)]
    pub output: PathBuf,
    #[arg(long, default_value_t = 180.0)]
    pub timeout: f64,
    #[arg(long)]
    pub stop_after: Option<String>,
}
fn record(path: &Path, value: &Value) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    write_json(&tmp, value)?;
    fs::rename(tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}
fn file_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}
impl Stage {
    fn check(&self, dir: &Path) -> Result<()> {
        let v: Vec<_> = self.verify.iter().map(String::as_str).collect();
        let ok = match v.as_slice() {
            [] => true,
            ["stdout", needle] => file_text(&dir.join("stdout.log"))?.contains(needle),
            ["text", file] => {
                let s = file_text(&dir.join(file))?;
                s.contains("PASS") && !(s.contains("RESULT") && s.contains("FAIL"))
            }
            ["json", file, key] => read_json::<Value>(&dir.join(file))?[*key]
                .as_str()
                .is_some_and(|v| v.eq_ignore_ascii_case("PASS")),
            _ => return Err(format!("invalid check for stage {}", self.id)),
        };
        if ok {
            Ok(())
        } else {
            Err(format!(
                "stage {} proof check failed: {:?}",
                self.id, self.verify
            ))
        }
    }
}
#[derive(Debug)]
enum Failure {
    Timeout(f64),
    Failed(String),
}
fn execute(
    command: &[OsString],
    binary: &Path,
    dir: &Path,
    timeout: f64,
) -> std::result::Result<(), Failure> {
    let launch = || -> std::io::Result<_> {
        let mut cmd = Command::new(&command[0]);
        cmd.args(&command[1..])
            .current_dir(dir)
            .env("BIO2RTL_RUST_FRONTEND", binary)
            .stdout(Stdio::from(File::create(dir.join("stdout.log"))?))
            .stderr(Stdio::from(File::create(dir.join("stderr.log"))?));
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd.spawn()
    };
    let mut child = launch().map_err(|e| Failure::Failed(e.to_string()))?;
    let start = Instant::now();
    loop {
        match child
            .try_wait()
            .map_err(|e| Failure::Failed(e.to_string()))?
        {
            Some(s) if s.success() => return Ok(()),
            Some(s) => {
                return Err(Failure::Failed(format!(
                    "exit={s}\nSTDOUT:\n{}\nSTDERR:\n{}",
                    file_text(&dir.join("stdout.log")).unwrap_or_default(),
                    file_text(&dir.join("stderr.log")).unwrap_or_default()
                )));
            }
            None if start.elapsed().as_secs_f64() >= timeout => {
                #[cfg(target_os = "linux")]
                // The child is still unreaped and owns the process group created above.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Timeout(timeout));
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}
pub(crate) struct Runner<'a> {
    binary: &'a Path,

    engine_hash: String,
    pipeline: Pipeline,
}
impl<'a> Runner<'a> {
    pub fn new(binary: &'a Path) -> Result<Self> {
        Ok(Self {
            binary,
            engine_hash: hash(binary)?,
            pipeline: toml::from_str(include_str!("stages.toml"))
                .map_err(|e| format!("invalid production pipeline: {e}"))?,
        })
    }
    /// Reuse the verified event relation pipeline up to the semantic boundary.
    /// Its initialization artifact comes from the word model directly.
    pub(crate) fn for_spec(binary: &'a Path) -> Result<Self> {
        let mut runner = Self::new(binary)?;
        let stage = runner
            .pipeline
            .stage
            .iter_mut()
            .find(|s| s.id == "frontend")
            .ok_or("missing frontend")?;
        for s in stage.outputs.iter_mut().chain(stage.args.iter_mut()) {
            *s = s.replace("semantic.sv", "startup.json");
        }
        stage.args.push("--startup-only".into());
        stage.verify = vec!["stdout".into(), "SEMANTIC REPORTS: PASS".into()];
        let stage = runner
            .pipeline
            .stage
            .iter_mut()
            .find(|s| s.id == "scheduler_recovery")
            .ok_or("missing event scheduler")?;
        stage
            .inputs
            .insert("semantic_sv".into(), "frontend/startup.json".into());
        stage.args.push("--startup-json".into());
        Ok(runner)
    }
    fn command(
        &self,
        s: &Stage,
        dir: &Path,
        inputs: &Map<String, PathBuf>,
    ) -> Result<Vec<OsString>> {
        let mut cmd: Vec<OsString> = vec![self.binary.into(), s.tool.clone().into()];
        for a in &s.args {
            let v = if let Some(k) = a.strip_prefix('@') {
                inputs
                    .get(k)
                    .ok_or_else(|| format!("missing {} input {k}", s.id))?
                    .as_os_str()
                    .into()
            } else if let Some(k) = a.strip_prefix("$out/") {
                dir.join(k).into_os_string()
            } else {
                a.into()
            };
            cmd.push(v);
        }
        Ok(cmd)
    }

    fn run_stage(&self, seq: usize, s: &Stage, ctx: &mut Context) -> Result<(Value, PathBuf)> {
        let mut inputs = Map::new();
        for (k, ref_id) in &s.inputs {
            let path = ctx
                .files
                .get(ref_id)
                .ok_or_else(|| format!("stage {}: missing input {k}: {ref_id}", s.id))?;
            inputs.insert(k.clone(), path.clone());
        }
        inputs.insert("rust_frontend".into(), self.binary.into());
        let mut hashes = Map::new();
        let mut input_meta = Map::new();
        for (k, p) in &inputs {
            let sha = if k == "rust_frontend" {
                self.engine_hash.clone()
            } else {
                hash(p)?
            };
            input_meta.insert(k, json!({"path":p,"sha256":sha}));
            hashes.insert(k, sha);
        }
        let package = &self.engine_hash;
        let signature = json!({"runner_version":VERSION,"stage_id":s.id,"tool":s.tool,"tool_sha256":null,
            "package_sha256":package,"inputs":hashes,"params":s.params,
            "command_arguments":s.args,"outputs":s.outputs,"check":s.verify,"native_runner":"v1"});
        let fingerprint = format!("{:x}", Sha256::digest(signature.to_string().as_bytes()));
        let dir = ctx
            .work
            .join("stages")
            .join(format!("{seq:02}_{}", s.id))
            .join(&fingerprint[..20]);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let done = dir.join("done.json");
        let paths: Map<_, _> = s.outputs.iter().map(|k| (k.clone(), dir.join(k))).collect();
        let artifacts = || -> Result<Value> {
            let mut out = Map::new();
            for (k, p) in &paths {
                out.insert(k, json!({"path":p,"sha256":hash(p)?}));
            }
            Ok(json!(out))
        };
        if let Ok(previous) = read_json::<Value>(&done)
            && previous["status"] == "PASS"
            && previous["fingerprint"] == fingerprint
            && let Ok(outputs) = artifacts()
            && previous["outputs"] == outputs
        {
            return Ok((
                json!({"seq":seq,"stage":s.id,"fingerprint":fingerprint,"cached":true,"elapsed_sec":0.0,"outputs":outputs}),
                dir,
            ));
        }
        // A partial retry must not inherit an old output or a successful completion marker.
        for p in std::iter::once(&done).chain(paths.values()) {
            match fs::remove_file(p) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(format!("{}: {e}", p.display())),
            }
        }
        let cmd = self.command(s, &dir, &inputs)?;
        let start = Instant::now();
        let result = execute(
            &cmd,
            self.binary,
            &dir,
            ctx.timeout.max(s.minimum_timeout as f64),
        )
        .and_then(|_| {
            s.check(&dir)
                .and_then(|_| artifacts())
                .map_err(Failure::Failed)
        });
        let (status, outputs, error) = match result {
            Ok(outputs) => ("PASS", outputs, String::new()),
            Err(Failure::Timeout(t)) => ("TIMEOUT", json!({}), format!("timeout after {t}s")),
            Err(Failure::Failed(e)) => ("FAIL", json!({}), e),
        };
        let cmd: Vec<_> = cmd.iter().map(|s| s.to_string_lossy()).collect();
        let row = json!({"runner_version":VERSION,"stage":s.id,"seq":seq,"fingerprint":fingerprint,"tool":s.tool,"command":cmd,
            "package_sha256":package,"inputs":input_meta,"params":s.params,"status":status,"elapsed_sec":start.elapsed().as_secs_f64(),"failure":error,
            "stdout":dir.join("stdout.log"),"stderr":dir.join("stderr.log"),"outputs":outputs});
        record(&done, &row)?;
        Ok((row, dir))
    }

    pub fn run(&self, opts: &Options, log: &mut String) -> Result<()> {
        use std::fmt::Write;
        let work = absolute(&opts.workdir)?;
        let dis = absolute(&opts.dis)?;
        if !dis.is_file() {
            return Err(format!("missing .dis: {}", dis.display()));
        }
        crate::disassembly::parse(&file_text(&dis)?)?;
        if !opts.timeout.is_finite() || opts.timeout < 0.0 {
            return Err("timeout must be finite and nonnegative".into());
        }
        if let Some(stop) = &opts.stop_after
            && !self.pipeline.stage.iter().any(|s| s.id == *stop)
        {
            return Err(format!("unknown production stage {stop}"));
        }
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(work.join(".runner.lock"))
            .map_err(|e| e.to_string())?;
        lock.lock().map_err(|e| e.to_string())?;
        let mut ctx = Context {
            files: Map::from([("$dis".into(), dis.clone())]),
            work: &work,
            timeout: opts.timeout,
        };
        let mut rows = Vec::new();
        let manifest = work.join("manifest.json");
        let out = absolute(&opts.output)?;
        let count = opts
            .stop_after
            .as_ref()
            .and_then(|stop| self.pipeline.stage.iter().position(|s| s.id == *stop))
            .map_or(self.pipeline.stage.len(), |i| i + 1);
        let stages = &self.pipeline.stage[..count];
        let package = &self.engine_hash;
        for (seq, s) in stages.iter().enumerate() {
            let (row, dir) = self.run_stage(seq, s, &mut ctx)?;
            rows.push(row);
            record(
                &manifest,
                &json!({"version":VERSION,"package_sha256":package,"workdir":work,"stages":rows}),
            )?;
            let row = rows.last().unwrap();
            if row["cached"] != true && row["status"] != "PASS" {
                return Err(format!(
                    "stage {} {}: {}; see {}",
                    s.id,
                    row["status"],
                    row["failure"],
                    dir.display()
                ));
            }
            for k in &s.outputs {
                ctx.files.insert(format!("{}/{k}", s.id), dir.join(k));
            }
            writeln!(
                log,
                "[{seq:02}] {}: {} {:.2}s",
                s.id,
                if row["cached"] == true {
                    "CACHE"
                } else {
                    "PASS"
                },
                row["elapsed_sec"].as_f64().unwrap_or(0.0)
            )
            .unwrap();
            if opts.stop_after.as_deref() == Some(&s.id) {
                record(
                    &with_suffix(&out, ".partial.json"),
                    &json!({"version":VERSION,"stopped_after":s.id,"stage_dir":dir,"manifest":manifest}),
                )?;
                return Ok(());
            }
        }
        let src = &ctx.files["structural_raw/structural.v"];
        let behavioral = &ctx.files["projection25_apply/projection25.sv"];
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        fs::copy(src, &out).map_err(|e| e.to_string())?;
        let digest = hash(&out)?;
        let source_hash = hash(behavioral)?;
        record(
            &with_suffix(&out, ".production.json"),
            &json!({"version":VERSION,"input_dis":dis,"input_dis_sha256":hash(&dis)?,
            "output_structural":out,"output_sha256":digest,"behavioral25":behavioral,"behavioral25_sha256":source_hash,
            "strict":read_json::<Value>(&ctx.files["structural_strict/strict.json"])?,"manifest":manifest,"result":"PASS",
            "note":"This runner currently stops at the strict raw structural stage. The fixed-point area backend is the next production integration stage."}),
        )?;
        writeln!(
            log,
            "output={}\noutput_sha256={digest}\nbehavioral25_sha256={source_hash}\nRESULT: PASS",
            out.display()
        )
        .unwrap();
        Ok(())
    }
}
struct Context<'a> {
    files: Map<String, PathBuf>,
    work: &'a Path,
    timeout: f64,
}
fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Options::parse_from(args);
    let binary = std::env::current_exe().map_err(|e| e.to_string())?;
    let r = Runner::new(&binary)?;
    let mut log = String::new();
    r.run(&a, &mut log).map_err(|e| format!("{log}{e}"))?;
    Ok(log)
}
