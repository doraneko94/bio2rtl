//! Prepare isolated workspaces and publish verified compiler outputs.
use crate::project::{self, Project};
use clap::Parser;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "bio2rtl",
    version,
    about = "Compile BIO disassembly to TR-1um RTL and Xschem circuits.",
    after_help = "Analyze a linked listing: bio2rtl spec PROGRAM.dis\nGenerate a portable sampled core: bio2rtl deploy PROGRAM.dis\nConfigure an external event clock: bio2rtl init PROGRAM.dis --io SCL=16 --io SDA=17 --clock SCL\nCheck configuration: bio2rtl check PROGRAM.dis\nPrepare a host load image: bio2rtl prepare-imem PROGRAM.dis --firmware PROGRAM.bin --core 0 --out imem.bin\nGenerate benchmark:  bio2rtl benchmark PROGRAM.dis\nExport portable RTL and FPGA project: bio2rtl deploy PROGRAM.dis -o OUTPUT --board ulx3s-85"
)]
pub struct Build {
    /// Input BIO disassembly
    dis: PathBuf,
    /// Project TOML (default: beside the disassembly, then in the current directory)
    #[arg(short, long)]
    config: Option<PathBuf>,
    /// Complete build directory
    #[arg(long, default_value = "build")]
    build_dir: PathBuf,
    /// Xschem output directory (default: <build-dir>/xschem)
    #[arg(short = 'o', long, visible_alias = "xschem-dir")]
    output_dir: Option<PathBuf>,
    /// Persistent isolated compiler workspace
    #[arg(long)]
    work_dir: Option<PathBuf>,
    /// Keep the automatically created temporary workspace
    #[arg(long)]
    keep_work: bool,
    /// Reuse cached stages in --work-dir and refresh compiler sources
    #[arg(long, requires = "work_dir")]
    reuse_work: bool,
    /// Skip final structural verification
    #[arg(long)]
    no_verify: bool,
    /// Stream compiler and verifier output
    #[arg(short, long)]
    verbose: bool,
}
pub fn parse(args: &[OsString]) -> Build {
    Build::parse_from(std::iter::once(OsString::from("bio2rtl")).chain(args.iter().cloned()))
}

type Result<T> = std::result::Result<T, String>;
fn error(p: &Path, e: io::Error) -> String {
    format!("{}: {e}", p.display())
}

