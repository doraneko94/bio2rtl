//! Connect the canonical routed core to verified TR-1um POR and pad recipes.
use crate::file_hash::sha256;
use crate::physical::Circuit;
use crate::xschem::{Labels, Pin, net, output, read_json, write_file};
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const HEADER: &str = "v {xschem version=3.4.8RC file_version=1.3}\nG {}\n";
const SECTIONS: &str = "V {}\nS {}\nF {}\nE {}\n";
type Pins = IndexMap<String, (f64, f64)>;
type Bindings = BTreeMap<String, String>;

#[derive(Deserialize)]
pub(crate) struct Support {
    technology: String,
    pub(crate) reset: Option<Reset>,
    pub(crate) pads: Vec<Pad>,
}
#[derive(Deserialize, Serialize)]
pub(crate) struct Reset {
    pub(crate) recipe: String,
    core_net: String,
}
#[derive(Deserialize, Serialize)]
pub(crate) struct Pad {
    pub(crate) name: String,
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    core_net: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    external_direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) recipe: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bindings: Option<Bindings>,
}

impl Pad {
    fn core_net(&self) -> Result<&str, String> {
        self.core_net
            .as_deref()
            .ok_or_else(|| format!("pad {}: missing core_net", self.name))
    }
    fn direction(&self) -> Result<&str, String> {
        let d = self
            .external_direction
            .as_deref()
            .filter(|d| !d.is_empty())
            .unwrap_or(match self.kind.as_str() {
                "direct_input" => "in",
                "direct_output" => "out",
                _ => "inout",
            });
        match d {
            "in" | "out" | "inout" => Ok(d),
            _ => Err(format!("bad external pin direction {d} for {}", self.name)),
        }
    }
    pub(crate) fn direct(&self) -> bool {
        self.kind.starts_with("direct_")
    }
    fn recipe(&self) -> Result<&str, String> {
        self.recipe
            .as_deref()
            .ok_or_else(|| format!("pad {} requires recipe", self.name))
    }
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Files {
    pub(crate) sch: String,
    pub(crate) sym: String,
}
#[derive(Deserialize)]
pub(crate) struct Recipe {
    kind: String,
    pub(crate) sch: PathBuf,
    pub(crate) sym: PathBuf,
    pub(crate) sha256: Files,
    ports: IndexMap<String, String>,
}
#[derive(Deserialize)]
pub(crate) struct Library {
    technology: String,
    pub(crate) recipes: BTreeMap<String, Recipe>,
}
struct UsedRecipe<'a> {
    recipe: &'a Recipe,
    sch: String,
    sym: String,
    pins: Pins,
}

fn symbol_pins(path: &Path) -> Result<Pins, String> {
    static PIN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^B 5 ([-+0-9.eE]+) ([-+0-9.eE]+) ([-+0-9.eE]+) ([-+0-9.eE]+) \{name=([^ }]+) dir=([^ }]+)").unwrap()
    });
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut pins = Pins::new();
    for cap in PIN.captures_iter(&text) {
        let coord = |i: usize| {
            cap[i]
                .parse::<f64>()
                .map_err(|e| format!("{}: {e}", path.display()))
        };
        pins.insert(
            cap[5].into(),
            ((coord(1)? + coord(3)?) / 2., (coord(2)? + coord(4)?) / 2.),
        );
    }
    if pins.is_empty() {
        return Err(format!(
            "no pins parsed from support symbol {}",
            path.display()
        ));
    }
    Ok(pins)
}

fn copy_recipes<'a>(
    tech: &Path,
    dir: &Path,
    lib: &'a Library,
    ps: &Support,
) -> Result<BTreeMap<String, UsedRecipe<'a>>, String> {
    let ids: BTreeSet<_> = ps
        .reset
        .iter()
        .map(|r| r.recipe.as_str())
        .chain(ps.pads.iter().filter_map(|p| p.recipe.as_deref()))
        .collect();
    let mut used = BTreeMap::new();
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for id in ids {
        let recipe = lib
            .recipes
            .get(id)
            .ok_or_else(|| format!("unknown physical support recipe {id}"))?;
        let copy = |path: &Path, expected: &str| -> Result<String, String> {
            let src = tech.join(path);
            if sha256(&src).map_err(|e| format!("{}: {e}", src.display()))? != expected {
                return Err(format!("support recipe SHA mismatch {id}"));
            }
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("missing recipe filename")?;
            fs::copy(&src, dir.join(name)).map_err(|e| format!("{}: {e}", src.display()))?;
            Ok(name.into())
        };
        let sch = copy(&recipe.sch, &recipe.sha256.sch)?;
        let sym = copy(&recipe.sym, &recipe.sha256.sym)?;
        let pins = symbol_pins(&dir.join(&sym))?;
        used.insert(
            id.into(),
            UsedRecipe {
                recipe,
                sch,
                sym,
                pins,
            },
        );
    }
    Ok(used)
}

