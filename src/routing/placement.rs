use super::*;
use indexmap::IndexSet;
use serde_json::json;
use std::collections::VecDeque;

// Equal-degree nodes in the reference RCM keep the iteration order of a
// CPython set of nonnegative integer node indices. Reproduce that tie-break
// so a compiler migration does not move cells in existing schematic layouts.
struct NodeSet {
    slots: Vec<Option<usize>>,
    used: usize,
}
impl NodeSet {
    fn new() -> Self {
        Self {
            slots: vec![None; 8],
            used: 0,
        }
    }
    fn from_order(order: impl IntoIterator<Item = usize>) -> Self {
        let mut s = Self::new();
        for v in order {
            s.add(v);
        }
        s
    }
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.slots.iter().copied().flatten()
    }
    fn insert_slot(slots: &mut [Option<usize>], v: usize) -> bool {
        let mask = slots.len() - 1;
        let mut i = v & mask;
        let mut perturb = v;
        loop {
            let end = if i + 9 <= mask { i + 9 } else { i };
            for slot in &mut slots[i..=end] {
                match *slot {
                    Some(n) if n == v => return false,
                    None => {
                        *slot = Some(v);
                        return true;
                    }
                    _ => {}
                }
            }
            perturb >>= 5;
            i = (i.wrapping_mul(5).wrapping_add(1).wrapping_add(perturb)) & mask;
        }
    }
    fn resize(&mut self, minimum: usize) {
        let size = (minimum + 1).next_power_of_two().max(8);
        let mut new = vec![None; size];
        for v in self.iter() {
            Self::insert_slot(&mut new, v);
        }
        self.slots = new;
    }
    fn add(&mut self, v: usize) {
        if Self::insert_slot(&mut self.slots, v) {
            self.used += 1;
            if self.used * 5 >= (self.slots.len() - 1) * 3 {
                self.resize(self.used * if self.used > 50_000 { 2 } else { 4 });
            }
        }
    }
    fn difference(&self, visited: &BTreeSet<usize>) -> Vec<usize> {
        if (self.used >> 2) <= visited.len() {
            return Self::from_order(self.iter().filter(|v| !visited.contains(v)))
                .iter()
                .collect();
        }
        let mut retained = Self::new();
        if self.used * 5 >= (retained.slots.len() - 1) * 3 {
            retained.resize(self.used * 2);
        }
        if retained.slots.len() == self.slots.len() {
            retained.slots.clone_from(&self.slots);
        } else {
            for v in self.iter() {
                Self::insert_slot(&mut retained.slots, v);
            }
        }
        retained.used = self.used;
        for slot in &mut retained.slots {
            if slot.is_some_and(|i| visited.contains(&i)) {
                *slot = None;
                retained.used -= 1;
            }
        }
        if self.used - retained.used > (retained.slots.len() - 1) / 4 {
            retained.resize(retained.used * if retained.used > 50_000 { 2 } else { 4 });
        }
        retained.iter().collect()
    }
}

type Graph = Vec<IndexSet<usize>>;
fn graph(c: &Circuit, lib: &Library) -> Result<Graph, String> {
    let aliases = IndexMap::new();
    let mut producers = BTreeMap::new();
    let mut out = BTreeMap::new();
    for cell in &c.cells {
        if !out.contains_key(&cell.kind) {
            let geo = lib
                .cells
                .get(&cell.kind)
                .ok_or_else(|| format!("missing TR-1um symbol geometry for {}", cell.kind))?;
            let pins: BTreeSet<_> = geo
                .pins
                .iter()
                .filter(|(p, t)| output(p) || t.dir == "out")
                .map(|(n, _)| n.as_str())
                .collect();
            if pins.is_empty() {
                return Err(format!("no output pin known for {}", cell.kind));
            }
            out.insert(&cell.kind, pins);
        }
    }
    for (i, cell) in c.cells.iter().enumerate() {
        for (pin, wire) in &cell.ports {
            if out[&cell.kind].contains(pin.as_str()) {
                producers.insert(net(wire, &aliases), i);
            }
        }
    }
    let mut adjacent = vec![IndexSet::new(); c.cells.len()];
    for (j, cell) in c.cells.iter().enumerate() {
        for (pin, wire) in &cell.ports {
            if out[&cell.kind].contains(pin.as_str()) || crate::xschem::supply(pin).is_some() {
                continue;
            }
            if let Some(&i) = producers.get(net(wire, &aliases))
                && i != j
            {
                adjacent[i].insert(j);
                adjacent[j].insert(i);
            }
        }
    }
    Ok(adjacent)
}