pub(crate) struct TempDir {
    pub(crate) path: PathBuf,
    keep: bool,
}
impl TempDir {
    pub(crate) fn new(parent: &Path) -> Result<Self> {
        static ID: AtomicUsize = AtomicUsize::new(0);
        fs::create_dir_all(parent).map_err(|e| error(parent, e))?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        loop {
            let path = parent.join(format!(
                ".bio2rtl-work-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            match builder.create(&path) {
                Ok(()) => return Ok(Self { path, keep: false }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(error(&path, e)),
            }
        }
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

pub(crate) fn locks(paths: &[&Path]) -> Result<Vec<File>> {
    let mut held = Vec::new();
    // All writers take canonical destination locks in the same order. The
    // locks stay outside the directories which are renamed during publication.
    for path in paths.iter().copied().collect::<BTreeSet<_>>() {
        let digest = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let file = std::env::temp_dir().join(format!("bio2rtl-{digest:x}.lock"));
        let handle = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&file)
            .map_err(|e| error(&file, e))?;
        handle.lock().map_err(|e| error(&file, e))?;
        held.push(handle);
    }
    Ok(held)
}

pub(crate) fn copy_tree(from: &Path, to: &Path, engine: bool) -> Result<()> {
    fs::create_dir_all(to).map_err(|e| error(to, e))?;
    for e in fs::read_dir(from).map_err(|e| error(from, e))? {
        let e = e.map_err(|e| error(from, e))?;
        let name = e.file_name();
        let src = e.path();
        let dest = to.join(&name);
        if engine
            && (matches!(
                name.to_str(),
                Some(
                    ".git"
                        | ".venv"
                        | "__pycache__"
                        | ".pytest_cache"
                        | ".mypy_cache"
                        | "build"
                        | "target"
                        | "input"
                )
            ) || name.to_string_lossy().starts_with(".bio2rtl-work-"))
        {
            continue;
        }
        if src.is_dir() {
            copy_tree(&src, &dest, engine)?;
        } else {
            fs::copy(&src, &dest).map_err(|e| error(&src, e))?;
        }
    }
    Ok(())
}

pub(crate) fn engine_root() -> Option<PathBuf> {
    [
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR"))),
        std::env::current_dir().ok(),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.join("technology/tr1um_cell_area.json").is_file())
}

/// Restore the bundled resources under the same relative names used in a checkout.
pub(crate) fn unpack_assets(prefix: &str, destination: &Path) -> Result<()> {
    const ASSETS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/assets.rs"));
    for &(name, bytes) in ASSETS {
        if Path::new(name).starts_with(prefix) {
            let out = destination.join(name);
            let parent = out.parent().unwrap();
            fs::create_dir_all(parent).map_err(|e| error(parent, e))?;
            fs::write(&out, bytes).map_err(|e| error(&out, e))?;
        }
    }
    Ok(())
}

struct Publication {
    temp: TempDir,
    destination: PathBuf,
    has_backup: bool,
    installed: bool,
}
#[derive(Clone, Copy)]
enum Staging {
    Copy,
    MoveTemporary,
}

impl Publication {
    fn prepare(from: &Path, dst: &Path, staging: Staging) -> Result<Self> {
        let parent = dst.parent().ok_or("cannot replace a filesystem root")?;
        if dst.exists() && !dst.is_dir() {
            return Err(format!("output is not a directory: {}", dst.display()));
        }
        let temp = TempDir::new(parent)?;
        let next = temp.path.join("next");
        match staging {
            Staging::Copy => copy_tree(from, &next, false)?,
            Staging::MoveTemporary => match fs::rename(from, &next) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                    copy_tree(from, &next, false)?
                }
                Err(e) => return Err(error(from, e)),
            },
        }
        Ok(Self {
            temp,
            destination: dst.into(),
            has_backup: false,
            installed: false,
        })
    }
    fn install(&mut self) -> Result<()> {
        if self.destination.exists() {
            fs::rename(&self.destination, self.temp.path.join("previous"))
                .map_err(|e| error(&self.destination, e))?;
            self.has_backup = true;
        }
        fs::rename(self.temp.path.join("next"), &self.destination)
            .map_err(|e| error(&self.destination, e))?;
        self.installed = true;
        Ok(())
    }
    fn rollback(&mut self) -> Result<()> {
        if self.installed {
            fs::rename(&self.destination, self.temp.path.join("failed"))
                .map_err(|e| error(&self.destination, e))?;
        }
        if self.has_backup {
            fs::rename(self.temp.path.join("previous"), &self.destination)
                .map_err(|e| error(&self.destination, e))?;
        }
        Ok(())
    }
}

fn install_all(dest: &mut [Publication]) -> Result<()> {
    for i in 0..dest.len() {
        if let Err(e) = dest[i].install() {
            for item in dest[..=i].iter_mut().rev() {
                if let Err(restore) = item.rollback() {
                    item.temp.keep = true;
                    return Err(format!(
                        "{e}; restore failed: {restore}, saved outputs at {}",
                        item.temp.path.display()
                    ));
                }
            }
            return Err(e);
        }
    }
    Ok(())
}

pub(crate) fn replace_directory(source: &Path, destination: &Path) -> Result<()> {
    install_all(&mut [Publication::prepare(source, destination, Staging::Copy)?])
}

fn publish(generated: &Path, build: &Path, out: &Path, disposable: bool) -> Result<()> {
    let inside = out.strip_prefix(build).ok();
    // A custom subdirectory may be inside xschem itself. Copy from the separate
    // workspace in that case so the requested duplicate never includes itself.
    let staging = if disposable && inside.is_none_or(|p| p == Path::new("xschem")) {
        Staging::MoveTemporary
    } else {
        Staging::Copy
    };
    let mut dest = vec![Publication::prepare(generated, build, staging)?];
    if let Some(sub) = inside {
        if sub != Path::new("xschem") {
            let path = dest[0].temp.path.join("next").join(sub);
            if path.exists() {
                fs::remove_dir_all(&path).map_err(|e| error(&path, e))?;
            }
            copy_tree(&generated.join("xschem"), &path, false)?;
        }
    } else {
        let schematics = dest[0].temp.path.join("next/xschem");
        dest.push(Publication::prepare(&schematics, out, Staging::Copy)?);
    }
    install_all(&mut dest)
}

fn wait_resources(child: &mut std::process::Child) -> io::Result<(ExitStatus, Option<u64>)> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::ExitStatusExt;
        let mut status = 0;
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
        loop {
            // wait4 writes both values on success and reaps only this child.
            let pid = unsafe {
                libc::wait4(
                    child.id() as libc::pid_t,
                    &mut status,
                    0,
                    usage.as_mut_ptr(),
                )
            };
            if pid >= 0 {
                let rss = unsafe { usage.assume_init() }.ru_maxrss;
                return Ok((ExitStatus::from_raw(status), u64::try_from(rss).ok()));
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok((child.wait()?, None))
    }
}

struct Workspace<'a> {
    path: &'a Path,
    dis: &'a Path,
    config: &'a Path,
    executable: PathBuf,
    verbose: bool,
}
impl Workspace<'_> {
    fn stage(&self, stage: &str, label: &str) -> Result<Value> {
        let path = self.path.join("build/bio2rtl_cli.log");
        let mut log = File::options()
            .append(true)
            .create(true)
            .open(&path)
            .map_err(|e| error(&path, e))?;
        let mut cmd = Command::new(&self.executable);
        cmd.arg(stage)
            .arg(self.path)
            .current_dir(self.path)
            .env("BIO2RTL_RUST_FRONTEND", &self.executable)
            .env("BIO2RTL_CLI_INPUT_DIS", self.dis)
            .env("BIO2RTL_CLI_CONFIG", self.config)
            .env(
                "BIO2RTL_WORKSPACE_DIS",
                self.path.join("input").join(self.dis.file_name().unwrap()),
            )
            .env(
                "BIO2RTL_WORKSPACE_CONFIG",
                self.path.join("input/bio2rtl.toml"),
            );
        writeln!(
            log,
            "$ {} {stage} {}",
            self.executable.display(),
            self.path.display()
        )
        .map_err(|e| error(&path, e))?;
        if !self.verbose {
            println!("{label}");
            cmd.stdout(Stdio::from(log.try_clone().map_err(|e| error(&path, e))?))
                .stderr(Stdio::from(log.try_clone().map_err(|e| error(&path, e))?));
        }
        let start = Instant::now();
        let mut child = cmd.spawn().map_err(|e| format!("{stage}: {e}"))?;
        let (status, rss) = wait_resources(&mut child).map_err(|e| format!("{stage}: {e}"))?;
        let measurement = json!({"stage":stage,"elapsed_s":start.elapsed().as_secs_f64(),"peak_rss_kib":rss,"exit_code":status.code()});
        writeln!(log, "BIO2RTL_STAGE {measurement}").map_err(|e| error(&path, e))?;
        if !status.success() {
            let mut file = File::open(&path).map_err(|e| error(&path, e))?;
            let len = file.metadata().map_err(|e| error(&path, e))?.len();
            file.seek(SeekFrom::Start(len.saturating_sub(12000)))
                .map_err(|e| error(&path, e))?;
            let mut tail = Vec::new();
            file.read_to_end(&mut tail).map_err(|e| error(&path, e))?;
            return Err(format!(
                "compiler stage failed ({stage}, {status})\n{}\nFull log: {}",
                String::from_utf8_lossy(&tail),
                path.display()
            ));
        }
        Ok(measurement)
    }
}

