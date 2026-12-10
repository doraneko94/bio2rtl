//! Core Xschem symbols and named-pin schematic generated from TR-1um pin tables.
use crate::physical::{Cell, Circuit};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;
use std::{fs, io};

const VERSION: &str = "bio2rtl-generic-xschem-core-export-v2";
const HEADER: &str = "v {xschem version=3.4.8 file_version=1.3}\nG {}\n";
const SECTIONS: &str = "V {}\nS {}\nF {}\nE {}\n";

#[derive(Clone, Copy)]
pub(crate) struct Pin {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) direction: &'static str,
}

pub(crate) fn supply(pin: &str) -> Option<&'static str> {
    if pin.eq_ignore_ascii_case("vdd") {
        Some("VDD")
    } else if pin.eq_ignore_ascii_case("vss") || pin.eq_ignore_ascii_case("gnd") {
        Some("VSS")
    } else {
        None
    }
}

pub(crate) fn output(pin: &str) -> bool {
    matches!(pin, "Y" | "Q" | "QB" | "Z" | "ZN" | "OUT")
}

fn layout(pins: &[String]) -> BTreeMap<&str, Pin> {
    let mut positions = BTreeMap::new();
    for is_output in [false, true] {
        let side: Vec<_> = pins
            .iter()
            .filter(|p| supply(p).is_none() && output(p) == is_output)
            .collect();
        for (i, p) in side.iter().enumerate() {
            positions.insert(
                p.as_str(),
                Pin {
                    x: if is_output { 60 } else { -60 },
                    y: (2 * i as i32 + 1 - side.len() as i32) * 10,
                    direction: if is_output { "out" } else { "in" },
                },
            );
        }
    }
    for p in pins {
        if let Some(power) = supply(p) {
            positions.insert(
                p.as_str(),
                Pin {
                    x: 0,
                    y: if power == "VDD" { -60 } else { 60 },
                    direction: "inout",
                },
            );
        }
    }
    positions
}

fn symbol_header(name: &str, kind: &str, x: i32, y: i32) -> String {
    let mut s = format!(
        "{HEADER}K {{type={kind}\nformat=\"x@name @pinlist {name}\"\ntemplate=\"name=x1\"}}\n{SECTIONS}"
    );
    for (x1, y1, x2, y2) in [
        (-x, -y, x, -y),
        (x, -y, x, y),
        (x, y, -x, y),
        (-x, y, -x, -y),
    ] {
        writeln!(s, "L 4 {x1} {y1} {x2} {y2} {{}}").unwrap();
    }
    s
}

impl Pin {
    pub(crate) fn lead(self) -> String {
        let Self { x, y, .. } = self;
        let (x1, y1, x2, y2) = match (x, y) {
            (x, _) if x < 0 => (x, y, x + 20, y),
            (x, _) if x > 0 => (x - 20, y, x, y),
            (_, y) if y < 0 => (0, y, 0, y + 20),
            _ => (0, y - 20, 0, y),
        };
        format!("L 4 {x1} {y1} {x2} {y2} {{}}\n")
    }
    pub(crate) fn terminal(self, name: &str, number: usize) -> String {
        let x = f64::from(self.x);
        let y = f64::from(self.y);
        format!(
            "B 5 {} {} {} {} {{name={name} dir={} pinnumber={number} sim_pinnumber={number}}}\n",
            x - 2.5,
            y - 2.5,
            x + 2.5,
            y + 2.5,
            self.direction
        )
    }
}

fn cell_symbol(kind: &str, pins: &[String], positions: &BTreeMap<&str, Pin>) -> String {
    let mut s = symbol_header(kind, "primitive", 40, 40);
    for (i, name) in pins.iter().enumerate() {
        let pin = positions[name.as_str()];
        s.push_str(&pin.lead());
        s.push_str(&pin.terminal(name, i + 1));
        let tx = pin.x + if pin.x > 0 { -7 } else { 7 };
        let ty = pin.y + if pin.y < 0 { 3 } else { -3 };
        let flip = i32::from(pin.x > 0);
        writeln!(s, "T {{{name}}} {tx} {ty} 0 {flip} 0.12 0.12 {{}}").unwrap();
    }
    writeln!(
        s,
        "T {{@name}} -35 -28 0 0 0.16 0.16 {{}}\nT {{{kind}}} -35 -8 0 0 0.14 0.14 {{}}"
    )
    .unwrap();
    s
}

