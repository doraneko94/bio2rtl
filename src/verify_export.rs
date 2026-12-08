//! Final structural and support checks for the public build command.
use crate::file_hash::sha256;
use crate::fullchip::Library;
use crate::physical::Circuit;
use crate::project;
use crate::xschem::{read_json, write_file};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static CELLS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^C \{TR-1um_5_stdcell/([^}]+)\.sym\} .*?\{name=([^ }]+)").unwrap()
});
static SUPPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^C \{support/([^}]+)\} .*?\{name=([^ }]+)").unwrap());
static PINS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^B 5 .*?\{name=([^ }]+) dir=").unwrap());

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

struct Checks {
    build: PathBuf,
    xdir: PathBuf,
    name: String,
    cells: usize,
    core: String,
    instances: usize,
    failures: Vec<String>,
}

impl Checks {
    fn new(root: &Path, fullchip: bool) -> Result<Self, String> {
        let build = root.join("build");
        let xdir = build.join("xschem");
        let c: Circuit = read_json(&build.join("physical_dhir_v18_stage7.json"))?;
        let (_, cfg) = project::load(&project::workspace_config(root)?)?;
        let name = if fullchip { c.module } else { cfg.name };
        let path = xdir.join(format!("{name}_core.sch"));
        let core = if path.exists() {
            read(&path)?
        } else {
            String::new()
        };
        let instances = CELLS.find_iter(&core).count();
        Ok(Self {
            build,
            xdir,
            name,
            cells: c.cells.len(),
            core,
            instances,
            failures: Vec::new(),
        })
    }

    fn require(&mut self, ok: bool, error: &str) {
        if !ok {
            self.failures.push(error.into());
        }
    }
    fn route(&mut self, core_only: bool) -> Result<Value, String> {
        let path = self.build.join("routed_xschem_export_audit.json");
        if !path.exists() {
            self.failures
                .push("missing routed_xschem_export_audit.json".into());
            return Ok(Value::Null);
        }
        let r: Value = read_json(&path)?;
        self.require(r["status"] == "PASS", "routed Xschem audit not PASS");
        let count = r["cell_count"]
            .as_u64()
            .or_else(|| r["cell_count"].as_str().and_then(|s| s.parse().ok()));
        self.require(
            count == Some(self.cells as u64),
            "routed Xschem audit cell count mismatch",
        );
        if core_only {
            self.require(
                r["canonical_core_schematic"] == format!("build/xschem/{}_core.sch", self.name),
                "routed Xschem audit does not identify canonical core",
            );
        }
        Ok(r)
    }
    fn remote_pins(&mut self) {
        self.require(
            !self
                .core
                .lines()
                .any(|l| l.starts_with("C {devices/lab_pin.sym}")),
            "canonical routed core contains internal remote lab_pin connectivity",
        );
    }
    fn required(&mut self, names: &[String]) {
        for n in names {
            if !self.xdir.join(n).exists() {
                self.failures.push(format!("missing {n}"));
            }
        }
    }
    fn obsolete(&mut self) -> bool {
        let count = self.failures.len();
        for suffix in ["_manual.sch", "_core_phy.sch", "_core_phy.sym"] {
            let n = format!("{}{suffix}", self.name);
            if self.xdir.join(&n).exists() {
                self.failures
                    .push(format!("obsolete generated artifact present: {n}"));
            }
        }
        for n in ["core_phy_placement.json", "manual_xschem_export_audit.json"] {
            if self.build.join(n).exists() {
                self.failures
                    .push(format!("obsolete generated artifact present: {n}"));
            }
        }
        self.failures.len() != count
    }
    fn finish(&self, file: &str, mut report: Value) -> Result<String, String> {
        report["status"] = json!(if self.failures.is_empty() {
            "PASS"
        } else {
            "FAIL"
        });
        report["failures"] = json!(self.failures);
        report["project"] = json!(self.name);
        let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())? + "\n";
        write_file(&self.build.join(file), &text)?;
        if self.failures.is_empty() {
            Ok(text)
        } else {
            Err(text)
        }
    }
}

pub fn core(root: &Path) -> Result<String, String> {
    let mut c = Checks::new(root, false)?;
    let n = c.name.clone();
    if c.instances != c.cells {
        c.failures.push(format!(
            "core instances={} != DHIR {}",
            c.instances, c.cells
        ));
    }
    c.require(
        !c.core.lines().any(|l| l.starts_with("C {cells/")),
        "canonical core references generated local cell symbols",
    );
    c.remote_pins();
    let route = c.route(true)?;
    c.required(&[
        format!("{n}_core.sch"),
        format!("{n}_core.sym"),
        format!("{n}_tb.sym"),
    ]);
    c.require(
        !c.build.join("physical_support_inferred.json").exists(),
        "physical_support_inferred.json present in core-only build",
    );
    c.require(
        !c.xdir.join(format!("{n}_fullchip.sch")).exists()
            && !c.xdir.join(format!("{n}_fullchip.sym")).exists(),
        "full-chip artifact present in core-only build",
    );
    c.require(
        !c.xdir.join("support").exists(),
        "physical support directory present in core-only build",
    );
    let path = c.build.join("core_interface_inferred.json");
    if path.exists() {
        let iface: Value = read_json(&path)?;
        c.require(
            iface["status"] == "PASS",
            "core interface inference not PASS",
        );
        c.require(
            iface["physical_support_enabled"] == false,
            "core interface report does not identify core-only mode",
        );
    } else {
        c.failures
            .push("missing core_interface_inferred.json".into());
    }
    let obsolete = c.obsolete();
    c.finish("generic_core_ready_audit.json",json!({"version":"bio2rtl-generic-core-ready-audit-v3",
    "core_instances":c.instances,"routed_core_wire_segments":route["wire_segments"],"routed_core_lab_pins":route["lab_pin_count"],
    "physical_support":"N_A","fullchip":"N_A_NO_PHYSICAL_SUPPORT","obsolete_manual_or_phy_views_generated":obsolete}))
}

