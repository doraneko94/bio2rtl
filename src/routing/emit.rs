use super::*;
use crate::xschem::write_file;
use serde_json::json;
use std::fmt::Write;

const HEADER: &str = "v {xschem version=3.4.8RC file_version=1.3}\nG {}\n";
const SECTIONS: &str = "V {}\nS {}\nF {}\nE {}\n";

fn symbol(c: &Circuit) -> Result<String, String> {
    let inputs: Vec<_> = c
        .ports
        .iter()
        .filter(|p| p.direction == "input")
        .map(|p| p.name.as_str())
        .collect();
    let outputs: Vec<_> = c
        .ports
        .iter()
        .filter(|p| p.direction == "output")
        .map(|p| p.name.as_str())
        .collect();
    let height = 180.max(20 * ((inputs.len() + 2).max(outputs.len()) as i32 + 2));
    let top = -height / 2;
    let bot = height / 2;
    let mut s = format!(
        "{HEADER}K {{type=subcircuit\nformat=\"@name @pinlist {}_core\"\ntemplate=\"name=x1\"\n}}\n{SECTIONS}P 4 5 -130 {top} 130 {top} 130 {bot} -130 {bot} -130 {top} {{}}\n",
        c.module
    );
    let left: Vec<_> = ["VDD"].into_iter().chain(inputs).chain(["VSS"]).collect();
    let mut loc = BTreeMap::new();
    for (x, pins) in [(-150, left), (150, outputs)] {
        for (i, n) in pins.into_iter().enumerate() {
            loc.insert(n, (x, top + 20 + 20 * i as i32));
        }
    }
    for (i, n) in c
        .ports
        .iter()
        .map(|p| p.name.as_str())
        .chain(["VDD", "VSS"])
        .enumerate()
    {
        let &(x, y) = loc
            .get(n)
            .ok_or_else(|| format!("cannot place symbol pin {n}"))?;
        let (x1, x2, tx, flip, dir) = if x < 0 {
            (-150, -130, -125, 0, "in")
        } else {
            (130, 150, 125, 1, "out")
        };
        let (fx, fy) = (f64::from(x), f64::from(y));
        let num = i + 1;
        writeln!(
            s,
            "B 5 {} {} {} {} {{name={n} dir={dir} sim_pinnumber={num}}}",
            fx - 2.5,
            fy - 2.5,
            fx + 2.5,
            fy + 2.5
        )
        .unwrap();
        writeln!(
            s,
            "L 4 {x1} {y} {x2} {y} {{}}\nT {{{n}}} {tx} {} 0 {flip} 0.2 0.2 {{}}",
            y - 4
        )
        .unwrap();
    }
    Ok(s)
}

fn schematic(c: &Circuit, p: &Placement, r: &Routed) -> String {
    let mut s = format!(
        "{HEADER}K {{}}\n{SECTIONS}T {{TR-1um routed core: generic row placement, M1-horizontal / M2-vertical intent}} 300 120 0 0 0.3 0.3 {{}}\nT {{Topology explicit; grid10; wire/pin clearance >=10; no internal lab_pin remote connections}} 300 160 0 0 0.2 0.2 {{}}\n"
    );
    for row in p.positions.iter().map(|p| p[2]).collect::<BTreeSet<_>>() {
        writeln!(
            s,
            "T {{ROW {row}}} 220 {} 0 0 0.14 0.14 {{}}",
            r.tracks.y(row) - 90
        )
        .unwrap();
    }
    for (_, seg) in &r.wires {
        let [x, y, u, v] = seg.0;
        writeln!(s, "N {x} {y} {u} {v} {{}}").unwrap();
    }
    for (cell, [x, y, _, _]) in c.cells.iter().zip(&p.positions) {
        writeln!(
            s,
            "C {{TR-1um_5_stdcell/{}.sym}} {x} {y} 0 0 {{name=x{}}}",
            cell.kind, cell.name
        )
        .unwrap();
    }
    let mut number = 0;
    let mut port = |sym: &str, n: &str, (x, y): Point, alias: bool| {
        // Xschem gives a connected wire one net name. Keep port identities
        // distinct with the same ideal short used by the mapped SPICE deck.
        let x = if alias {
            let dx = if sym == "opin" { 30 } else { -30 };
            let center = x + dx;
            writeln!(
                s,
                "C {{devices/vsource.sym}} {center} {y} 1 0 {{name=Vportalias{number} value=0}}"
            )
            .unwrap();
            x + 2 * dx
        } else {
            x
        };
        number += 1;
        writeln!(
            s,
            "C {{devices/{sym}.sym}} {x} {y} 0 0 {{name=p{number} lab={n} sim_pinnumber={number}}}"
        )
        .unwrap();
    };
    for e in &r.ends.all[r.ends.cell_pins..] {
        port(
            if e.output { "opin" } else { "ipin" },
            &e.pin,
            e.xy,
            e.pin != e.net,
        );
    }
    for &(n, xy) in &r.power {
        port("ipin", n, xy, false);
    }
    for (i, id) in r.nc_order.iter().enumerate() {
        let (x, y) = r.ends.all[*id].xy;
        writeln!(
            s,
            "C {{devices/noconn.sym}} {x} {y} 0 0 {{name=NC{}}}",
            i + 1
        )
        .unwrap();
    }
    s
}

