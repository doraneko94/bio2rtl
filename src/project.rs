//! Read and validate the user-facing project TOML with the BIO v1.1 schema.
use crate::event_relation::quoted_name;
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use toml::{Table, Value};

pub(crate) mod ports;
mod sampled;
pub(crate) use sampled::Labels;

pub const SCHEMA: &str = "bio2rtl-project-v1.1";
pub const CLOCK_MODE: &str = "io_edges";
pub const TECHNOLOGY: &str = "TR-1um";
const SUPPORT: [&str; 5] = ["auto", "direct", "gpio_io", "gpio_o", "sda_io"];
static PIN_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*\z").unwrap());
static DECIMAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[+-]?[0-9](?:_?[0-9])*\z").unwrap());

pub struct Io {
    pub name: String,
    pub gpio: u8,
    pub support: String,
}

pub struct Project {
    pub(crate) ports: Option<ports::PortMap>,
    pub name: String,
    pub program: Option<String>,
    pub io: Vec<Io>,
    pub clock_source: String,
    pub mode: crate::timing::Mode,
    pub timing: crate::timing::Requirements,
    pub physical_support: bool,
}

fn identifier(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Boolean(true) => "True".into(),
        Value::Boolean(false) => "False".into(),
        _ => v.to_string(),
    }
}

pub fn valid_pin(name: &str) -> bool {
    PIN_NAME.is_match(name)
}

pub fn gpio_number(s: &str) -> Option<i64> {
    let s = s.trim();
    DECIMAL
        .is_match(s)
        .then(|| s.replace('_', "").parse().ok())
        .flatten()
}

fn gpio(v: &Value) -> Option<i64> {
    match v {
        Value::String(s) => gpio_number(s),
        Value::Integer(n) => Some(*n),
        Value::Boolean(b) => Some(i64::from(*b)),
        Value::Float(n) if n.is_finite() => Some(n.trunc() as i64),
        _ => None,
    }
}

fn supported_keys(table: &Table, keys: &[&str], scope: &str) -> Result<(), String> {
    let extra: BTreeSet<_> = table
        .keys()
        .filter(|k| !keys.contains(&k.as_str()))
        .collect();
    if extra.is_empty() {
        Ok(())
    } else {
        let fields = extra
            .into_iter()
            .map(|s| quoted_name(s))
            .collect::<Vec<_>>()
            .join(", ");
        Err(format!("unsupported {scope} keys: [{fields}]"))
    }
}

fn nonempty(s: Option<&Value>) -> Option<&str> {
    s?.as_str().filter(|s| !s.trim().is_empty())
}