pub fn fullchip(root: &Path) -> Result<String, String> {
    // Recompute from semantic evidence, independent of the emitted pad report.
    let ps = crate::interface::resolved_support(root, false)?;
    let mut c = Checks::new(root, true)?;
    let n = c.name.clone();
    let audit: Value = read_json(&c.build.join("generic_fullchip_export_audit.json"))?;
    c.require(audit["status"] == "PASS", "generic exporter audit not PASS");
    c.require(audit["core_cells"] == c.cells, "core cell count mismatch");
    c.require(
        audit["canonical_routed_core_used"] == true,
        "full-chip does not use canonical routed core",
    );
    c.require(
        audit["core_instance_symbol"] == format!("{n}_core.sym"),
        "full-chip core instance is not canonical core symbol",
    );
    let top = read(&c.xdir.join(format!("{n}_fullchip.sch")))?;
    let sym = read(&c.xdir.join(format!("{n}_fullchip.sym")))?;
    if c.instances != c.cells {
        c.failures.push(format!(
            "core schematic instances {} != {}",
            c.instances, c.cells
        ));
    }
    c.remote_pins();
    c.require(
        !c.core
            .lines()
            .chain(top.lines())
            .any(|l| l.starts_with("N ") && l.contains("{lab=")),
        "legacy N {lab=} connectivity remains",
    );
    let route = c.route(false)?;
    let expected: Vec<_> = ["VDD", "VSS"]
        .into_iter()
        .chain(ps.pads.iter().map(|p| p.name.as_str()))
        .collect();
    let pins: Vec<_> = PINS
        .captures_iter(&sym)
        .map(|m| m.get(1).unwrap().as_str())
        .collect();
    if pins != expected {
        c.failures.push(format!(
            "fullchip symbol pins {pins:?} != TOML {expected:?}"
        ));
    }
    let lib: Library = read_json(&root.join("technology/support_recipes_v1.json"))?;
    let ids: BTreeSet<_> = ps
        .reset
        .iter()
        .map(|r| r.recipe.as_str())
        .chain(ps.pads.iter().filter_map(|p| p.recipe.as_deref()))
        .collect();
    for id in ids {
        let r = lib
            .recipes
            .get(id)
            .ok_or_else(|| format!("unknown support recipe {id}"))?;
        for (path, digest) in [(&r.sch, &r.sha256.sch), (&r.sym, &r.sha256.sym)] {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("missing support file name")?;
            let p = c.xdir.join("support").join(name);
            if !p.exists() {
                c.failures.push(format!("missing support {id}:{name}"));
            } else if sha256(&p).map_err(|e| format!("{}: {e}", p.display()))? != *digest {
                c.failures.push(format!("support SHA mismatch {id}:{name}"));
            }
        }
    }
    let expected_instances =
        usize::from(ps.reset.is_some()) + ps.pads.iter().filter(|p| !p.direct()).count();
    let refs = SUPPORT.find_iter(&top).count();
    if refs != expected_instances {
        c.failures
            .push(format!("support instances {refs} != {expected_instances}"));
    }
    let legacy = root.join("bio2rtl/generic_fullchip_export.py");
    let mut source = include_str!("fullchip.rs").to_lowercase();
    if legacy.exists() {
        source.push_str(&read(&legacy)?.to_lowercase());
    }
    let mut protocol = false;
    for token in ["i2c", "sda", "gpio0", "gpio1", "ack_enter", "read_ack"] {
        if source.contains(token) {
            protocol = true;
            c.failures.push(format!(
                "protocol-specific token in generic exporter: {token}"
            ));
        }
    }
    c.required(&[
        format!("{n}_core.sch"),
        format!("{n}_core.sym"),
        format!("{n}_fullchip.sch"),
        format!("{n}_fullchip.sym"),
        format!("{n}_benchmark_template.sch"),
        "xschemrc.bio2rtl".into(),
    ]);
    let obsolete = c.obsolete();
    c.finish("generic_fullchip_ready_audit.json",json!({"version":"bio2rtl-generic-fullchip-ready-audit-v2","core_cells":c.instances,
    "routed_core_wire_segments":route["wire_segments"],"external_ports":pins,"support_instances":refs,"toml_driven":true,
    "canonical_routed_core_only":true,"protocol_tokens_in_generic_exporter":protocol,"obsolete_manual_or_phy_views_generated":obsolete}))
}