// Full symbol and terminal view for headless LVS. Local named connections
// avoid the geometric intersection search on very long row-routing tracks.
fn labelled(c: &Circuit, p: &Placement, r: &Routed) -> String {
    let mut s = format!("{HEADER}K {{}}\n{SECTIONS}");
    let loc = |i: usize| ((i % 64) as i32 * 600, (i / 64) as i32 * 400);
    for (i, cell) in c.cells.iter().enumerate() {
        let (x, y) = loc(i);
        writeln!(
            s,
            "C {{TR-1um_5_stdcell/{}.sym}} {x} {y} 0 0 {{name=x{}}}",
            cell.kind, cell.name
        )
        .unwrap();
    }
    for (j, e) in r.ends.all[..r.ends.cell_pins].iter().enumerate() {
        let i = e.cell.expect("cell pin");
        let (x, y) = loc(i);
        let [ox, oy, _, _] = p.positions[i];
        writeln!(
            s,
            "C {{devices/lab_pin.sym}} {} {} 0 0 {{name=n{j} lab={}}}",
            x + e.xy.0 - ox,
            y + e.xy.1 - oy,
            e.net
        )
        .unwrap();
    }
    for (i, (label, net, sym)) in r.ends.all[r.ends.cell_pins..]
        .iter()
        .map(|e| {
            (
                e.pin.as_str(),
                e.net.as_str(),
                if e.output { "opin" } else { "ipin" },
            )
        })
        .chain(r.power.iter().map(|&(n, _)| (n, n, "ipin")))
        .enumerate()
    {
        let x = (i as i32) * 180;
        writeln!(
            s,
            "C {{devices/{sym}.sym}} {x} -500 0 0 {{name=p{} lab={label} sim_pinnumber={}}}",
            i + 1,
            i + 1
        )
        .unwrap();
        if label != net {
            writeln!(
                s,
                "C {{devices/vsource.sym}} {} -500 1 0 {{name=Vportalias{i} value=0}}",
                x + 30
            )
            .unwrap();
            writeln!(
                s,
                "C {{devices/lab_pin.sym}} {} -500 0 0 {{name=a{i} lab={net}}}",
                x + 60
            )
            .unwrap();
        }
    }
    s
}
pub(super) fn write(
    root: &Path,
    c: &Circuit,
    p: &Placement,
    r: &Routed,
    mut audit: Value,
) -> Result<String, String> {
    let build = root.join("build");
    let dir = build.join("xschem");
    let name = &c.module;
    let audit_path = build.join("routed_xschem_export_audit.json");
    let pretty = |v: &Value| {
        serde_json::to_string_pretty(v)
            .map(|s| s + "\n")
            .map_err(|e| e.to_string())
    };
    if audit["status"] != "PASS" {
        let text = pretty(&audit)?;
        write_file(&audit_path, &text)?;
        return Err(text);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    write_file(
        &dir.join("xschemrc.bio2rtl"),
        include_str!("../templates/xschemrc.bio2rtl"),
    )?;
    let sym = symbol(c)?;
    write_file(&dir.join(format!("{name}_core.sch")), &schematic(c, p, r))?;
    if c.cells.len() >= 1024 {
        let local = dir.join("labelled");
        std::fs::create_dir_all(&local).map_err(|e| e.to_string())?;
        write_file(&local.join(format!("{name}_core.sch")), &labelled(c, p, r))?;
        write_file(&local.join(format!("{name}_core.sym")), &sym)?;
    }
    for suffix in ["_core.sym", "_tb.sym"] {
        write_file(&dir.join(format!("{name}{suffix}")), &sym)?;
    }
    let local = dir.join("cells");
    if local.is_dir() {
        std::fs::remove_dir_all(&local).map_err(|e| format!("{}: {e}", local.display()))?;
    }
    let cells:Vec<_>=c.cells.iter().zip(&p.positions).map(|(c,[x,y,row,ord])|json!({"instance":c.name,"cell_type":c.kind,"x":x,"y":y,"row":row,"order":ord})).collect();
    let segs: Vec<_> = r
        .wires
        .iter()
        .map(|(n, s)| {
            let [x1, y1, x2, y2] = s.0;
            json!({"net":n,"x1":x1,"y1":y1,"x2":x2,"y2":y2,"orientation":if y1==y2{"H"}else{"V"},
        "corridor":if x1==x2&&(x1<=r.tracks.left||x1>=r.tracks.right){"outer"}else{"local"}})
        })
        .collect();
    let guide = json!({"version":"bio2rtl-route-guide-v1","grid":GRID,"layer_intent":{"horizontal":"M1","vertical":"M2"},"cells":cells,"segments":segs,"long_net_outer_trunks":r.tracks.trunks,"audit_status":audit["status"]});
    write_file(
        &build.join(format!("{name}.route_guide.json")),
        &pretty(&guide)?,
    )?;
    let mut histogram = BTreeMap::new();
    for cell in &c.cells {
        *histogram.entry(&cell.kind).or_insert(0) += 1;
    }
    audit["canonical_core_schematic"] = json!(format!("build/xschem/{name}_core.sch"));
    audit["core_symbol"] = json!(format!("build/xschem/{name}_core.sym"));
    audit["route_guide"] = json!(format!("build/{name}.route_guide.json"));
    audit["cell_histogram"] = json!(histogram);
    let text = pretty(&audit)?;
    write_file(&audit_path, &text)?;
    Ok(text)
}