fn constant(wire: &str) -> bool {
    matches!(
        wire.trim(),
        "1'b0" | "1'd0" | "1'h0" | "1'b1" | "1'd1" | "1'h1"
    )
}

fn core_ports<'a>(
    c: &'a Circuit,
    ps: &'a Support,
    recipes: &BTreeMap<String, UsedRecipe>,
) -> Result<IndexMap<&'a str, &'a str>, String> {
    let base: IndexMap<_, _> = c
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.direction.as_str()))
        .collect();
    let mut extra = BTreeMap::new();
    if let Some(r) = &ps.reset {
        if recipes[&r.recipe].recipe.kind != "por" {
            return Err("physical_support.reset recipe must be kind=por".into());
        }
        if !base.contains_key(r.core_net.as_str()) {
            extra.insert(r.core_net.as_str(), "input");
        }
    }
    let mut require = |p: &Pad, n: &'a str, d: &'static str| -> Result<(), String> {
        if let Some(have) = base.get(n).or_else(|| extra.get(n)) {
            if *have != d {
                return Err(format!("pad {} expects core {n} {d}, got {have}", p.name));
            }
        } else {
            extra.insert(n, d);
        }
        Ok(())
    };
    for p in &ps.pads {
        if p.direct() {
            let d = match p.kind.as_str() {
                "direct_input" => "input",
                "direct_output" => "output",
                "direct_inout" => "inout",
                s => return Err(format!("unsupported direct pad kind {s}")),
            };
            require(p, p.core_net()?, d)?;
            continue;
        }
        let r = recipes[p.recipe()?].recipe;
        if r.kind != p.kind {
            return Err(format!(
                "pad {} kind {} does not match recipe kind {}",
                p.name, p.kind, r.kind
            ));
        }
        for (pin, role) in &r.ports {
            if role.starts_with("power_") || role == "pad" {
                continue;
            }
            let Some(wire) = p.bindings.as_ref().and_then(|b| b.get(pin)) else {
                if role == "core_output" && p.external_direction.as_deref() == Some("out") {
                    continue;
                }
                return Err(format!(
                    "pad {}: missing binding for recipe port {pin}",
                    p.name
                ));
            };
            if constant(wire) {
                if role != "core_input" {
                    return Err(format!("pad {}:{pin} cannot bind {role} to {wire}", p.name));
                }
                continue;
            }
            let d = match role.as_str() {
                "core_output" => "input",
                "core_input" => "output",
                _ => return Err(format!("unsupported recipe role {role}")),
            };
            require(p, wire, d)?;
        }
    }
    let aliases = c
        .assignments
        .iter()
        .map(|a| (a.rhs.as_str(), a.lhs.as_str()))
        .collect();
    let mut produced = BTreeSet::new();
    let mut consumed = BTreeSet::new();
    for cell in &c.cells {
        for (pin, n) in &cell.ports {
            let set = if output(pin) {
                &mut produced
            } else {
                &mut consumed
            };
            set.insert(net(n, &aliases));
        }
    }
    for (&n, &d) in &extra {
        if (d == "output" && !produced.contains(n)) || (d == "input" && !consumed.contains(n)) {
            return Err(format!(
                "physical support requests nonexistent core {d} {n}"
            ));
        }
    }
    Ok(base.into_iter().chain(extra).collect())
}