fn core_symbol(c: &Circuit) -> String {
    let mut s = symbol_header(&format!("{}_core", c.module), "subcircuit", 80, 100);
    let mut left = -80;
    let mut right = -80;
    let ports = c
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.direction.as_str()))
        .chain([("VDD", "inout"), ("VSS", "inout")]);
    // Supply names also have precedence if they are present in the port list.
    let mut positions = BTreeMap::new();
    let mut names = Vec::new();
    for (name, d) in ports {
        let pin = match name {
            "VDD" => Pin {
                x: 0,
                y: -120,
                direction: "inout",
            },
            "VSS" => Pin {
                x: 0,
                y: 120,
                direction: "inout",
            },
            _ if d == "input" => {
                left += 30;
                Pin {
                    x: -100,
                    y: left - 30,
                    direction: "in",
                }
            }
            _ => {
                right += 30;
                Pin {
                    x: 100,
                    y: right - 30,
                    direction: "out",
                }
            }
        };
        names.push(name);
        positions.insert(name, pin);
    }
    for (i, name) in names.into_iter().enumerate() {
        let pin = positions[name];
        s.push_str(&pin.terminal(name, i + 1));
        s.push_str(&pin.lead());
        let tx = match pin.x.signum() {
            -1 => -75,
            1 => 55,
            _ => 7,
        };
        writeln!(s, "T {{{name}}} {tx} {} 0 0 0.12 0.12 {{}}", pin.y - 4).unwrap();
    }
    s.push_str(
        "T {@name} -70 -88 0 0 0.2 0.2 {}\nT {bio2rtl v1 trusted core} -70 -62 0 0 0.16 0.16 {}\n",
    );
    s
}

pub(crate) fn net<'a>(wire: &'a str, aliases: &IndexMap<&str, &'a str>) -> &'a str {
    match wire.trim() {
        "1'b0" | "1'h0" | "1'd0" => "VSS",
        "1'b1" | "1'h1" | "1'd1" => "VDD",
        n => aliases.get(n).copied().unwrap_or(n),
    }
}

fn connected_net<'a>(
    c: &'a Cell,
    pin: &str,
    aliases: &IndexMap<&str, &'a str>,
) -> Result<&'a str, String> {
    if let Some(power) = supply(pin) {
        return Ok(power);
    }
    c.ports
        .get(pin)
        .map(|n| net(n, aliases))
        .ok_or_else(|| format!("{}:{pin} missing in DHIR", c.name))
}

#[derive(Default)]
pub(crate) struct Labels<'a> {
    locations: BTreeMap<(i32, i32), &'a str>,
    count: usize,
}

impl<'a> Labels<'a> {
    pub(crate) fn after(count: usize) -> Self {
        Self {
            count,
            ..Self::default()
        }
    }
    pub(crate) fn count(&self) -> usize {
        self.count
    }
    fn stub(
        &mut self,
        s: &mut String,
        center: (i32, i32),
        pin: Pin,
        net: &'a str,
    ) -> Result<(), String> {
        self.at(s, (center.0 + pin.x, center.1 + pin.y), (pin.x, pin.y), net)
    }
    pub(crate) fn at(
        &mut self,
        s: &mut String,
        (ax, ay): (i32, i32),
        (px, py): (i32, i32),
        net: &'a str,
    ) -> Result<(), String> {
        let (ex, ey) = if px != 0 && px.abs() >= py.abs() {
            (ax + 30 * px.signum(), ay)
        } else if py != 0 {
            (ax, ay + 30 * py.signum())
        } else {
            (ax + 30, ay)
        };
        if let Some(old) = self.locations.insert((ex, ey), net)
            && old != net
        {
            return Err(format!(
                "Xschem label coordinate collision at ({ex}, {ey}): {old} vs {net}"
            ));
        }
        self.count += 1;
        writeln!(s,"N {ax} {ay} {ex} {ey} {{}}\nC {{devices/lab_pin.sym}} {ex} {ey} 0 0 {{name=cl{} sig_type=std_logic lab={net}}}",self.count).unwrap();
        Ok(())
    }
}

#[derive(Deserialize)]
struct Technology {
    cells: BTreeMap<String, Vec<String>>,
}

