//! Replay the standalone frontend against the fixed Python stdout and report files.
use super::*;
#[derive(Deserialize)]
pub(super) struct Cases {
    reference: String,
    rejections: Map<String, Map<String, Rejection>>,
    programs: Map<String, Map<String, Map<String, String>>>,
}

#[derive(Deserialize)]
struct Rejection {
    code: i32,
    reason: String,
    #[serde(default)]
    unwritten_reports: Vec<String>,
}

impl Cases {
    pub fn load() -> Result<Self> {
        let cases: Self = serde_json::from_str(include_str!("semantic.json"))?;
        assert_eq!(cases.reference, "dfd4404c62a69fbb31668eb59855832d518548c9");
        Ok(cases)
    }
    pub fn replay(
        &self,
        binary: &Path,
        dis: &Path,
        digest: &str,
        shifts: &ShiftFixture,
    ) -> Result<()> {
        let Some(modes) = self.programs.get(digest) else {
            return Ok(());
        };
        for (mode, files) in modes {
            let scratch = git_reference::Scratch::new()?;
            let dir = &scratch.0;
            fs::copy(dis, dir.join("input.dis"))?;
            let mut cmd = Command::new(binary);
            cmd.current_dir(dir)
                .env("PATH", dir.join("no-executables"))
                .arg("semantic-frontend")
                .args(["input.dis", "--output", "out.sv"]);
            if let Some((backend, _)) = mode.split_once('/') {
                cmd.args(["--backend", backend]);
            }
            let rejection = self.rejections.get(digest).and_then(|m| m.get(mode));
            for name in files
                .keys()
                .filter(|n| n.ends_with(".txt"))
                .chain(rejection.into_iter().flat_map(|r| &r.unwritten_reports))
            {
                cmd.arg(format!("--{}", name.trim_end_matches(".txt")))
                    .arg(name);
            }
            let r = cmd.output()?;
            let code = rejection.map_or(0, |e| e.code);
            let reason = rejection.map(|e| e.reason.as_str());
            if r.status.code() != Some(code)
                || String::from_utf8_lossy(&r.stderr).lines().last() != reason
            {
                return Err(format!(
                    "{} {mode}: {}",
                    dis.display(),
                    String::from_utf8_lossy(&r.stderr)
                )
                .into());
            }
            let expected_files: std::collections::BTreeSet<_> = files
                .keys()
                .filter(|name| name.as_str() != "stdout")
                .cloned()
                .chain(std::iter::once(String::from("input.dis")))
                .collect();
            let actual_files = fs::read_dir(dir)?
                .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
                .collect::<std::io::Result<_>>()?;
            if expected_files != actual_files {
                return Err(format!("{} {mode}: unexpected output file set", dis.display()).into());
            }
            for (file, expected) in files {
                let bytes = if file == "stdout" {
                    r.stdout.as_slice()
                } else {
                    &fs::read(dir.join(file))?
                };
                if !shifts.matches(bytes, expected) {
                    return Err(format!(
                        "{} {mode}: {file} differs from the Python reference",
                        dis.display()
                    )
                    .into());
                }
            }
        }
        Ok(())
    }
}