fn stubs(
    s: &mut String,
    pins: &Pins,
    center: (i32, i32),
    bind: &Bindings,
    count: &mut usize,
) -> Result<(), String> {
    let mut labels = Labels::after(*count);
    for (pin, &(x, y)) in pins {
        let wire = bind
            .get(pin)
            .ok_or_else(|| format!("missing net binding for symbol pin {pin}"))?;
        let (ax, ay) = (
            (f64::from(center.0) + x) as i32,
            (f64::from(center.1) + y) as i32,
        );
        labels.at(s, (ax, ay), (x as i32, y as i32), wire)?;
    }
    *count = labels.count();
    Ok(())
}

fn symbol(name: &str, pads: &[Pad]) -> Result<(String, IndexMap<String, Pin>), String> {
    let mut left = Vec::new();
    let mut ios = Vec::new();
    let mut right = Vec::new();
    for p in pads {
        let d = p.direction()?;
        match d {
            "in" => left.push((&p.name, "in")),
            "out" => right.push((&p.name, "out")),
            _ => ios.push((&p.name, "inout")),
        }
    }
    left.extend(ios);
    let bottom = 80.max(20 * left.len().max(right.len()) as i32 + 40);
    let top = -bottom;
    let mut pos = IndexMap::new();
    for (x, side) in [(-120, &left), (120, &right)] {
        for (i, &(p, direction)) in side.iter().enumerate() {
            pos.insert(
                p.clone(),
                Pin {
                    x,
                    y: (2 * i as i32 + 1 - side.len() as i32) * 20,
                    direction,
                },
            );
        }
    }
    pos.insert(
        "VDD".into(),
        Pin {
            x: 0,
            y: top - 30,
            direction: "inout",
        },
    );
    pos.insert(
        "VSS".into(),
        Pin {
            x: 0,
            y: bottom + 30,
            direction: "inout",
        },
    );
    let mut s = format!(
        "{HEADER}K {{type=subcircuit\nformat=\"@name @pinlist {name}_fullchip\"\ntemplate=\"name=x1\"\n}}\n{SECTIONS}P 4 5 -100 {top} 100 {top} 100 {bottom} -100 {bottom} -100 {top} {{}}\nT {{{name}}} -85 {} 0 0 0.18 0.18 {{}}\n",
        top + 15
    );
    for (i, n) in ["VDD", "VSS"]
        .into_iter()
        .chain(pads.iter().map(|p| p.name.as_str()))
        .enumerate()
    {
        let pin = pos[n];
        if pin.x != 0 {
            s.push_str(&pin.lead());
        } else if pin.y < top {
            writeln!(s, "L 7 0 {} 0 {top} {{}}", pin.y).unwrap();
        } else {
            writeln!(s, "L 7 0 {bottom} 0 {} {{}}", pin.y).unwrap();
        }
        s.push_str(&pin.terminal(n, i + 1));
    }
    Ok((s, pos))
}

#[derive(Deserialize)]
struct Areas {
    cell_area_um2: BTreeMap<String, f64>,
}