fn levels(adj: &Graph, source: usize) -> Vec<Vec<usize>> {
    let mut seen = BTreeSet::from([source]);
    let mut rows = vec![vec![source]];
    loop {
        let next: Vec<_> = rows
            .last()
            .unwrap()
            .iter()
            .flat_map(|i| adj[*i].iter().copied())
            .filter(|n| seen.insert(*n))
            .collect();
        if next.is_empty() {
            break;
        }
        rows.push(next);
    }
    rows
}

fn ordering(adj: &Graph) -> Vec<usize> {
    let mut result = Vec::new();
    let mut visited = BTreeSet::new();
    for source in 0..adj.len() {
        if visited.contains(&source) {
            continue;
        }
        let component = levels(adj, source);
        let members = NodeSet::from_order(component.iter().flatten().copied());
        let mut start = if members.used * 2 < adj.len() {
            NodeSet::from_order(members.iter())
                .iter()
                .next()
                .unwrap_or(source)
        } else {
            source
        };
        let mut max_depth = 0;
        loop {
            let rows = levels(adj, start);
            if rows.len() - 1 <= max_depth {
                break;
            }
            max_depth = rows.len() - 1;
            start = *rows
                .last()
                .unwrap()
                .iter()
                .min_by_key(|i| adj[**i].len())
                .unwrap();
        }
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(i) = queue.pop_front() {
            result.push(i);
            let children = NodeSet::from_order(adj[i].iter().copied());
            let mut children = children.difference(&seen);
            children.sort_by_key(|j| adj[*j].len());
            seen.extend(&children);
            queue.extend(children);
        }
        visited.extend(seen);
    }
    result.reverse();
    result
}

pub(super) fn place(c: &Circuit, lib: &Library) -> Result<Placement, String> {
    let graph = graph(c, lib)?;
    let n = c.cells.len();
    if n == 0 {
        return Err("cannot route a circuit without standard cells".into());
    }
    let order = ordering(&graph);
    let target = 4.max((1.2 * (n as f64).sqrt()).ceil() as usize);
    let rows = n.div_ceil(target);
    let mut offset = 0;
    let mut members = Vec::new();
    let mut ranks = vec![(0, 0); n];
    for r in 0..rows {
        let count = n / rows + usize::from(r < n % rows);
        let nodes = order[offset..offset + count].to_vec();
        offset += count;
        for (j, &i) in nodes.iter().enumerate() {
            ranks[i] = (r, j);
        }
        members.push(nodes);
    }
    let mut positions = vec![[0; 4]; n];
    for (r, nodes) in members.iter_mut().enumerate() {
        let mean = |i: usize| {
            let mut sum = 0usize;
            let mut count = 0;
            for j in &graph[i] {
                let (row, rank) = ranks[*j];
                if r.abs_diff(row) <= 1 {
                    sum += rank;
                    count += 1;
                }
            }
            if count > 0 {
                sum as f64 / count as f64
            } else {
                ranks[i].1 as f64
            }
        };
        nodes.sort_by(|a, b| {
            mean(*a)
                .total_cmp(&mean(*b))
                .then_with(|| c.cells[*a].name.cmp(&c.cells[*b].name))
        });
        for (j, i) in nodes.iter().enumerate() {
            positions[*i] = [
                520 + j as i32 * 700 + r as i32 * 230,
                400 + r as i32 * BASE_PITCH,
                r as i32,
                j as i32,
            ];
        }
    }
    let names: Vec<Vec<_>> = members
        .iter()
        .map(|v| v.iter().map(|i| &c.cells[*i].name).collect())
        .collect();
    let counts: Vec<_> = members.iter().map(Vec::len).collect();
    let audit = json!({"placement_strategy":"connectivity RCM + balanced horizontal rows + deterministic barycentric order",
        "rows":rows,"row_counts":counts,"target_cells_per_row":target,"row_members":names});
    Ok(Placement { positions, audit })
}