fn result_summary(build: &Path, out: &Path, cfg: &Project) -> String {
    use std::fmt::Write;
    let read = |name: &str| {
        fs::read(build.join(name))
            .ok()
            .and_then(|s| serde_json::from_slice::<Value>(&s).ok())
            .unwrap_or(Value::Null)
    };
    let map = read("stage7_declarative_mapper_report.json");
    let mut parts = Vec::new();
    for (k, unit) in [("total_cells", "cells"), ("dffr", "DFFR")] {
        if let Some(n) = map[k].as_u64() {
            parts.push(format!("{n} {unit}"));
        }
    }
    if let Some(n) = map["area_um2"].as_f64() {
        let formatted = format!("{n:.2}");
        let (integer, dec) = formatted.split_once('.').unwrap();
        let mut groups: Vec<_> = integer
            .as_bytes()
            .rchunks(3)
            .map(|s| std::str::from_utf8(s).unwrap())
            .collect();
        groups.reverse();
        parts.push(format!("{}.{dec} um^2", groups.join(",")));
    }
    let mut s = format!("BUILD PASS: {}", cfg.name);
    if !parts.is_empty() {
        write!(s, " — {}", parts.join(", ")).unwrap();
    }
    if cfg.timing.quantum_sampled {
        s.push_str("\nMapped sampled logic and official timing proof scopes: sampled_proof.json\n");
    } else if cfg.mode != crate::timing::Mode::EventEquivalent {
        s.push_str("\nIndependent clocked GPIO proof: clocked_pad_proof.json\n")
    } else {
        s.push_str("\nIndependent BIO pin equivalence is checked separately by tools/bio_reference/check_suite.sh\n");
    }
    let report = read("io_report.json");
    if let Some(rows) = report["io"].as_array().filter(|r| !r.is_empty()) {
        s.push_str("Inferred external I/O:\n");
        for r in rows {
            let k = r["electrical_kind"].as_str().unwrap_or_default();
            let label = match k {
                "direct_input" => "input",
                "open_drain" => "open-drain",
                "bidirectional_gpio" => "bidirectional",
                "bidirectional_gpio_no_readback" => "bidirectional output/no-readback",
                "push_pull_output" => "push-pull output",
                "push_pull_output_readback" => "push-pull output/readback",
                "push_pull_constant_output" => "constant push-pull output",
                _ => k,
            };
            write!(
                s,
                "  {}: BIO GPIO{} -> {label}",
                r["name"].as_str().unwrap_or_default(),
                r["bio_gpio"]
            )
            .unwrap();
            if let Some(support) = r["support"].as_str().filter(|s| !s.is_empty()) {
                write!(s, "; support={support}").unwrap();
            }
            s.push('\n');
        }
        if report["power_pins"]
            .as_array()
            .is_some_and(|p| !p.is_empty())
        {
            s.push_str("  VDD/VSS: fixed TR-1um power pins\n");
        }
    }
    writeln!(
        s,
        "Build:   {}\nXschem:  {}",
        build.display(),
        out.display()
    )
    .unwrap();
    for suffix in ["_core.sch", "_tb.sym", "_fullchip.sch"] {
        let p = out.join(format!("{}{suffix}", cfg.name));
        if p.exists() {
            writeln!(s, "READY:   {}", p.display()).unwrap();
        }
    }
    s
}