pub fn export(root: &Path) -> Result<String, String> {
    let build = root.join("build");
    let tech = root.join("technology");
    let xdir = build.join("xschem");
    let c: Circuit = read_json(&build.join("physical_dhir_v18_stage7.json"))?;
    let ps = crate::interface::resolved_support(root, true)?;
    let lib: Library = read_json(&tech.join("support_recipes_v1.json"))?;
    if ps.technology != lib.technology {
        return Err("physical support technology does not match recipe library".into());
    }
    if ps.pads.is_empty() {
        return Err("physical_support.pads must be nonempty".into());
    }
    if ps
        .pads
        .iter()
        .map(|p| &p.name)
        .collect::<BTreeSet<_>>()
        .len()
        != ps.pads.len()
    {
        return Err("duplicate physical pad names".into());
    }
    let recipes = copy_recipes(&tech, &xdir.join("support"), &lib, &ps)?;
    let ports = core_ports(&c, &ps, &recipes)?;
    let name = &c.module;
    let core_sym = format!("{name}_core.sym");
    let core = symbol_pins(&xdir.join(&core_sym))?;
    let expected: BTreeSet<_> = ports.keys().copied().chain(["VDD", "VSS"]).collect();
    let actual = core.keys().map(String::as_str).collect();
    if expected != actual {
        return Err(format!(
            "canonical core pin contract does not match full-chip support: missing={:?}, extra={:?}",
            expected.difference(&actual),
            actual.difference(&expected)
        ));
    }
    let mut topmap = BTreeMap::new();
    for p in &ps.pads {
        if p.direct() {
            topmap.insert(p.core_net()?, p.name.as_str());
        }
    }
    let top = |n: &str| topmap.get(n).copied().unwrap_or(n).to_owned();
    let header = format!("{HEADER}K {{}}\n{SECTIONS}");
    let mut sch = format!(
        "{header}T {{bio2rtl generic full-chip — TOML-driven physical support}} -560 -360 0 0 0.42 0.42 {{}}\n"
    );
    let mut ext = vec![("VDD", "inout"), ("VSS", "inout")];
    for p in &ps.pads {
        ext.push((&p.name, p.direction()?));
    }
    for (i, (n, d)) in ext.iter().enumerate() {
        let (sym, x) = match *d {
            "in" => ("ipin", -680),
            "out" => ("opin", 760),
            _ => ("iopin", -680),
        };
        writeln!(
            sch,
            "C {{devices/{sym}.sym}} {x} {} 0 0 {{name=tp{} lab={n}}}",
            -260 + 45 * i as i32,
            i + 1
        )
        .unwrap();
    }
    writeln!(sch, "C {{{core_sym}}} 0 0 0 0 {{name=xcore}}").unwrap();
    let mut bind: Bindings = ports.keys().copied().map(|n| (n.into(), top(n))).collect();
    bind.extend([("VDD".into(), "VDD".into()), ("VSS".into(), "VSS".into())]);
    let mut count = 0;
    stubs(&mut sch, &core, (0, 0), &bind, &mut count)?;
    let mut instances = Vec::new();
    if let Some(reset) = &ps.reset {
        let used = &recipes[&reset.recipe];
        writeln!(
            sch,
            "C {{support/{}}} -360 -180 0 0 {{name=xreset}}",
            used.sym
        )
        .unwrap();
        let mut bind = Bindings::new();
        for (pin, role) in &used.recipe.ports {
            let wire = match role.as_str() {
                "power_vdd" => "VDD".into(),
                "power_vss" => "VSS".into(),
                "core_output" => top(&reset.core_net),
                _ => return Err(format!("unsupported reset recipe role {role}")),
            };
            bind.insert(pin.clone(), wire);
        }
        stubs(&mut sch, &used.pins, (-360, -180), &bind, &mut count)?;
        instances.push(json!({"name":"xreset","recipe":reset.recipe}));
    }
    for (i, p) in ps.pads.iter().enumerate().filter(|(_, p)| !p.direct()) {
        let id = p.recipe()?;
        let used = &recipes[id];
        let y = -180 + 230 * i as i32;
        let instance = format!("xpad_{i}");
        writeln!(
            sch,
            "C {{support/{}}} 420 {y} 0 0 {{name={instance}}}",
            used.sym
        )
        .unwrap();
        let mut bind = Bindings::new();
        for (pin, role) in &used.recipe.ports {
            let wire = match role.as_str() {
                "power_vdd" => "VDD".into(),
                "power_vss" => "VSS".into(),
                "pad" => p.name.clone(),
                "core_input" | "core_output" => {
                    if let Some(n) = p.bindings.as_ref().and_then(|b| b.get(pin)) {
                        top(net(n, &IndexMap::new()))
                    } else if role == "core_output"
                        && p.external_direction.as_deref() == Some("out")
                    {
                        format!("NC_{}_{pin}", p.name)
                    } else {
                        return Err(format!(
                            "pad {}: missing binding for recipe port {pin}",
                            p.name
                        ));
                    }
                }
                _ => return Err(format!("unsupported recipe role {role}")),
            };
            bind.insert(pin.clone(), wire);
        }
        stubs(&mut sch, &used.pins, (420, y), &bind, &mut count)?;
        instances.push(json!({"name":instance,"pad":p.name,"recipe":id}));
    }
    let (sym, position) = symbol(name, &ps.pads)?;
    let mut bench = format!(
        "{header}T {{bio2rtl generic benchmark canvas}} -400 -260 0 0 0.42 0.42 {{}}\nC {{{name}_fullchip.sym}} 0 0 0 0 {{name=xdut}}\n"
    );
    for (i, (n, pin)) in position.iter().enumerate() {
        writeln!(
            bench,
            "C {{devices/lab_pin.sym}} {} {} 0 0 {{name=bp{} sig_type=std_logic lab={n}}}",
            pin.x,
            pin.y,
            i + 1
        )
        .unwrap();
    }
    let areas: Areas = read_json(&tech.join("tr1um_cell_area.json"))?;
    let mut area = 0.;
    for cell in &c.cells {
        area += areas
            .cell_area_um2
            .get(&cell.kind)
            .ok_or_else(|| format!("missing cell area for {}", cell.kind))?;
    }
    let dffr = c.cells.iter().filter(|x| x.kind == "DFFR").count();
    let used: BTreeMap<_, _> = recipes
        .iter()
        .map(|(id, r)| {
            (
                id,
                json!({"kind":r.recipe.kind,"sch":r.sch,"sym":r.sym,"sha256":r.recipe.sha256}),
            )
        })
        .collect();
    let port_rows: Vec<_> = ports
        .iter()
        .map(|(n, d)| json!({"name":n,"direction":d}))
        .collect();
    let external: Vec<_> = ext.iter().map(|(n, _)| n).collect();
    let audit = json!({"version":"bio2rtl-generic-fullchip-export-v1","status":"PASS","project":name,"core_cells":c.cells.len(),"core_dffr":dffr,"core_area_um2":area,
    "core_ports":port_rows,"external_ports":external,"support_instances":instances,"support_recipes":used,"fullchip_lab_pins":count,
    "toml_driven":true,"canonical_routed_core_used":true,"core_instance_symbol":core_sym,"hardcoded_protocol_names_in_exporter":false});
    let binding = json!({"version":"bio2rtl-generic-support-binding-v1","status":"PASS","technology":ps.technology,
    "semantic_core":{"status":"GENERATED","stdcell_count":c.cells.len(),"physical_dffr":dffr,"cell_body_area_um2":area},
    "reset":ps.reset,"pads":ps.pads,"support_recipes":used,"fullchip_xschem_status":"GENERATED_TOML_DRIVEN","fullchip_validation_status":"NOT_YET_ELECTRICALLY_VALIDATED"});
    let pretty = |v: &Value| {
        serde_json::to_string_pretty(v)
            .map(|s| s + "\n")
            .map_err(|e| e.to_string())
    };
    let report = pretty(&audit)?;
    write_file(&xdir.join(format!("{name}_fullchip.sch")), &sch)?;
    write_file(&xdir.join(format!("{name}_fullchip.sym")), &sym)?;
    write_file(&xdir.join(format!("{name}_benchmark_template.sch")), &bench)?;
    write_file(
        &xdir.join("xschemrc.bio2rtl"),
        include_str!("templates/xschemrc.bio2rtl"),
    )?;
    write_file(&build.join("generic_fullchip_export_audit.json"), &report)?;
    write_file(&root.join("support_binding.json"), &pretty(&binding)?)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_keeps_toml_pin_order_across_sides() {
        let pads: Vec<Pad> = serde_json::from_value(json!([
            {"name":"DATA","kind":"direct_output","core_net":"q"},
            {"name":"EN","kind":"direct_input","core_net":"en"},
            {"name":"IO","kind":"direct_inout","core_net":"io"}
        ]))
        .unwrap();
        let (s, loc) = symbol("device", &pads).unwrap();
        assert_eq!(
            loc.keys().map(String::as_str).collect::<Vec<_>>(),
            ["EN", "IO", "DATA", "VDD", "VSS"]
        );
        assert_eq!(loc["IO"].y, 20);
        assert!(s.contains("name=DATA dir=out pinnumber=3 sim_pinnumber=3"));
    }

    #[test]
    fn rejects_direction_mismatch_and_nonexistent_internal_taps() {
        let c:Circuit=serde_json::from_value(json!({"version":"bio2rtl-physical-dhir-v1","module":"buf","cells":[],"ports":[{"name":"in_a","direction":"input"}]})).unwrap();
        for name in ["in_a", "absent"] {
            let ps:Support=serde_json::from_value(json!({"technology":"TR-1um","pads":[{"kind":"direct_output","core_net":name,"name":"PAD"}]})).unwrap();
            assert!(core_ports(&c, &ps, &BTreeMap::new()).is_err());
        }
    }
}
