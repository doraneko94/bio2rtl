//! Create an isolated source tree directly from a pinned Git revision.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "bio2rtl-cert-parity-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub fn extract_from(root: &Path, commit: &str, paths: &[&str]) -> Result<()> {
    let repo = std::env::var_os("BIO2RTL_PYTHON_REFERENCE")
        .unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into());
    fs::create_dir_all(root)?;
    let mut git = Command::new("git")
        .current_dir(&repo)
        .args(["archive", commit, "--"])
        .args(paths)
        .stdout(Stdio::piped())
        .spawn()?;
    let tar = Command::new("tar")
        .args(["-xf", "-"])
        .current_dir(root)
        .stdin(git.stdout.take().ok_or("git archive stdout")?)
        .status()?;
    if !git.wait()?.success() || !tar.success() {
        return Err(format!(
            "could not extract fixed Python reference {commit} from {}",
            Path::new(&repo).display()
        )
        .into());
    }
    Ok(())
}
