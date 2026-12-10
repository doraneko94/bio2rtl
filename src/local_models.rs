//! Prepare PDK includes from the standard-cell instances in an exported SPICE core.
use crate::{project::absolute, xschem::write_file};
use clap::Parser;
use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fmt::Write,
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Parser)]
#[command(about = "Write tr1um_local_models.inc beside an exported core SPICE netlist")]
struct Args {
    /// Generated <project>_core.spice file.
    #[arg(required_unless_present = "directory", conflicts_with = "directory")]
    netlist: Option<PathBuf>,
    /// Write beside the exported compatibility launcher, using its original cell list.
    #[arg(long)]
    directory: Option<PathBuf>,
    #[arg(long, requires = "directory", allow_hyphen_values = true)]
    cell: Vec<String>,
}

fn expand_home(path: &Path) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Normal(first)) = components.next() else {
        return path.into();
    };
    let Some(user) = first.to_str().and_then(|s| s.strip_prefix('~')) else {
        return path.into();
    };
    let home = if user.is_empty() {
        env::home_dir()
    } else {
        #[cfg(unix)]
        {
            std::process::Command::new("getent")
                .args(["passwd", user])
                .output()
                .ok()
                .filter(|p| p.status.success())
                .and_then(|p| String::from_utf8(p.stdout).ok())
                .and_then(|s| s.lines().next()?.split(':').nth(5).map(PathBuf::from))
        }
        #[cfg(not(unix))]
        {
            None
        }
    };
    home.map_or_else(|| path.into(), |home| home.join(components.as_path()))
}

fn netlist_cells(netlist: &str) -> Result<BTreeSet<&str>, String> {
    let mut cells = BTreeSet::new();
    let mut subckt = false;
    let mut end = false;
    for line in netlist.lines().map(str::trim) {
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else {
            continue;
        };
        if first.eq_ignore_ascii_case(".subckt") {
            subckt = true;
        } else if first.eq_ignore_ascii_case(".ends") {
            end = true;
        } else if first.starts_with(['X', 'x']) {
            let cell = words
                .next_back()
                .ok_or_else(|| format!("missing model for {first}"))?;
            cells.insert(cell);
        }
    }
    if !subckt || !end {
        return Err("expected a generated SPICE core with .subckt and .ends".into());
    }
    Ok(cells)
}

fn include_text<'a>(cells: impl IntoIterator<Item = &'a str>, root: &Path) -> String {
    let root = root.display();
    let mut lines = format!(".include \"{root}/libs.tech/spice/models/models_IP62_mos_v2.lib\"\n");
    for cell in cells {
        writeln!(
            lines,
            ".include \"{root}/STDLIB/LogicCells/extracted/{cell}.extracted\""
        )
        .unwrap();
    }
    lines
}

pub(crate) fn run(args: &[OsString]) -> Result<String, String> {
    let args = Args::parse_from(args);
    let netlist;
    let (directory, cells) = if let Some(path) = args.netlist {
        let path = absolute(&path)?;
        netlist = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        (
            path.parent().ok_or("missing netlist directory")?.to_owned(),
            netlist_cells(&netlist)?,
        )
    } else {
        (
            absolute(&args.directory.ok_or("missing export directory")?)?,
            args.cell.iter().map(String::as_str).collect(),
        )
    };
    let pdk = expand_home(&PathBuf::from(
        env::var_os("PDK_ROOT").unwrap_or_else(|| "~/pdk".into()),
    ));
    let tech = pdk.join("libs.tech");
    let direct = match fs::metadata(&tech) {
        Ok(info) => info.is_dir(),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            false
        }
        Err(e) => return Err(format!("{}: {e}", tech.display())),
    };
    let root = if direct {
        pdk
    } else {
        pdk.join(env::var_os("PDK").unwrap_or_else(|| "TR-1um".into()))
    };
    // Match pathlib's spelling of relative include paths in the legacy exported file.
    let mut root: PathBuf = root
        .components()
        .filter(|c| *c != Component::CurDir)
        .collect();
    if root.as_os_str().is_empty() {
        root.push(".");
    }
    let out = directory.join("tr1um_local_models.inc");
    write_file(&out, &include_text(cells, &root))?;
    Ok(format!("{}\n", out.display()))
}
