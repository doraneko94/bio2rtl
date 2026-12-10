use super::*;
use serde_json::json;

#[derive(Default)]
struct Violations {
    count: usize,
    first: Vec<Value>,
}
impl Violations {
    fn record(&mut self, detail: impl FnOnce() -> Value) {
        self.count += 1;
        if self.first.len() < 20 {
            self.first.push(detail());
        }
    }
}

struct Components(Vec<usize>);
impl Components {
    fn new(n: usize) -> Self {
        Self((0..n).collect())
    }
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, i: usize, j: usize) {
        let i = self.root(i);
        let j = self.root(j);
        self.0[j] = i;
    }
}

pub(super) fn check(c: &Circuit, lib: &Library, place: &Placement, r: &Routed) -> Value {
    let mut off = Violations::default();
    let mut zero = 0;
    let mut floating = Violations::default();
    let mut foreign = Violations::default();
    let mut parallel = Violations::default();
    let mut contacts = Violations::default();
    let mut splits = Violations::default();
    let mut overlaps = Violations::default();
    let mut long = Violations::default();
    let mut cells: Vec<_> = place.positions.iter().enumerate().collect();
    cells.sort_by_key(|(_, p)| (p[2], p[3]));
    let mut row_counts = BTreeMap::new();
    for (i, &[x, y, row, _]) in cells {
        *row_counts.entry(row).or_insert(0) += 1;
        if x % GRID != 0 || y % GRID != 0 {
            off.record(|| json!(["cell", c.cells[i].name, x, y]));
        }
    }
    let mut by_net: BTreeMap<&str, Vec<Segment>> = BTreeMap::new();
    for (n, s) in &r.wires {
        by_net.entry(n).or_default().push(*s);
        if s.0.iter().any(|i| i % GRID != 0) {
            off.record(|| json!(["wire", n, s]));
        }
        let [a, b] = s.ends();
        if a == b {
            zero += 1;
        }
        if a.0 == b.0
            && r.tracks.left < a.0
            && a.0 < r.tracks.right
            && b.1 - a.1 >= 2 * r.tracks.pitch
        {
            long.record(|| json!([n, s]));
        }
    }
    let wires = |n: &str| by_net.get(n).map(Vec::as_slice).unwrap_or_default();
    let index = wire_index::WireIndex::new(r.wires.iter().map(|(_, s)| *s));
    let mut candidates = Vec::new();
    let mut min_dist: Option<f64> = None;
    for (i, e) in r.ends.all[..r.ends.cell_pins].iter().enumerate() {
        let cell = &c.cells[e.cell.unwrap()];
        if !r.nc.contains(&i) && !wires(&e.net).iter().any(|s| s.on(e.xy)) {
            floating.record(|| json!([cell.name, e.pin, e.net]));
        }
        if min_dist.is_none() {
            min_dist = r
                .wires
                .iter()
                .find(|(n, _)| *n != e.net)
                .map(|(_, s)| s.distance(e.xy));
        }
        let Some(bound) = min_dist else { continue };
        // All smaller distances, plus every clearance violation, lie inside
        // this square. Exact Euclidean distance is evaluated on each candidate.
        let (x, y) = e.xy;
        index.query([x, y, x, y], (bound.ceil() as i32).max(10), &mut candidates);
        for &id in &candidates {
            let (n, s) = &r.wires[id];
            if *n == e.net {
                continue;
            }
            let dist = s.distance(e.xy);
            min_dist = Some(min_dist.map_or(dist, |d| d.min(dist)));
            if dist < 10. - 1e-9 {
                foreign.record(|| json!([cell.name, e.pin, e.net, n, s, dist]));
            }
        }
    }
    for (net, ids) in &r.ends.by_net {
        let ws = wires(net);
        let mut points = Vec::new();
        for i in ids {
            let e = &r.ends.all[*i];
            if r.nc.contains(i) {
                continue;
            }
            points.push(e.xy);
            if e.cell.is_none() && !ws.iter().any(|s| s.on(e.xy)) {
                floating.record(|| json!(["PORT", e.pin, net]));
            }
        }
        points.extend(r.power.iter().filter(|(n, _)| *n == net).map(|p| p.1));
        if points.is_empty() {
            continue;
        }
        let mut components = Components::new(ws.len());
        for (i, &a) in ws.iter().enumerate() {
            for (j, &b) in ws.iter().enumerate().skip(i + 1) {
                if a.connects(b) {
                    components.join(i, j);
                }
            }
        }
        let mut seen = BTreeSet::new();
        let mut missed = 0;
        for &p in &points {
            if let Some(i) = ws.iter().position(|s| s.on(p)) {
                seen.insert(components.root(i));
            } else {
                missed += 1;
            }
        }
        if missed > 0 || seen.len() > 1 {
            splits.record(|| json!([net, points.len(), seen.len(), missed]));
        }
    }
    for (i, (net, a)) in r.wires.iter().enumerate() {
        index.query(a.0, 9, &mut candidates);
        for &j in &candidates[candidates.partition_point(|&j| j <= i)..] {
            let (other, b) = &r.wires[j];
            if net == other {
                continue;
            }
            if a.horizontal() == b.horizontal() {
                let axis = usize::from(!a.horizontal());
                if a.0[axis + 2].min(b.0[axis + 2]) > a.0[axis].max(b.0[axis])
                    && (a.0[1 - axis] - b.0[1 - axis]).abs() < 10
                {
                    parallel.record(|| json!([net, other, a, b]));
                }
            }
            for (src, dst, from, to) in [(a, b, net, other), (b, a, other, net)] {
                for p in src.ends() {
                    if dst.on(p) {
                        contacts.record(|| json!([from, to, p, dst]));
                    }
                }
            }
        }
    }
    let bounds = |i: usize| {
        let [x, y, _, _] = place.positions[i];
        let b = &lib.cells[&c.cells[i].kind].bbox;
        [x + b.xmin, y + b.ymin, x + b.xmax, y + b.ymax]
    };
    let cell_bounds: Vec<_> = (0..c.cells.len()).map(bounds).collect();
    for (i, one) in c.cells.iter().enumerate() {
        let a = cell_bounds[i];
        for (j, two) in c.cells.iter().enumerate().skip(i + 1) {
            let b = cell_bounds[j];
            if a[0].max(b[0]) < a[2].min(b[2]) && a[1].max(b[1]) < a[3].min(b[3]) {
                overlaps.record(|| json!([one.name, two.name]));
            }
        }
    }
    let pass = zero == 0
        && [
            &off, &floating, &foreign, &parallel, &contacts, &splits, &overlaps, &long,
        ]
        .iter()
        .all(|f| f.count == 0);
    let unconnected: Vec<_> = r
        .nc_order
        .iter()
        .map(|i| {
            let e = &r.ends.all[*i];
            match e.cell {
                Some(id) => json!({"instance":c.cells[id].name,"cell_type":c.cells[id].kind,"pin":e.pin,"net":e.net}),
                None => json!({"instance":"PORT","direction":"input","pin":e.pin,"net":e.net}),
            }
        })
        .collect();
    json!({"version":"bio2rtl-routing-aware-core-xschem-export-v3","status":if pass{"PASS"}else{"FAIL"},"grid":GRID,
        "rows":row_counts.len(),"row_counts":row_counts,"wire_segments":r.wires.len(),"lab_pin_count":0,"wire_lab_count":0,
        "off_grid_count":off.count,"zero_length_wire_count":zero,"floating_or_ambiguous_terminals":floating.count,
        "foreign_net_wire_to_unrelated_pin_violation_count":foreign.count,"foreign_net_wire_to_unrelated_pin_distance_min":min_dist,
        "different_net_parallel_wire_spacing_violation_count":parallel.count,"endpoint_on_foreign_wire_contact_count":contacts.count,
        "split_net_count":splits.count,"cell_overlap_count":overlaps.count,"internal_vertical_segments_spanning_2plus_rows":long.count,
        "noconn_count":r.nc_order.len(),"noconn_pins":unconnected,"cell_count":c.cells.len(),"row_pitch":r.tracks.pitch,"placement":place.audit,
        "details":{"off_grid":off.first,"floating":floating.first,"foreign_pin":foreign.first,"parallel":parallel.first,
            "endpoint_contacts":contacts.first,"splits":splits.first,"overlaps":overlaps.first,"long_internal":long.first}})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossings_need_an_endpoint_and_touching_collinear_segments_connect() {
        let h = Segment::new((0, 20), (100, 20));
        assert!(!h.connects(Segment::new((50, 10), (50, 30))));
        assert!(h.connects(Segment::new((50, 20), (50, 30))));
        assert!(h.connects(Segment::new((100, 20), (200, 20))));
        assert!(h.connects(Segment::new((35, 20), (45, 20))));
        assert_eq!(h.distance((103, 24)), 5.);
    }
}