fn schematic_header(c: &Circuit) -> String {
    let mut s = format!(
        "{HEADER}K {{}}\n{SECTIONS}T {{bio2rtl — generated semantic core ({} standard cells)}} 0 -220 0 0 0.5 0.5 {{}}\n",
        c.cells.len()
    );
    s.push_str("T {POR and physical I/O support are outside this core; see support_binding.json.} 0 -180 0 0 0.25 0.25 {}\n");
    let mut py = -120;
    for (i, p) in c.ports.iter().enumerate() {
        let (sym, x) = if p.direction == "input" {
            ("ipin", -360)
        } else {
            ("opin", 1200)
        };
        let n = i + 1;
        writeln!(
            s,
            "C {{devices/{sym}.sym}} {x} {py} 0 0 {{name=p{n} lab={} sim_pinnumber={n}}}",
            p.name
        )
        .unwrap();
        py += 40;
    }
    for (i, y, p) in [(1, py + 20, "VDD"), (2, py + 60, "VSS")] {
        let n = c.ports.len() + i;
        writeln!(
            s,
            "C {{devices/ipin.sym}} -360 {y} 0 0 {{name=p{n} lab={p} sim_pinnumber={n}}}"
        )
        .unwrap();
    }
    s
}

#[derive(Serialize)]
struct PinError<'a> {
    instance: &'a str,
    expected: BTreeSet<&'a str>,
    pin_order: &'a [String],
}

