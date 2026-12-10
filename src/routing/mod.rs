//! Route standard-cell schematics on the ten-unit Xschem grid.
mod audit;
mod emit;
mod placement;
mod wire_index;

use crate::physical::Circuit;
use crate::xschem::{net, output, read_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type Point = (i32, i32);
type Pos = [i32; 4]; // Origin x, y, row and order within row.
const GRID: i32 = 10;
const BASE_PITCH: i32 = 1400;
fn snap(v: f64) -> i32 {
    (v / f64::from(GRID)).round_ties_even() as i32 * GRID
}

#[derive(Deserialize)]
struct Box2d {
    xmin: i32,
    xmax: i32,
    ymin: i32,
    ymax: i32,
}
#[derive(Deserialize)]
struct Terminal {
    x: f64,
    y: f64,
    #[serde(default)]
    dir: String,
}
#[derive(Deserialize)]
struct Geometry {
    bbox: Box2d,
    pins: IndexMap<String, Terminal>,
}
#[derive(Deserialize)]
struct Library {
    cells: BTreeMap<String, Geometry>,
}
struct Placement {
    positions: Vec<Pos>,
    audit: Value,
}

#[derive(Clone)]
struct End {
    cell: Option<usize>,
    pin: String,
    net: String,
    xy: Point,
    row: i32,
    output: bool,
}
struct Ends {
    by_net: IndexMap<String, Vec<usize>>,
    all: Vec<End>,
    cell_pins: usize,
}
impl Ends {
    fn insert(&mut self, end: End) {
        self.by_net
            .entry(end.net.clone())
            .or_default()
            .push(self.all.len());
        self.all.push(end);
    }
    fn new(c: &Circuit, lib: &Library, pos: &[Pos]) -> Result<Self, String> {
        let aliases = c
            .assignments
            .iter()
            .map(|a| (a.rhs.as_str(), a.lhs.as_str()))
            .collect();
        let mut ends = Self {
            by_net: IndexMap::new(),
            all: Vec::new(),
            cell_pins: 0,
        };
        for (i, cell) in c.cells.iter().enumerate() {
            let [x, y, r, _] = pos[i];
            let geo = lib
                .cells
                .get(&cell.kind)
                .ok_or_else(|| format!("missing symbol geometry for {}", cell.kind))?;
            if !geo.pins.iter().any(|(p, t)| output(p) || t.dir == "out") {
                return Err(format!("no output pin known for {}", cell.kind));
            }
            for (p, t) in &geo.pins {
                let wire = match crate::xschem::supply(p) {
                    Some(n) => n,
                    None => {
                        let value = cell
                            .ports
                            .get(p)
                            .ok_or_else(|| format!("{}:{p} missing in DHIR", cell.name))?;
                        net(value, &aliases)
                    }
                };
                ends.insert(End {
                    cell: Some(i),
                    pin: p.clone(),
                    net: wire.into(),
                    xy: (snap(f64::from(x) + t.x), snap(f64::from(y) + t.y)),
                    row: r,
                    output: output(p) || t.dir == "out",
                });
            }
        }
        ends.cell_pins = ends.all.len();
        let assigned: BTreeMap<_, _> = c
            .assignments
            .iter()
            .map(|a| (a.lhs.as_str(), a.rhs.as_str()))
            .collect();
        let mut port_rows = BTreeSet::new();
        for port in &c.ports {
            let wire = net(
                assigned
                    .get(port.name.as_str())
                    .copied()
                    .unwrap_or(&port.name),
                &aliases,
            );
            let mut rows: Vec<_> = ends
                .by_net
                .get(wire)
                .into_iter()
                .flatten()
                .map(|i| ends.all[*i].row)
                .collect();
            rows.sort();
            let mut row = if rows.is_empty() {
                0
            } else {
                let m = rows.len() / 2;
                ((f64::from(rows[m]) + f64::from(rows[(rows.len() - 1) / 2])) / 2.)
                    .round_ties_even() as i32
            };
            while !port_rows.insert((wire, row)) {
                row += 1;
            }
            ends.insert(End {
                cell: None,
                pin: port.name.clone(),
                net: wire.into(),
                xy: (0, 0),
                row,
                output: port.direction != "input",
            });
        }
        Ok(ends)
    }
}

struct Tracks {
    pitch: i32,
    track: BTreeMap<(i32, String), i32>,
    trunks: BTreeMap<String, i32>,
    left: i32,
    right: i32,
}
impl Tracks {
    fn new(ends: &Ends, left: i32, right: i32) -> Self {
        let mut touched: BTreeMap<i32, BTreeSet<&str>> = BTreeMap::new();
        let mut multi = BTreeSet::new();
        for (net, ids) in &ends.by_net {
            if net == "VDD" || net == "VSS" {
                continue;
            }
            let rows: BTreeSet<_> = ids.iter().map(|i| ends.all[*i].row).collect();
            if rows.len() > 1 {
                multi.insert(net);
            }
            for row in rows {
                touched.entry(row).or_default().insert(net);
            }
        }
        let max = touched.values().map(BTreeSet::len).max().unwrap_or(1);
        let pitch = BASE_PITCH.max(700 + max as i32 * 20);
        let mut track = BTreeMap::new();
        for (r, nets) in touched {
            for (i, n) in nets.iter().enumerate() {
                track.insert((r, (*n).to_owned()), 400 + r * pitch - 220 - i as i32 * 20);
            }
        }
        let trunks = multi
            .into_iter()
            .enumerate()
            .map(|(i, n)| {
                let gap = 320 + (i / 2) as i32 * 20;
                (
                    n.clone(),
                    snap(f64::from(if i % 2 == 0 { left - gap } else { right + gap })),
                )
            })
            .collect();
        Self {
            pitch,
            track,
            trunks,
            left,
            right,
        }
    }
    fn y(&self, r: i32) -> i32 {
        400 + r * self.pitch
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd, Hash, Serialize)]
struct Segment([i32; 4]);
impl Segment {
    fn new(a: Point, b: Point) -> Self {
        let ((x, y), (u, v)) = if a <= b { (a, b) } else { (b, a) };
        Self([x, y, u, v])
    }
    fn ends(self) -> [Point; 2] {
        let [x, y, u, v] = self.0;
        [(x, y), (u, v)]
    }
    fn horizontal(self) -> bool {
        self.0[1] == self.0[3]
    }
    fn on(self, p: Point) -> bool {
        let [x, y, u, v] = self.0;
        if x == u {
            p.0 == x && (y..=v).contains(&p.1)
        } else {
            p.1 == y && (x..=u).contains(&p.0)
        }
    }
    fn interior(self, p: Point) -> bool {
        self.on(p) && !self.ends().contains(&p)
    }
    fn connects(self, other: Self) -> bool {
        self.ends().iter().any(|p| other.on(*p)) || other.ends().iter().any(|p| self.on(*p))
    }
    fn distance(self, (x, y): Point) -> f64 {
        let [x1, y1, x2, y2] = self.0;
        f64::from(x - x.clamp(x1, x2)).hypot(f64::from(y - y.clamp(y1, y2)))
    }
}

#[derive(Default)]
struct Segments {
    nets: BTreeMap<String, indexmap::IndexSet<Segment>>,
}
impl Segments {
    fn add(&mut self, n: &str, a: Point, b: Point) {
        let point = |(x, y): Point| (snap(f64::from(x)), snap(f64::from(y)));
        let (a, b) = (point(a), point(b));
        if a != b {
            self.nets
                .entry(n.into())
                .or_default()
                .insert(Segment::new(a, b));
        }
    }
    fn split(self) -> Vec<(String, Segment)> {
        let mut out = Vec::new();
        for (net, segments) in self.nets {
            let mut cuts = vec![BTreeSet::new(); segments.len()];
            for (i, &a) in segments.iter().enumerate() {
                for (j, &b) in segments.iter().enumerate().skip(i + 1) {
                    if a.horizontal() == b.horizontal() {
                        continue;
                    }
                    let (h, v) = if a.horizontal() { (a, b) } else { (b, a) };
                    let p = (v.0[0], h.0[1]);
                    if a.on(p) && b.on(p) {
                        if a.interior(p) {
                            cuts[i].insert(p);
                        }
                        if b.interior(p) {
                            cuts[j].insert(p);
                        }
                    }
                }
            }
            let mut unique = indexmap::IndexSet::new();
            for (seg, cs) in segments.into_iter().zip(cuts) {
                let [mut start, last] = seg.ends();
                for end in cs.into_iter().chain([last]) {
                    unique.insert(Segment::new(start, end));
                    start = end;
                }
            }
            out.extend(unique.into_iter().map(|s| (net.clone(), s)));
        }
        out
    }
}

struct Routed {
    ends: Ends,
    wires: Vec<(String, Segment)>,
    nc: BTreeSet<usize>,
    nc_order: Vec<usize>,
    power: Vec<(&'static str, Point)>,
    tracks: Tracks,
}

fn route(c: &Circuit, lib: &Library, pos: &mut [Pos]) -> Result<Routed, String> {
    if pos.len() != c.cells.len() || pos.is_empty() {
        return Err("placement must include every cell".into());
    }
    let mut ends = Ends::new(c, lib, pos)?;
    let mut left = i32::MAX;
    let mut right = i32::MIN;
    for (cell, p) in c.cells.iter().zip(pos.iter()) {
        let b = &lib.cells[&cell.kind].bbox;
        left = left.min(p[0] + b.xmin);
        right = right.max(p[0] + b.xmax);
    }
    let tracks = Tracks::new(&ends, left, right);
    for p in pos.iter_mut() {
        p[1] = tracks.y(p[2]);
    }
    ends = Ends::new(c, lib, pos)?;
    let min_outer = tracks
        .trunks
        .values()
        .copied()
        .min()
        .unwrap_or(left - 320)
        .min(left - 320);
    let max_outer = tracks
        .trunks
        .values()
        .copied()
        .max()
        .unwrap_or(right + 320)
        .max(right + 320);
    for e in &mut ends.all[ends.cell_pins..] {
        e.xy = (
            snap(f64::from(if e.output {
                max_outer + 140
            } else {
                min_outer - 140
            })),
            tracks
                .track
                .get(&(e.row, e.net.clone()))
                .copied()
                .unwrap_or_else(|| tracks.y(e.row) - 220),
        );
    }
    let mut segs = Segments::default();
    let mut nc_order = Vec::new();
    let mut lanes = BTreeMap::new();
    for (n, ids) in ends.by_net.iter().collect::<BTreeMap<_, _>>() {
        if n == "VDD" || n == "VSS" {
            continue;
        }
        let first = &ends.all[ids[0]];
        if ids.len() == 1
            && ((first.cell.is_some() && first.output) || (first.cell.is_none() && !first.output))
        {
            nc_order.push(ids[0]);
            continue;
        }
        let mut byrow: BTreeMap<i32, Vec<Point>> = BTreeMap::new();
        for &id in ids {
            let e = &ends.all[id];
            let mut escape = e.xy;
            if let Some(i) = e.cell {
                let lane = lanes.entry((i, e.output)).or_insert(0);
                let bbox = &lib.cells[&c.cells[i].kind].bbox;
                let dx = if e.output {
                    bbox.xmax + 50 + *lane * 20
                } else {
                    bbox.xmin - 50 - *lane * 20
                };
                *lane += 1;
                escape.0 = snap(f64::from(pos[i][0] + dx));
                segs.add(n, e.xy, escape);
            }
            byrow.entry(e.row).or_default().push(escape);
        }
        let mut ys = Vec::new();
        for (row, points) in byrow {
            let y = tracks.track[&(row, n.clone())];
            ys.push(y);
            let mut xs = Vec::new();
            for p in points {
                segs.add(n, p, (p.0, y));
                xs.push(p.0);
            }
            if let Some(tx) = tracks.trunks.get(n) {
                xs.push(*tx);
            }
            if let (Some(x), Some(u)) = (xs.iter().min(), xs.iter().max()) {
                segs.add(n, (*x, y), (*u, y));
            }
        }
        if let Some(x) = tracks.trunks.get(n) {
            segs.add(n, (*x, ys[0]), (*x, *ys.last().unwrap()));
        }
    }
    let mut power = Vec::new();
    for (n, offset) in [("VDD", -130), ("VSS", 130)] {
        let mut byrow: BTreeMap<i32, Vec<Point>> = BTreeMap::new();
        for &i in ends.by_net.get(n).into_iter().flatten() {
            let e = &ends.all[i];
            let mut stub = e.xy;
            if let Some(cell) = e.cell {
                if crate::xschem::supply(&e.pin).is_none() {
                    let lane = lanes.entry((cell, e.output)).or_insert(0);
                    let bbox = &lib.cells[&c.cells[cell].kind].bbox;
                    stub.0 = pos[cell][0]
                        + if e.output {
                            bbox.xmax + 50 + *lane * 20
                        } else {
                            bbox.xmin - 50 - *lane * 20
                        };
                    *lane += 1;
                    segs.add(n, e.xy, stub);
                }
            } else {
                // A port tied to a supply needs its own drop to that rail.
                stub.1 = tracks.y(e.row) + offset;
                segs.add(n, e.xy, stub);
            }
            byrow.entry(e.row).or_default().push(stub);
        }
        let tx = snap(f64::from(if n == "VDD" { left - 160 } else { right + 160 }));
        let mut ys = Vec::new();
        for (row, points) in byrow {
            let y = tracks.y(row) + offset;
            ys.push(y);
            let mut x1 = tx;
            let mut x2 = tx;
            for p in points {
                segs.add(n, p, (p.0, y));
                x1 = x1.min(p.0);
                x2 = x2.max(p.0);
            }
            segs.add(n, (x1, y), (x2, y));
        }
        let (&first, &last) = ys
            .first()
            .zip(ys.last())
            .ok_or_else(|| format!("no routed power rail for {n}"))?;
        segs.add(n, (tx, first), (tx, last));
        let (px, py) = if n == "VDD" {
            (tx - 120, first)
        } else {
            (tx + 120, last)
        };
        segs.add(n, (px, py), (tx, py));
        power.push((n, (px, py)));
    }
    Ok(Routed {
        ends,
        wires: segs.split(),
        nc: nc_order.iter().copied().collect(),
        nc_order,
        power,
        tracks,
    })
}

pub fn export(root: &Path) -> Result<String, String> {
    let c: Circuit = read_json(&root.join("build/physical_dhir_v18_stage7.json"))?;
    let lib: Library = read_json(&root.join("technology/tr1um_xschem_symbol_geometry.json"))?;
    let mut placement = placement::place(&c, &lib)?;
    let routed = route(&c, &lib, &mut placement.positions)?;
    let report = audit::check(&c, &lib, &placement, &routed);
    emit::write(root, &c, &placement, &routed, report)
}
