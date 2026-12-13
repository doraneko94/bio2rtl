//! Orthogonal routing on an eight-pixel grid. Occupied tracks may only be
//! crossed transversely; only branches of the same source port share a track.
use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
const GRID: i32 = 8;
type Point = (i32, i32);
fn segment(a: Point, b: Point) -> (Point, Point) {
    (a.min(b), a.max(b))
}
struct Router {
    blocked: HashSet<Point>,
    tracks: HashMap<(Point, Point), usize>,
    bounds: Point,
}
impl Router {
    fn path(&self, start: Point, end: Point, net: usize) -> Option<Vec<Point>> {
        let mut queue = BinaryHeap::new();
        let mut parent = HashMap::new();
        let mut costs = HashMap::new();
        let distance = |p: Point| p.0.abs_diff(end.0) + p.1.abs_diff(end.1);
        queue.push(Reverse((distance(start), 0, start, 0usize)));
        costs.insert((start, 0), 0u32);
        while let Some(Reverse((_, cost, p, dir))) = queue.pop() {
            if costs[&(p, dir)] != cost {
                continue;
            }
            if p == end {
                let mut points = vec![p];
                let mut at = (p, dir);
                while let Some(&prev) = parent.get(&at) {
                    let (q, _): (Point, usize) = prev;
                    points.push(q);
                    at = prev
                }
                points.reverse();
                return Some(points);
            }
            for (d, (dx, dy)) in [(1, 0), (0, 1), (-1, 0), (0, -1)].into_iter().enumerate() {
                let q = (p.0 + dx, p.1 + dy);
                if q.0 < 1
                    || q.1 < 1
                    || q.0 > self.bounds.0
                    || q.1 > self.bounds.1
                    || self.blocked.contains(&q)
                {
                    continue;
                }
                let used = self.tracks.get(&segment(p, q));
                if used.is_some_and(|&k| k != net) {
                    continue;
                }
                let next =
                    cost + if used.is_some() { 1 } else { 3 } + if d == dir { 0 } else { 14 };
                if costs.get(&(q, d)).is_none_or(|&c| next < c) {
                    costs.insert((q, d), next);
                    parent.insert((q, d), (p, dir));
                    queue.push(Reverse((next + distance(q), next, q, d)));
                }
            }
        }
        None
    }
}
#[derive(Default)]
struct Block {
    id: String,
    name: String,
    detail: String,
    fid: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
struct Wire {
    from: String,
    to: String,
    port: String,
    role: String,
    titles: Vec<String>,
}
fn human(s: &str) -> String {
    let s = s.replace('_', " ");
    let mut ch = s.chars();
    ch.next()
        .map(|c| c.to_uppercase().collect::<String>() + ch.as_str())
        .unwrap_or_default()
}
pub(super) fn draw(view: &Value, features: &Value, expanded: bool) -> Option<String> {
    let nodes = view["nodes"].as_object()?;
    if nodes.is_empty() || nodes.len() > 48 {
        return None;
    }
    let edges: Vec<_> = rows(&view["connections"]).collect();
    let mut buses = BTreeMap::new();
    for (id, f) in objects(features) {
        let pins = objects(&f["outputs"]).collect::<Vec<_>>();
        if pins.len() < 2 {
            continue;
        }
        let mut bits = BTreeMap::new();
        for (p, b) in &pins {
            let pad = format!("GPIO{p}");
            let mut incoming = edges.iter().filter(|e| e["to"] == pad);
            if let (Some(e), None) = (incoming.next(), incoming.next())
                && e["from"] == *id
                && e["role"] == "output"
                && !edges.iter().any(|e| e["from"] == pad)
                && let Some(bit) = b.as_u64()
            {
                bits.insert(bit, pad);
            }
        }
        if bits.len() == pins.len() && bits.keys().copied().eq(0..bits.len() as u64) {
            for pad in bits.values() {
                buses.insert(pad.clone(), (format!("{id}-bus"), bits.len()));
            }
        }
    }
    let mut blocks = BTreeMap::new();
    for (id, n) in nodes {
        let mut key = id.clone();
        let kind = n["kind"].as_str().unwrap_or("circuit");
        let mut title = human(kind);
        let mut detail = n["spec"].as_str().unwrap_or("").to_string();
        let fid = if features.get(id).is_some() {
            id.clone()
        } else if expanded && objects(features).count() == 1 {
            objects(features).next()?.0.clone()
        } else {
            String::new()
        };
        if let Some((bus, count)) = buses.get(id) {
            key = bus.clone();
            title = format!("Output [{}:0]", count - 1);
            detail = format!("{count}-bit GPIO bus");
        } else if let Some(f) = features.get(id) {
            title = function_name(f).into();
            detail = if f["width"].is_null() {
                params(n)
            } else {
                bits(&f["width"])
            };
        } else if kind == "GPIO" {
            title = id.clone();
            detail = edges
                .iter()
                .filter(|e| e["from"] == *id)
                .filter_map(|e| e["input"].as_str())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ");
            if detail.is_empty() {
                detail = "Output pad".into();
            }
        } else if detail.is_empty() {
            detail = bits(&n["width"]);
        }
        if expanded && let Some(w) = n["width"].as_u64() {
            detail = format!("{w}b · {detail}");
        }
        blocks.insert(
            key.clone(),
            Block {
                id: key,
                name: title,
                detail,
                fid,
                ..Block::default()
            },
        );
    }
    if blocks.len() > 22 || edges.len() > 70 {
        return None;
    }
    let mut wires = Vec::<Wire>::new();
    for e in edges {
        let from = e["from"].as_str()?.to_owned();
        let target = e["to"].as_str()?;
        let bus = buses.get(target);
        let to = bus.map_or(target, |b| &b.0).to_owned();
        let port = if bus.is_some() {
            "bus"
        } else {
            e["output"].as_str()?
        };
        if let Some(last) = wires
            .iter_mut()
            .find(|w| bus.is_some() && w.from == from && w.to == to && w.port == port)
        {
            last.titles.push(wire_title(e));
            continue;
        }
        wires.push(Wire {
            from,
            to,
            port: port.into(),
            role: if e["role"] == "input"
                && matches!(e["input"].as_str(), Some("rising" | "falling"))
            {
                "event".to_owned()
            } else {
                label(&e["role"])
            },
            titles: vec![wire_title(e)],
        });
    }
    // Order from sources, breaking feedback cycles at the first reachable block.
    let mut levels = BTreeMap::<String, i32>::new();
    while levels.len() < blocks.len() {
        let pending = blocks.keys().filter(|id| !levels.contains_key(*id));
        let id = pending
            .min_by_key(|id| {
                let inc = wires
                    .iter()
                    .filter(|e| e.to.as_str() == id.as_str() && e.from != e.to);
                (
                    inc.clone()
                        .filter(|e| !levels.contains_key(&e.from))
                        .count(),
                    Reverse(inc.filter(|e| levels.contains_key(&e.from)).count()),
                )
            })?
            .clone();
        let col = wires
            .iter()
            .filter(|e| e.to == id)
            .filter_map(|e| levels.get(&e.from))
            .max()
            .map_or(0, |n| n + 1);
        levels.insert(id, col);
    }
    let max_col = *levels.values().max()?;
    for (id, col) in &mut levels {
        if !wires.iter().any(|w| &w.from == id) && wires.iter().any(|w| &w.to == id) {
            *col = max_col;
        }
    }
    let mut cols = BTreeMap::<i32, Vec<String>>::new();
    for (id, col) in &levels {
        cols.entry(*col).or_default().push(id.clone());
    }
    let outputs = |id: &str| {
        wires
            .iter()
            .filter(|w| w.from == id)
            .map(|w| w.port.as_str())
            .collect::<BTreeSet<_>>()
    };
    for b in blocks.values_mut() {
        let detail = b
            .detail
            .split(", ")
            .map(|s| s.chars().count().min(37))
            .max()
            .unwrap_or(0);
        let pixels = (b.name.chars().count() * 8)
            .max(detail * 6)
            .max(b.id.chars().count() * 6);
        b.w = ((pixels as i32 + 24 + GRID - 1) / GRID).max(13);
        b.h = (8 + 2 * (b.detail.split(", ").count() as i32 - 1)).max(
            2 + 2
                * (outputs(&b.id)
                    .len()
                    .max(wires.iter().filter(|w| w.to == b.id).count()) as i32),
        );
    }
    let heights: Vec<i32> = cols
        .values()
        .map(|ids| ids.iter().map(|id| blocks[id].h + 4).sum::<i32>() - 4)
        .collect();
    let tallest = *heights.iter().max()?;
    let mut x = 6;
    for (ids, h) in cols.values().zip(heights) {
        let w = ids.iter().map(|id| blocks[id].w).max()?;
        let mut y = 8 + (tallest - h) / 2;
        for id in ids {
            let b = blocks.get_mut(id)?;
            b.x = x;
            b.y = y;
            b.w = w;
            y += b.h + 4;
        }
        x += w + 7;
    }
    let mut router = Router {
        blocked: HashSet::new(),
        tracks: HashMap::new(),
        bounds: (x + 3, tallest + 20),
    };
    for b in blocks.values() {
        for xx in b.x - 1..=b.x + b.w + 1 {
            for yy in b.y - 1..=b.y + b.h + 1 {
                router.blocked.insert((xx, yy));
            }
        }
    }
    let mut nets = BTreeMap::new();
    let mut endpoints = vec![];
    for (i, w) in wires.iter().enumerate() {
        let a = blocks.get(&w.from)?;
        let b = blocks.get(&w.to)?;
        let ports = outputs(&a.id);
        let op = ports.iter().position(|&p| p == w.port)?;
        let dest = wires
            .iter()
            .enumerate()
            .filter(|(_, e)| e.to == b.id)
            .collect::<Vec<_>>();
        let ip = dest.iter().position(|(j, _)| *j == i)?;
        let source = (
            a.x + a.w,
            a.y + a.h * (op as i32 + 1) / (ports.len() as i32 + 1),
        );
        let target = (b.x, b.y + b.h * (ip as i32 + 1) / (dest.len() as i32 + 1));
        let next = nets.len();
        let net = *nets.entry((&w.from, &w.port)).or_insert(next);
        endpoints.push((source, target, net));
        for (p, delta) in [(source, 1), (target, -1)] {
            router.tracks.insert(segment(p, (p.0 + delta, p.1)), net);
            router
                .tracks
                .insert(segment((p.0 + delta, p.1), (p.0 + 2 * delta, p.1)), net);
        }
    }
    let mut body = String::new();
    let mut styles = BTreeSet::new();
    let mut junctions = BTreeMap::<(usize, Point), BTreeSet<Point>>::new();
    let mut extents = (i32::MAX, i32::MAX, 0, 0);
    let mut include = |p: Point| {
        extents.0 = extents.0.min(p.0);
        extents.1 = extents.1.min(p.1);
        extents.2 = extents.2.max(p.0);
        extents.3 = extents.3.max(p.1);
    };
    for (w, (p, q, net)) in wires.iter().zip(endpoints) {
        let mut path = vec![p, (p.0 + 1, p.1)];
        path.extend(router.path((p.0 + 2, p.1), (q.0 - 2, q.1), net)?);
        path.extend([(q.0 - 1, q.1), q]);
        for pair in path.windows(2) {
            let (u, v) = (pair[0], pair[1]);
            router.tracks.insert(segment(u, v), net);
            junctions.entry((net, u)).or_default().insert(v);
            junctions.entry((net, v)).or_default().insert(u);
        }
        let mut coords = vec![p];
        for ps in path.windows(3) {
            if ps[0].0 != ps[2].0 && ps[0].1 != ps[2].1 {
                coords.push(ps[1]);
            }
        }
        coords.push(q);
        let mut line = String::new();
        for (i, c) in coords.iter().enumerate() {
            include(*c);
            write!(
                line,
                "{}{} {}",
                if i == 0 { "M" } else { "L" },
                c.0 * GRID,
                c.1 * GRID
            )
            .ok()?;
        }
        let style = if w.role.contains("clear") || w.role.contains("initial") {
            "2 3"
        } else if matches!(w.role.as_str(), "event" | "sample_clock" | "control") {
            "6 3"
        } else {
            "none"
        };
        styles.insert(style);
        let owners = BTreeSet::from([blocks[&w.from].fid.as_str(), blocks[&w.to].fid.as_str()])
            .into_iter()
            .collect::<Vec<_>>()
            .join(" ");
        write!(body,"<path class='signal' data-source='{}' data-target='{}' data-net='{net}' data-features='{}' d='{line}' fill='none' stroke='#3c5966' stroke-width='1.6' stroke-dasharray='{style}' marker-end='url(#wire-arrow)'><title>{}</title>{}</path>",esc(&w.from),esc(&w.to),esc(&owners),w.titles.join(" · "),w.titles.iter().map(|t|format!("<desc>{t}</desc>")).collect::<String>()).ok()?;
    }
    for ((_, p), adj) in junctions {
        if adj.len() > 2 {
            write!(
                body,
                "<circle cx='{}' cy='{}' r='3' fill='#274953'/>",
                p.0 * GRID,
                p.1 * GRID
            )
            .ok()?;
        }
    }
    for b in blocks.values() {
        include((b.x, b.y));
        include((b.x + b.w, b.y + b.h));
        let (x, y, w, h) = (b.x * GRID, b.y * GRID, b.w * GRID, b.h * GRID);
        let id = esc(&b.id);
        let f = esc(&b.fid);
        let head = if id == esc(&b.name) {
            "GPIO".into()
        } else if f.is_empty() {
            id.clone()
        } else if f == id {
            f.clone()
        } else {
            format!("{f} · {id}")
        };
        let mut labels = String::new();
        for (i, line) in b.detail.split(", ").enumerate() {
            write!(
                labels,
                "<text x='{}' y='{}' font-size='11'>{}</text>",
                x + 10,
                y + 51 + 16 * i as i32,
                short(line, 37)
            )
            .ok()?;
        }
        write!(body,"<g data-node='{id}' data-features='{f}' tabindex='0'><title>{} · {}</title><rect x='{x}' y='{y}' width='{w}' height='{h}' rx='3' fill='{}' stroke='#526a74'/><text x='{}' y='{}' font-size='10' fill='#42636e'>{head}</text><text x='{}' y='{}' font-size='14' font-weight='bold'>{}</text>{labels}</g>",esc(&b.name),esc(&b.detail),if f.is_empty(){"#fff"}else{"#edf4f4"},x+10,y+14,x+10,y+34,esc(&b.name)).ok()?;
    }
    let (l, t, r, b) = extents;
    let (x, y) = ((l - 3) * GRID, (t - 3) * GRID);
    let mut right = r * GRID;
    let mut bottom = b * GRID;
    if !styles.is_empty() {
        let left = l * GRID;
        let mut cursor = left;
        let baseline = bottom + 26;
        let mut legend = String::new();
        for (dash, text, span) in [
            ("none", "Data", 64),
            ("6 3", "Control / event", 115),
            ("2 3", "Reset / initialization", 146),
        ] {
            if styles.contains(dash) {
                write!(legend,"<path d='M{cursor} {}h20' fill='none' stroke='#3c5966' stroke-width='1.6' stroke-dasharray='{dash}'/><text x='{}' y='{baseline}'>{text}</text>",baseline-4,cursor+25).ok()?;
                cursor += span;
            }
        }
        right = right.max(cursor - 6);
        bottom = baseline + 5;
        write!(
            body,
            "<g data-legend='signals' font-size='11' fill='#405963'>{legend}</g>"
        )
        .ok()?;
    }
    let width = right - x + 3 * GRID;
    let height = bottom - y + 3 * GRID;
    Some(format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='{x} {y} {width} {height}' width='{width}' height='{height}' role='img' font-family='Arial,sans-serif' fill='#192e37'><title>Functional architecture</title><desc>Signal flow follows arrows. Dashed lines indicate sampled control; dotted lines indicate clear or initialization. Dots mark connected branches.</desc><defs><marker id='wire-arrow' viewBox='0 0 8 8' refX='8' refY='4' markerWidth='6' markerHeight='6' orient='auto'><path d='M0 0L8 4L0 8Z' fill='#3c5966'/></marker></defs><rect x='{x}' y='{y}' width='{width}' height='{height}' fill='white'/>{body}</svg>"
    ))
}
