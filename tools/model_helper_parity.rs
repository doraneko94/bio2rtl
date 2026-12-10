//! Compare the generated compatibility command's observable result with the archived command.
use super::{Path, PathBuf, Result, fs};
use std::{ffi::OsString, process::Command};

fn executable(candidate: Option<&Path>) -> Result<OsString> {
    if let Some(path) = candidate {
        return Ok(fs::canonicalize(path)?.into());
    }
    if let Some(path) = std::env::var_os("BIO2RTL_RUST_FRONTEND") {
        return Ok(fs::canonicalize(path)?.into());
    }
    let example = std::env::current_exe()?;
    let profile = example
        .parent()
        .and_then(Path::parent)
        .ok_or("missing Cargo profile")?;
    let name = format!("bio2rtl{}", std::env::consts::EXE_SUFFIX);
    let parent = profile.parent().ok_or("missing Cargo target directory")?;
    [profile.join(&name), parent.join("release").join(&name)]
        .into_iter()
        .find(|path| path.is_file())
        .map(Into::into)
        .ok_or_else(|| "set BIO2RTL_RUST_FRONTEND to the native executable".into())
}

pub(super) fn compare(
    reference: &Path,
    build: &Path,
    name: &str,
    candidate: Option<&Path>,
) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for dir in [reference, build] {
            if fs::metadata(dir.join("spice/prepare_local_models.py"))?
                .permissions()
                .mode()
                & 0o111
                == 0
            {
                return Err("model helper is not executable".into());
            }
        }
    }
    let temp = reference.join("model helper replay");
    fs::create_dir(&temp)?;
    let netlist = temp.join(format!("{name}_core.spice"));
    let helper = temp.join("prepare_local_models.py");
    let out = temp.join("tr1um_local_models.inc");
    let direct = temp.join("技術 PDK");
    fs::create_dir_all(direct.join("libs.tech"))?;
    let binary = executable(candidate)?;
    let python = std::env::var_os("BIO2RTL_PYTHON").unwrap_or_else(|| "python3".into());
    for (pdk_root, pdk) in [
        (None, None),
        (Some(direct.clone()), Some("ignored")),
        (Some(PathBuf::from("~/custom cells")), Some("製造プロセス")),
        (Some(PathBuf::from("relative/./foundry")), Some("TR-1um")),
    ] {
        let run = |mut cmd: Command| -> Result<Vec<u8>> {
            cmd.current_dir(&temp)
                .env("HOME", &temp)
                .env("BIO2RTL_RUST_FRONTEND", &binary)
                .env_remove("PDK_ROOT")
                .env_remove("PDK");
            if let Some(root) = &pdk_root {
                cmd.env("PDK_ROOT", root);
            }
            if let Some(pdk) = pdk {
                cmd.env("PDK", pdk);
            }
            if out.exists() {
                fs::remove_file(&out)?;
            }
            let result = cmd.output()?;
            if !result.status.success()
                || result.stdout != format!("{}\n", out.display()).as_bytes()
            {
                return Err(format!("model exporter failed for {name}: {result:?}").into());
            }
            Ok(fs::read(&out)?)
        };
        let script = |dir: &Path| -> Result<Vec<u8>> {
            fs::copy(dir.join("spice/prepare_local_models.py"), &helper)?;
            let mut cmd = Command::new(&python);
            cmd.arg(&helper);
            run(cmd)
        };
        let expected = script(reference)?;
        if script(build)? != expected {
            return Err(format!("{name}: exported model list differs from Python").into());
        }
        fs::copy(
            build.join("spice").join(netlist.file_name().unwrap()),
            &netlist,
        )?;
        let mut native = Command::new(&binary);
        native.arg("prepare-local-models").arg(&netlist);
        if run(native)? != expected {
            return Err(
                format!("{name}: model list from SPICE instances differs from Python").into(),
            );
        }
        fs::remove_file(&netlist)?;
    }
    Ok(())
}
