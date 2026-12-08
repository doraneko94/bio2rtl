//! Paths may traverse any number of unmarked edges before the next read.
//! A silent cycle can delay a future read only when a read is reachable from it.
use serde::Serialize;
use std::collections::VecDeque;

#[derive(Clone, Copy, Default)]
pub(crate) struct Edge {
    pub to: usize,
    pub read: bool,
}
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct Bounds {
    min_half_cycles: Option<usize>,
    max_finite_half_cycles: Option<usize>,
    arbitrarily_delayed_next_read: bool,
    can_remain_without_another_read_forever: bool,
}

/// Topologically propagate latest arrival times. Excluded nodes are outside
/// the requested subgraph. Remaining nodes certify a reachable silent cycle.
fn longest(graph: &[[Edge; 2]], included: &[bool], origins: &[usize]) -> (bool, Option<usize>) {
    let mut indegree = vec![0; graph.len()];
    for (edges, _) in graph.iter().zip(included).filter(|(_, inside)| **inside) {
        for e in edges {
            if !e.read && included[e.to] {
                indegree[e.to] += 1;
            }
        }
    }
    let mut ready: VecDeque<_> = (0..graph.len())
        .filter(|&i| included[i] && indegree[i] == 0)
        .collect();
    let mut distance = vec![None; graph.len()];
    for &s in origins {
        distance[s] = Some(0);
    }
    let mut visited = 0;
    let mut max = None;
    while let Some(s) = ready.pop_front() {
        visited += 1;
        let after = distance[s].expect("all included states are reachable") + 1;
        for e in graph[s] {
            if e.read {
                max = Some(max.unwrap_or(0).max(after));
            } else if included[e.to] {
                distance[e.to] = Some(distance[e.to].unwrap_or(0).max(after));
                indegree[e.to] -= 1;
                if indegree[e.to] == 0 {
                    ready.push_back(e.to);
                }
            }
        }
    }
    (visited != included.iter().filter(|v| **v).count(), max)
}
pub(crate) fn intervals(graph: &[[Edge; 2]], origins: &[usize]) -> Bounds {
    let mut shortest = vec![usize::MAX; graph.len()];
    let mut incoming = vec![Vec::new(); graph.len()];
    let mut todo = VecDeque::new();
    for &s in origins {
        if shortest[s] != 0 {
            shortest[s] = 0;
            todo.push_back(s);
        }
    }
    let mut can_reach_read = vec![false; graph.len()];
    let mut from_read = VecDeque::new();
    let mut min = None;
    while let Some(s) = todo.pop_front() {
        for e in graph[s] {
            if e.read {
                min = Some(min.unwrap_or(usize::MAX).min(shortest[s] + 1));
                if !can_reach_read[s] {
                    can_reach_read[s] = true;
                    from_read.push_back(s);
                }
            } else {
                incoming[e.to].push(s);
                if shortest[e.to] == usize::MAX {
                    shortest[e.to] = shortest[s] + 1;
                    todo.push_back(e.to);
                }
            }
        }
    }
    while let Some(s) = from_read.pop_front() {
        for &parent in &incoming[s] {
            if !can_reach_read[parent] {
                can_reach_read[parent] = true;
                from_read.push_back(parent);
            }
        }
    }
    let reachable: Vec<_> = shortest.iter().map(|&n| n != usize::MAX).collect();
    let (may_stop, _) = longest(graph, &reachable, origins);
    let (can_delay, max) = longest(graph, &can_reach_read, origins);
    Bounds {
        min_half_cycles: min,
        max_finite_half_cycles: if can_delay { None } else { max },
        arbitrarily_delayed_next_read: can_delay,
        can_remain_without_another_read_forever: may_stop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn silent(to: usize) -> Edge {
        Edge { to, read: false }
    }
    fn read(to: usize) -> Edge {
        Edge { to, read: true }
    }
    #[test]
    fn distinguishes_stopping_from_delaying_a_later_read() {
        let g = [
            [silent(1), silent(2)],
            [read(0), silent(3)],
            [silent(2); 2],
            [read(0); 2],
        ];
        assert_eq!(
            intervals(&g, &[0]),
            Bounds {
                min_half_cycles: Some(2),
                max_finite_half_cycles: Some(3),
                arbitrarily_delayed_next_read: false,
                can_remain_without_another_read_forever: true
            }
        );
        let mut retry = g;
        retry[2][1] = read(0);
        let b = intervals(&retry, &[0]);
        assert!(b.arbitrarily_delayed_next_read && b.can_remain_without_another_read_forever);
        assert_eq!(b.max_finite_half_cycles, None);
        assert_eq!(intervals(&g, &[2]).min_half_cycles, None);
    }
}