impl Project {
    pub fn parse(cfg: &Table) -> Result<Self, String> {
        if cfg.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
            return Err(format!("schema must be '{SCHEMA}'"));
        }
        supported_keys(
            cfg,
            &[
                "schema",
                "program",
                "name",
                "io",
                "clock",
                "timing",
                "physical_support",
            ],
            "top-level config",
        )?;
        let name = nonempty(cfg.get("name")).ok_or("name must be a non-empty string")?;
        let program = cfg
            .get("program")
            .map(|v| nonempty(Some(v)).ok_or("program must be a non-empty string when present"))
            .transpose()?;
        let rows = cfg
            .get("io")
            .and_then(Value::as_array)
            .filter(|v| !v.is_empty())
            .ok_or("at least one [[io]] entry is required")?;
        let mut io = Vec::new();
        let mut names = BTreeSet::new();
        let mut gpios = BTreeSet::new();
        for (i, v) in rows.iter().enumerate() {
            let row = v
                .as_table()
                .filter(|r| {
                    r.contains_key("name")
                        && r.contains_key("gpio")
                        && r.keys()
                            .all(|k| matches!(k.as_str(), "name" | "gpio" | "support"))
                })
                .ok_or_else(|| {
                    format!("[[io]] entry {i} must contain name/gpio and may contain support")
                })?;
            let name = identifier(&row["name"]);
            if !valid_pin(&name) {
                return Err(format!(
                    "[[io]] name '{name}' must match [A-Za-z_][A-Za-z0-9_]*"
                ));
            }
            if !names.insert(name.clone()) {
                return Err(format!("duplicate [[io]] name '{name}'"));
            }
            let n = gpio(&row["gpio"])
                .ok_or_else(|| format!("[[io]] '{name}' gpio must be an integer"))?;
            if !(0..=31).contains(&n) {
                return Err(format!(
                    "[[io]] '{name}' GPIO{n} is outside the supported BIO GPIO range 0..31"
                ));
            }
            if !gpios.insert(n) {
                return Err(format!("BIO GPIO{n} is assigned to more than one [[io]]"));
            }
            let support = row
                .get("support")
                .map(identifier)
                .unwrap_or_else(|| "auto".into());
            if !SUPPORT.contains(&support.as_str()) {
                let choices = SUPPORT.map(quoted_name).join(", ");
                return Err(format!(
                    "[[io]] '{name}' support must be one of [{choices}], got '{support}'"
                ));
            }
            io.push(Io {
                name,
                gpio: n as u8,
                support,
            });
        }
        let clock = cfg
            .get("clock")
            .and_then(Value::as_table)
            .ok_or("[clock] is required")?;
        supported_keys(clock, &["mode", "source"], "[clock]")?;
        let mode = crate::timing::Mode::parse(clock.get("mode").and_then(Value::as_str))?;
        let timing = crate::timing::Requirements::parse(cfg.get("timing"), &names)?;
        let timed_shared = mode == crate::timing::Mode::TimingEquivalent
            && timing.quantum_sampled
            && timing.word_implementation == crate::timing::WordImplementation::Shared;
        if !timing.word_implementation.is_default()
            && mode != crate::timing::Mode::SampleEquivalent
            && !timed_shared
        {
            return Err("UNSUPPORTED: word implementation requires sample-equivalent mode or a timing-equivalent snapped shared datapath".into());
        }
        let source = clock
            .get("source")
            .map(identifier)
            .filter(|s| !s.is_empty())
            .ok_or("[clock].source is required")?;
        if !valid_pin(&source) {
            return Err(format!("invalid clock source {source}"));
        }
        if mode == crate::timing::Mode::EventEquivalent && !names.contains(&source) {
            return Err(format!(
                "[clock].source '{source}' is not declared by [[io]]"
            ));
        }
        if let Some(v) = cfg.get("physical_support") {
            let ps = v.as_table().ok_or("[physical_support] must be a table")?;
            supported_keys(ps, &["technology"], "[physical_support]")?;
            if ps.get("technology").and_then(Value::as_str) != Some(TECHNOLOGY) {
                return Err(format!(
                    "[physical_support].technology currently supports only '{TECHNOLOGY}'"
                ));
            }
        }
        Ok(Self {
            ports: None,
            name: name.into(),
            program: program.map(str::to_owned),
            io,
            mode,
            timing,
            clock_source: source,
            physical_support: cfg.contains_key("physical_support"),
        })
    }
}

pub(crate) fn project_name(stem: &str) -> String {
    let mut s = String::new();
    let mut separator = false;
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            if separator {
                s.push('_');
                separator = false;
            }
            s.push(c);
        } else {
            separator = true;
        }
    }
    let s = s.trim_matches('_');
    if s.is_empty() {
        "bio2rtl_project".into()
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        format!("p_{s}")
    } else {
        s.into()
    }
}

pub(crate) fn listing_name(dis: &Path) -> String {
    project_name(&dis.file_stem().unwrap_or_default().to_string_lossy())
}

pub(crate) fn default_output(name: &str, command: &str) -> PathBuf {
    let component = if valid_pin(name) {
        name.to_owned()
    } else {
        project_name(name)
    };
    Path::new("build").join(component).join(command)
}

pub(crate) fn reserve_output(path: &Path) -> Result<Vec<fs::File>, String> {
    let path = absolute(path)?;
    let locks = crate::build_cli::locks(&[&path])?;
    if path.exists()
        && (!path.is_dir()
            || fs::read_dir(&path)
                .map_err(|e| e.to_string())?
                .next()
                .is_some())
    {
        return Err(format!(
            "output destination {} must be new or empty; choose another directory with -o or move the previous results",
            path.display()
        ));
    }
    fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(locks)
}