pub fn build(args: Build) -> Result<String> {
    let dis = project::disassembly(&args.dis)?;
    let config = project::config_for(&dis, args.config.as_deref())?;
    let (cfg, expanded) = project::resolve_file(&dis, &config)?;
    crate::timing::profile(&cfg)?;
    let expanded = expanded
        .map(|t| toml::to_string(&t))
        .transpose()
        .map_err(|e| e.to_string())?;
    let build = project::absolute(&args.build_dir)?;
    let out = match &args.output_dir {
        Some(p) => project::absolute(p)?,
        None => build.join("xschem"),
    };
    let engine = engine_root();
    let in_engine_assets = |path: &Path| {
        ["bio2rtl", "semantic_frontend", "technology", "tools"]
            .iter()
            .any(|d| {
                engine
                    .as_ref()
                    .is_some_and(|root| path.starts_with(root.join(d)))
            })
    };
    let mut temp = if args.work_dir.is_none() {
        // A sibling workspace keeps the default publication on the same mount.
        // Preserve an explicit temp location and the location of kept workspaces.
        let system_temp = std::env::temp_dir();
        let parent = build
            .parent()
            .filter(|p| {
                !args.keep_work && std::env::var_os("TMPDIR").is_none() && !in_engine_assets(p)
            })
            .unwrap_or(&system_temp);
        Some(TempDir::new(parent)?)
    } else {
        None
    };
    let work = if let Some(p) = &args.work_dir {
        project::absolute(p)?
    } else {
        temp.as_ref().unwrap().path.join("project")
    };
    for p in [&work, &build, &out] {
        if engine.as_ref().is_some_and(|root| root.starts_with(p))
            || dis.starts_with(p)
            || config.starts_with(p)
        {
            return Err(format!(
                "destination {} contains compiler sources or project inputs",
                p.display()
            ));
        }
    }
    if work.starts_with(&build)
        || build.starts_with(&work)
        || work.starts_with(&out)
        || out.starts_with(&work)
        || build.starts_with(&out)
    {
        return Err(
            "workspace, build directory and Xschem output would overwrite one another".into(),
        );
    }
    if in_engine_assets(&work) {
        return Err("workspace is inside a compiler asset directory".into());
    }
    let _locks = if temp.is_some() && !args.keep_work {
        locks(&[&build, &out])?
    } else {
        locks(&[&work, &build, &out])?
    };
    if work == project::absolute(&std::env::temp_dir())?
        || std::env::var_os("HOME").is_some_and(|h| Path::new(&h) == work)
    {
        return Err("workspace must be a project directory".into());
    }
    if args.reuse_work && work.join("build").is_dir() {
        let old = work.join("input");
        let same = |key: &Path, source: &Path| {
            crate::file_hash::sha256(key)
                .ok()
                .zip(crate::file_hash::sha256(source).ok())
                .is_some_and(|(a, b)| a == b)
        };
        let previous = old.join("bio2rtl.toml");
        let same_config = match &expanded {
            Some(text) => fs::read(previous).ok().as_deref() == Some(text.as_bytes()),
            None => same(&previous, &config),
        };
        if !same_config || !same(&old.join(dis.file_name().unwrap()), &dis) {
            fs::remove_dir_all(work.join("build")).map_err(|e| error(&work, e))?;
        }
    }
    if work.exists() && !args.reuse_work {
        fs::remove_dir_all(&work).map_err(|e| error(&work, e))?;
    }
    if let Some(root) = &engine {
        copy_tree(&root.join("technology"), &work.join("technology"), true)?;
    } else {
        unpack_assets("technology", &work)?;
    }
    let input = work.join("input");
    fs::create_dir_all(&input).map_err(|e| error(&input, e))?;
    fs::copy(&dis, input.join(dis.file_name().unwrap())).map_err(|e| error(&dis, e))?;
    if let Some(text) = expanded {
        fs::write(input.join("bio2rtl.toml"), text).map_err(|e| error(&config, e))?;
    } else {
        fs::copy(&config, input.join("bio2rtl.toml")).map_err(|e| error(&config, e))?;
    }
    let generated = work.join("build");
    fs::create_dir_all(&generated).map_err(|e| error(&generated, e))?;
    if let Some(temp) = &mut temp {
        temp.keep = args.keep_work;
    }
    let job = Workspace {
        path: &work,
        dis: &dis,
        config: &config,
        executable: std::env::current_exe().map_err(|e| e.to_string())?,
        verbose: args.verbose,
    };
    let result = (|| {
        let compile = job.stage(
            "compile-workspace",
            "[1/2] Compiling semantic model, architecture and physical mapping...",
        )?;
        let verify = if args.no_verify {
            println!("[2/2] Verification skipped by --no-verify");
            None
        } else {
            Some(job.stage(
                if cfg.physical_support {
                    "verify-fullchip"
                } else {
                    "verify-core"
                },
                "[2/2] Verifying generated artifacts...",
            )?)
        };
        crate::timing::write_spec(&generated, &cfg, &dis, compile, verify)?;
        let x = generated.join("xschem");
        if !x.is_dir() {
            return Err("compiler completed without build/xschem".into());
        }
        let manifest =
            crate::project_cli::manifest_text(&dis, &config, &cfg, &build, &out, args.no_verify)?;
        fs::write(x.join("BIO2RTL_CLI_MANIFEST.json"), manifest).map_err(|e| error(&x, e))?;
        publish(&generated, &build, &out, temp.is_some() && !args.keep_work)?;
        Ok(result_summary(&build, &out, &cfg))
    })();
    if temp.is_some() && args.keep_work {
        match result {
            Ok(mut s) => {
                s.push_str(&format!("WORK: {}\n", work.display()));
                return Ok(s);
            }
            Err(e) => return Err(format!("{e}\nWORK: {}", work.display())),
        }
    }
    result
}

