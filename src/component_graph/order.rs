//! Condense sequential feedback cycles before ordering components by their net dependencies.
use super::{Contract, Map, Set};

fn visit(v: usize, edges: &[Set<usize>], seen: &mut [bool], finish: &mut Vec<usize>) {
    if std::mem::replace(&mut seen[v], true) {
        return;
    }
    for &w in &edges[v] {
        visit(w, edges, seen, finish);
    }
    finish.push(v);
}
pub(super) fn order(contracts: &Map<String, Contract>) -> Vec<String> {
    let names: Vec<_> = contracts.keys().collect();
    let cs: Vec<_> = contracts.values().collect();
    let n = cs.len();
    let mut edges = vec![Set::new(); n];
    let mut reverse = edges.clone();
    for (i, c) in cs.iter().enumerate() {
        for (j, target) in cs.iter().enumerate() {
            if i != j && !c.outputs.is_disjoint(&target.inputs) {
                edges[i].insert(j);
                reverse[j].insert(i);
            }
        }
    }
    let mut visited = vec![false; n];
    let mut post = Vec::new();
    for v in 0..n {
        visit(v, &edges, &mut visited, &mut post);
    }
    visited.fill(false);
    let mut owner = vec![0; n];
    let mut groups = Vec::new();
    for v in post.into_iter().rev() {
        if visited[v] {
            continue;
        }
        let mut group = Vec::new();
        visit(v, &reverse, &mut visited, &mut group);
        group.sort_unstable();
        for &x in &group {
            owner[x] = groups.len();
        }
        groups.push(group);
    }
    let mut dependents = vec![Set::new(); groups.len()];
    let mut incoming = vec![0; groups.len()];
    for (v, next) in edges.iter().enumerate() {
        let g = owner[v];
        for &w in next {
            let h = owner[w];
            if g != h && dependents[g].insert(h) {
                incoming[h] += 1;
            }
        }
    }
    let mut ready: Set<_> = groups
        .iter()
        .enumerate()
        .filter(|(i, _)| incoming[*i] == 0)
        .map(|(i, g)| (g[0], i))
        .collect();
    let mut result = Vec::new();
    while let Some((_, g)) = ready.pop_first() {
        result.extend(groups[g].iter().map(|&v| names[v].clone()));
        for &h in &dependents[g] {
            incoming[h] -= 1;
            if incoming[h] == 0 {
                ready.insert((groups[h][0], h));
            }
        }
    }
    result
}