pub(crate) fn read_table(path: &Path) -> Result<Table, String> {
    let input =
        fs::read_to_string(path).map_err(|e| format!("project config {}: {e}", path.display()))?;
    toml::from_str(&input).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn compact(raw: &Table) -> bool {
    ![
        "schema",
        "clock",
        "io",
        "timing",
        "physical_support",
        "program",
    ]
    .iter()
    .any(|k| raw.contains_key(*k))
}

pub(crate) fn resolve(
    dis: &Path,
    raw: &Table,
    infer_gpio: impl FnOnce() -> Result<(u32, u32, u32), String>,
) -> Result<(Project, Option<Table>), String> {
    let (expanded, ports) = if compact(raw) {
        let (table, ports) = sampled::expand(raw, dis, infer_gpio)?;
        (Some(table), ports)
    } else {
        (None, None)
    };
    let mut cfg = Project::parse(expanded.as_ref().unwrap_or(raw))?;
    cfg.ports = ports;
    if let Some(program) = &cfg.program
        && Path::new(program).file_name() != dis.file_name()
    {
        return Err(format!(
            "config program={program:?} does not match input {:?}; pass the matching .dis or update the config",
            dis.file_name().unwrap_or_default()
        ));
    }
    Ok((cfg, expanded))
}

pub(crate) fn setting_sources(cfg: &Project, raw: &Table) -> serde_json::Value {
    use serde_json::json;
    let short = compact(raw);
    let setting = |value: serde_json::Value, user: bool| {
        json!({
            "source": if value.is_null() {"unknown"} else if user {"user"} else {"default"}, "value": value
        })
    };
    let t = &cfg.timing;
    let field = |key: &str| raw.get("timing").is_some_and(|v| v.get(key).is_some());
    let pins = cfg.io.iter().map(|p| {
        let key = format!("GPIO{}",p.gpio);
        json!({"gpio":p.gpio,"gpio_source":if short {"machine"} else {"user"},
               "name":setting(json!(p.name),!short || cfg.ports.is_some() || raw.get("pins").is_some_and(|v| v.get(&key).is_some()))})
    }).collect::<Vec<_>>();
    json!({
        "project_name":setting(json!(cfg.name),raw.contains_key("name")),
        "mode":setting(json!(cfg.mode.name()),!short || raw.contains_key("mode")),
        "clock_hz":setting(json!(t.bio_clock_hz),true),
        "divider":setting(json!(t.quantum_divider_raw.filter(|q| q & 65535 == 0).map(|q|q>>16)),true),
        "quantum_divider_raw":setting(json!(t.quantum_divider_raw),true),
        "quantum_sampled":setting(json!(t.quantum_sampled),field("quantum_sampled")),
        "sampled_divider_restart":setting(json!(t.sampled_divider_restart),field("sampled_divider_restart")),
        "gpio_sync_bypass_mask":setting(json!(t.gpio_sync_bypass_mask),field("gpio_sync_bypass_mask")),
        "tolerance_ps":setting(json!(t.tolerance_ps),field("tolerance_ps")),
        "reference_clock_name":setting(json!(cfg.clock_source),!short),
        "physical_clock_connection":setting(serde_json::Value::Null,false),
        "electrical_conditions":setting(serde_json::Value::Null,false),
        "power_on_conditions":setting(serde_json::Value::Null,false),
        "pins":pins
    })
}

pub(crate) fn resolve_file(dis: &Path, path: &Path) -> Result<(Project, Option<Table>), String> {
    let raw = read_table(path)?;
    resolve(dis, &raw, || {
        let (cuts, drive, fixed) = crate::word_updates::gpio::functions::listing_cuts(dis)?;
        Ok((cuts.sample_mask(), drive, fixed))
    })
    .map_err(|e| format!("{}: {e}", path.display()))
}

pub fn load(path: &Path) -> Result<(Table, Project), String> {
    if !path.is_file() {
        return Err(format!("project config not found: {}", path.display()));
    }
    let input = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let table = toml::from_str(&input).map_err(|e| format!("{}: {e}", path.display()))?;
    let cfg = Project::parse(&table).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((table, cfg))
}

pub fn absolute(path: &Path) -> Result<PathBuf, String> {
    let mut expanded = path.to_owned();
    if let Ok(rest) = path.strip_prefix("~")
        && let Some(home) = std::env::var_os("HOME")
    {
        expanded = PathBuf::from(home).join(rest);
    }
    let path = std::path::absolute(expanded).map_err(|e| e.to_string())?;
    if path.exists() {
        return fs::canonicalize(path).map_err(|e| e.to_string());
    }
    let mut result = PathBuf::new();
    for part in path.components() {
        if part == std::path::Component::ParentDir {
            result.pop();
        } else {
            result.push(part.as_os_str());
        }
        if result.is_symlink() {
            result = fs::canonicalize(&result).map_err(|e| e.to_string())?;
        }
    }
    Ok(result)
}

pub fn disassembly(path: &Path) -> Result<PathBuf, String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let p = absolute(parent)?.join(path.file_name().ok_or("input .dis filename required")?);
    if !p.is_file() {
        return Err(format!("input .dis not found: {}", p.display()));
    }
    if !p
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dis"))
    {
        return Err(format!("input must be a .dis file: {}", p.display()));
    }
    Ok(p)
}