#[cfg(test)]
mod publication_tests {
    use super::*;

    fn source(dir: &Path) -> PathBuf {
        let p = dir.join("generated");
        fs::create_dir_all(p.join("xschem")).unwrap();
        fs::write(p.join("proof.json"), "{}").unwrap();
        fs::write(p.join("xschem/core.sch"), "circuit").unwrap();
        p
    }

    #[test]
    fn temporary_builds_move_without_copying_but_kept_workspaces_remain_complete() {
        for (sub, disposable) in [
            (Some("xschem"), true),
            (None, true),
            (Some("xschem/alternate"), true),
            (Some("xschem"), false),
            (None, false),
        ] {
            let temp = TempDir::new(&std::env::temp_dir()).unwrap();
            let generated = source(&temp.path);
            let published = temp.path.join("published");
            let out = sub.map_or_else(|| temp.path.join("external"), |s| published.join(s));
            fs::create_dir_all(&published).unwrap();
            fs::write(published.join("stale"), "").unwrap();
            #[cfg(unix)]
            let before = {
                use std::os::unix::fs::MetadataExt;
                fs::metadata(generated.join("proof.json")).unwrap().ino()
            };
            publish(&generated, &published, &out, disposable).unwrap();
            assert!(!published.join("stale").exists());
            assert_eq!(fs::read(out.join("core.sch")).unwrap(), b"circuit");
            assert_eq!(
                fs::read(published.join("xschem/core.sch")).unwrap(),
                b"circuit"
            );
            assert_eq!(fs::read(published.join("proof.json")).unwrap(), b"{}");
            if disposable && sub.is_none_or(|s| s == "xschem") {
                assert!(!generated.exists());
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    assert_eq!(
                        fs::metadata(published.join("proof.json")).unwrap().ino(),
                        before
                    );
                }
            } else {
                assert!(generated.join("proof.json").is_file());
                assert!(generated.join("xschem/core.sch").is_file());
            }
            if sub == Some("xschem/alternate") {
                assert!(!out.join("alternate").exists());
            }
        }
    }

    #[test]
    fn external_output_error_preserves_previously_published_results() {
        let temp = TempDir::new(&std::env::temp_dir()).unwrap();
        let generated = source(&temp.path);
        let published = temp.path.join("published");
        let external = temp.path.join("external");
        fs::create_dir(&published).unwrap();
        fs::write(published.join("previous"), "old").unwrap();
        fs::write(&external, "existing file").unwrap();
        assert!(publish(&generated, &published, &external, true).is_err());
        assert_eq!(fs::read(published.join("previous")).unwrap(), b"old");
        assert_eq!(fs::read(external).unwrap(), b"existing file");
    }
}