#[derive(Serialize)]
struct Audit<'a> {
    version: &'static str,
    status: &'static str,
    instances: usize,
    cell_histogram: BTreeMap<&'a str, usize>,
    components: IndexMap<&'a str, usize>,
    standard_cell_symbol_count: usize,
    connectivity_failures: Vec<PinError<'a>>,
    explicit_lab_pins: usize,
    label_coordinates: usize,
    power_binding: &'static str,
    output_aliases: IndexMap<&'a str, &'a str>,
    support_binding_status: &'static str,
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_reader(io::BufReader::new(file))
        .map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn write_file(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn export(root: &Path) -> Result<String, String> {
    let build = root.join("build");
    let xdir = build.join("xschem");
    let sdir = build.join("spice");
    let cdir = xdir.join("cells");
    let c: Circuit = read_json(&build.join("physical_dhir_v18_stage7.json"))?;
    let tech: Technology = read_json(&root.join("technology/tr1um_cell_spice_pins.json"))?;
    let aliases: IndexMap<_, _> = c
        .assignments
        .iter()
        .map(|a| (a.rhs.as_str(), a.lhs.as_str()))
        .collect();
    let mut histogram = BTreeMap::new();
    let mut groups: IndexMap<&str, Vec<&Cell>> = IndexMap::new();
    for cell in &c.cells {
        *histogram.entry(cell.kind.as_str()).or_insert(0) += 1;
        let group = cell
            .component
            .as_deref()
            .ok_or_else(|| format!("{}: missing component", cell.name))?;
        groups.entry(group).or_default().push(cell);
    }
    let mut layouts = BTreeMap::new();
    let mut files = Vec::new();
    for &kind in histogram.keys() {
        let pins = tech
            .cells
            .get(kind)
            .ok_or_else(|| format!("missing SPICE pin order for {kind}"))?;
        let pos = layout(pins);
        files.push((
            cdir.join(format!("{kind}.sym")),
            cell_symbol(kind, pins, &pos),
        ));
        layouts.insert(kind, pos);
    }
    let name = &c.module;
    files.push((xdir.join(format!("{name}_core.sym")), core_symbol(&c)));
    let mut sch = schematic_header(&c);
    let mut labels = Labels::default();
    let mut y = 0;
    for (group, cells) in &groups {
        writeln!(
            sch,
            "T {{{group} — {} cells}} 0 {y} 0 0 0.28 0.28 {{}}",
            cells.len()
        )
        .unwrap();
        y += 60;
        for (j, cell) in cells.iter().enumerate() {
            let center = ((j % 4) as i32 * 320 + 80, y + (j / 4) as i32 * 240);
            writeln!(
                sch,
                "C {{cells/{}.sym}} {} {} 0 0 {{name={}}}",
                cell.kind, center.0, center.1, cell.name
            )
            .unwrap();
            let pos = &layouts[cell.kind.as_str()];
            for pin in &tech.cells[&cell.kind] {
                labels.stub(
                    &mut sch,
                    center,
                    pos[pin.as_str()],
                    connected_net(cell, pin, &aliases)?,
                )?;
            }
        }
        y += cells.len().div_ceil(4) as i32 * 240 + 100;
    }
    files.push((xdir.join(format!("{name}_core.sch")), sch));
    let ports = c
        .ports
        .iter()
        .map(|p| p.name.as_str())
        .chain(["VDD", "VSS"])
        .collect::<Vec<_>>();
    let mut spice = format!(
        "* bio2rtl v1 trusted semantic core — generated from Physical DHIR\n* TR-1um standard-cell core only; POR/pads are not included.\n.subckt {name}_core {}\n",
        ports.join(" ")
    );
    // Ideal zero-volt ties express port aliases in SPICE, including multiple
    // named enables on one physical conductor. No silicon cell is introduced.
    for (i, p) in c.ports.iter().enumerate() {
        let rhs = c
            .assignments
            .iter()
            .find(|a| a.lhs == p.name)
            .map_or(p.name.as_str(), |a| a.rhs.as_str());
        let canonical = net(rhs, &aliases);
        if canonical != p.name {
            writeln!(spice, "Vportalias{i} {} {canonical} 0", p.name).unwrap();
        }
    }
    let mut bad = Vec::new();
    for cell in &c.cells {
        let pins = &tech.cells[&cell.kind];
        let mut expected: BTreeSet<_> = cell.ports.keys().map(String::as_str).collect();
        write!(spice, "X{}", cell.name).unwrap();
        for pin in pins {
            let wire = connected_net(cell, pin, &aliases)?;
            write!(spice, " {wire}").unwrap();
            if supply(pin).is_some() {
                expected.insert(pin.as_str());
            }
        }
        writeln!(spice, " {}", cell.kind).unwrap();
        if expected != pins.iter().map(String::as_str).collect() {
            bad.push(PinError {
                instance: &cell.name,
                expected,
                pin_order: pins,
            });
        }
    }
    writeln!(spice, ".ends {name}_core").unwrap();
    files.push((sdir.join(format!("{name}_core.spice")), spice));
    let used =
        serde_json::to_string(&histogram.keys().collect::<Vec<_>>()).map_err(|e| e.to_string())?;
    let helper = sdir.join("prepare_local_models.py");
    files.push((
        helper.clone(),
        include_str!("templates/prepare_local_models.py.in").replace("@CELL_LIST@", &used),
    ));
    let ok = bad.is_empty();
    let audit = Audit {
        version: VERSION,
        status: if ok { "PASS" } else { "FAIL" },
        instances: c.cells.len(),
        cell_histogram: histogram,
        components: groups.iter().map(|(&k, v)| (k, v.len())).collect(),
        standard_cell_symbol_count: layouts.len(),
        connectivity_failures: bad,
        explicit_lab_pins: labels.count,
        label_coordinates: labels.locations.len(),
        power_binding: "VDD/VSS explicit on every standard-cell instance",
        output_aliases: aliases,
        support_binding_status: "see ../../support_binding.json",
    };
    let mut report = serde_json::to_string_pretty(&audit).map_err(|e| e.to_string())?;
    report.push('\n');
    for dir in [&cdir, &sdir] {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    for (path, text) in files {
        write_file(&path, &text)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    write_file(&build.join("xschem_export_audit.json"), &report)?;
    if ok { Ok(report) } else { Err(report) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_supplies_and_literal_ties_override_output_aliases() {
        let c: Cell = serde_json::from_str(
            r#"{"name":"g","type":"buf","ports":{"A":" 1'd0 ","Y":"tap","VDD":"unused"}}"#,
        )
        .unwrap();
        let aliases = IndexMap::from([("tap", "signal"), ("1'd0", "shadow")]);
        assert_eq!(connected_net(&c, "Y", &aliases).unwrap(), "signal");
        assert_eq!(connected_net(&c, "A", &aliases).unwrap(), "VSS");
        assert_eq!(connected_net(&c, "GND", &aliases).unwrap(), "VSS");
        assert_eq!(connected_net(&c, "VDD", &aliases).unwrap(), "VDD");
        assert!(connected_net(&c, "B", &aliases).is_err());
    }

    #[test]
    fn rejects_label_coordinate_short_even_on_overlapping_instances() {
        let mut labels = Labels::default();
        let mut s = String::new();
        let p = Pin {
            x: -60,
            y: 0,
            direction: "in",
        };
        labels.stub(&mut s, (0, 0), p, "shared").unwrap();
        labels.stub(&mut s, (0, 0), p, "shared").unwrap();
        assert!(labels.stub(&mut s, (0, 0), p, "separate").is_err());
    }
}