pub fn config_for(dis: &Path, explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return absolute(p);
    }
    let beside = dis.with_file_name("bio2rtl.toml");
    absolute(
        if beside.try_exists().map_err(|e| e.to_string())? || beside.is_symlink() {
            &beside
        } else {
            Path::new("bio2rtl.toml")
        },
    )
}

pub fn validate_pair(dis: &Path, path: &Path) -> Result<Project, String> {
    resolve_file(dis, path).map(|(cfg, _)| cfg)
}

fn workspace_override(root: &Path, key: &str) -> Result<Option<PathBuf>, String> {
    let Some(value) = std::env::var_os(key).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let p = Path::new(&value);
    let path = if p.starts_with("~") {
        absolute(p)?
    } else {
        absolute(&root.join(p))?
    };
    if !path.is_file() {
        return Err(format!("{key} not found: {}", path.display()));
    }
    Ok(Some(path))
}

pub fn workspace_config(root: &Path) -> Result<PathBuf, String> {
    Ok(workspace_override(root, "BIO2RTL_WORKSPACE_CONFIG")?
        .unwrap_or_else(|| root.join("input/bio2rtl.toml")))
}

pub fn workspace_dis(root: &Path) -> Result<PathBuf, String> {
    if let Some(path) = workspace_override(root, "BIO2RTL_WORKSPACE_DIS")? {
        return Ok(path);
    }
    let config = workspace_config(root)?;
    let (_, project) = load(&config)?;
    configured_dis(root, &config, project.program.as_deref())
}

pub(crate) fn configured_dis(
    root: &Path,
    config: &Path,
    program: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(program) = program {
        let path = config.with_file_name(program);
        if path.is_file() {
            return absolute(&path);
        }
    }
    let input = root.join("input");
    let mut candidates = Vec::new();
    match fs::read_dir(&input) {
        Ok(entries) => {
            for entry in entries {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.extension().is_some_and(|e| e == "dis") {
                    candidates.push(path);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(format!("{}: {e}", input.display())),
    }
    if let [only] = candidates.as_slice() {
        return absolute(only);
    }
    candidates.sort();
    let paths = candidates
        .iter()
        .map(|p| format!("PosixPath({})", quoted_name(&p.to_string_lossy())))
        .collect::<Vec<_>>()
        .join(", ");
    Err(match program {
        Some(name) => format!(
            "config program={} not found beside {}; .dis candidates=[{paths}]",
            quoted_name(name),
            config.display()
        ),
        None => format!(
            "cannot resolve BIO .dis; expected config program or exactly one input/*.dis, got [{paths}]"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = r#"
schema="bio2rtl-project-v1.1"
name="counter"
io=[{name="CK",gpio="0_7"},{name="OUT",gpio=2.75,support="gpio_o"}]
clock={mode="io_edges",source="CK"}
"#;

    #[test]
    fn reads_legacy_gpio_encodings_and_preserves_config_values() {
        let table: Table = toml::from_str(BASE).unwrap();
        let project = Project::parse(&table).unwrap();
        assert_eq!(project.io[0].gpio, 7);
        assert_eq!(project.io[1].gpio, 2);
        assert_eq!(project.io[0].support, "auto");
        assert!(!project.physical_support);
        assert_eq!(table["io"][0]["gpio"].as_str(), Some("0_7"));
    }

    #[test]
    fn rejects_conflicting_pins_and_unsupported_user_boundaries() {
        for input in [
            BASE.replace("2.75", "7"),
            BASE.replace("gpio_o", "gpio_invalid"),
            BASE.replace("source=\"CK\"", "source=\"TICK\""),
            BASE.replace("io_edges", "internal_clock"),
            BASE.replace("gpio=2.75", "net='q',gpio=2"),
            format!("{BASE}\n[physical_support]\ntechnology='other'\n"),
        ] {
            assert!(
                Project::parse(&toml::from_str(&input).unwrap()).is_err(),
                "{input}"
            );
        }
    }
}
