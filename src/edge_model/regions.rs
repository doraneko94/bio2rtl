//! Partition control flow between GPIO samples and collect reachable directed edges.
mod console;
mod paths;
pub(crate) use paths::EdgeDominance;
mod temporal;
pub(crate) fn path_label(nodes: &[usize]) -> String {
    nodes
        .iter()
        .map(|b| format!("BB{b:03}"))
        .collect::<Vec<_>>()
        .join("->")
}
use super::{BTreeMap as Map, BTreeSet as Set, Fsm, Serialize};
#[derive(serde::Deserialize)]
pub(super) struct Boundaries {
    samples: Set<usize>,
    actions: Set<usize>,
}
#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub(crate) enum EdgeKind {
    False,
    Goto,
    True,
}
#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq, Serialize, serde::Deserialize)]
pub(crate) struct Edge {
    pub source: usize,
    pub target: usize,
    pub kind: EdgeKind,
}
#[derive(Default, Serialize)]
struct Region {
    name: String,
    start_block: Option<usize>,
    internal_blocks: Set<usize>,
    exit_sample_blocks: Set<usize>,
    gpio_action_blocks: Set<usize>,
    branch_blocks: Set<usize>,
    terminal_blocks: Set<usize>,
    internal_cycle_blocks: Set<usize>,
    quiescent_terminal_cycle_blocks: Set<usize>,
}
#[derive(Serialize)]
struct Microstates {
    regions: Vec<Region>,
    sample_blocks: Set<usize>,
    covered_blocks: Set<usize>,
    uncovered_blocks: Set<usize>,
    regions_with_internal_cycles: usize,
    total_gpio_action_blocks: Set<usize>,
}
#[derive(Serialize, serde::Deserialize)]
pub(crate) struct ReachRegion {
    pub name: String,
    pub start_sample: Option<usize>,
    pub blocks: Set<usize>,
    pub edges: Set<Edge>,
    pub exit_samples: Set<usize>,
    pub terminal_blocks: Set<usize>,
}
#[derive(Serialize)]
struct Reach {
    regions: Vec<ReachRegion>,
    total_blocks: usize,
    total_edges: usize,
    max_region_blocks: usize,
    max_region_edges: usize,
}
#[derive(Serialize)]
pub(super) struct Regions {
    microstates: Microstates,
    reach: Reach,
}
type Graph = Map<usize, Vec<Edge>>;
fn partition(
    graph: &Graph,
    samples: &Set<usize>,
    actions: &Set<usize>,
    start: Option<usize>,
    seeds: &[usize],
) -> Region {
    let name = start.map_or_else(|| "ENTRY".into(), |b| format!("SAMPLE_BB{b:03}"));
    let mut region = Region {
        name,
        start_block: start,
        ..Region::default()
    };
    let mut stack = seeds.iter().map(|&b| (b, Vec::new())).collect::<Vec<_>>();
    let mut expanded = Set::new();
    while let Some((b, path)) = stack.pop() {
        if samples.contains(&b) {
            region.exit_sample_blocks.insert(b);
            continue;
        }
        if let Some(i) = path.iter().position(|&v| v == b) {
            let cycle: Set<usize> = path[i..].iter().copied().collect();
            if cycle.is_disjoint(actions)
                && cycle
                    .iter()
                    .all(|c| graph[c].iter().all(|e| cycle.contains(&e.target)))
            {
                region.terminal_blocks.extend(&cycle);
                region.internal_blocks.extend(&cycle);
                region.quiescent_terminal_cycle_blocks.extend(cycle);
            } else {
                region.internal_cycle_blocks.extend(cycle);
            }
            continue;
        }
        region.internal_blocks.insert(b);
        if actions.contains(&b) {
            region.gpio_action_blocks.insert(b);
        }
        let out = graph.get(&b).map_or(&[][..], Vec::as_slice);
        if out.len() > 1 {
            region.branch_blocks.insert(b);
        }
        if out.is_empty() {
            region.terminal_blocks.insert(b);
            continue;
        }
        if expanded.insert(b) {
            let mut path = path;
            path.push(b);
            stack.extend(out.iter().map(|e| (e.target, path.clone())));
        }
    }
    region
}
fn reach(graph: &Graph, samples: &Set<usize>, region: &Region, seeds: &[usize]) -> ReachRegion {
    let mut work = seeds.to_vec();
    let mut blocks = Set::new();
    let mut exits = Set::new();
    let mut edges = region
        .start_block
        .and_then(|b| graph.get(&b))
        .into_iter()
        .flatten()
        .copied()
        .collect::<Set<_>>();
    while let Some(b) = work.pop() {
        if samples.contains(&b) {
            exits.insert(b);
            continue;
        }
        if !blocks.insert(b) || region.terminal_blocks.contains(&b) {
            continue;
        }
        if let Some(out) = graph.get(&b) {
            edges.extend(out);
            work.extend(out.iter().map(|e| e.target));
        }
    }
    let terminal_blocks = region
        .terminal_blocks
        .intersection(&blocks)
        .copied()
        .collect();
    ReachRegion {
        name: region.name.clone(),
        start_sample: region.start_block,
        blocks,
        edges,
        exit_samples: exits,
        terminal_blocks,
    }
}
pub(super) fn build(fsm: &Fsm, boundaries: Boundaries) -> Regions {
    let mut graph = Map::new();
    for state in &fsm.states {
        let source = state.state_id;
        let edge = |target, kind| Edge {
            source,
            target,
            kind,
        };
        let t = &state.transition;
        let out = match (t.true_target, t.false_target) {
            (Some(a), Some(b)) if a != b => vec![edge(a, EdgeKind::True), edge(b, EdgeKind::False)],
            (Some(b), _) | (_, Some(b)) => vec![edge(b, EdgeKind::Goto)],
            _ => Vec::new(),
        };
        graph.insert(source, out);
    }
    let Boundaries { samples, actions } = boundaries;
    let mut regions = Vec::new();
    let mut reached = Vec::new();
    let mut covered_blocks = Set::new();
    let mut total_gpio_action_blocks = Set::new();
    for start in std::iter::once(None).chain(samples.iter().copied().map(Some)) {
        let seeds = match start {
            None => vec![fsm.entry_state],
            Some(b) => graph
                .get(&b)
                .into_iter()
                .flatten()
                .map(|e| e.target)
                .collect(),
        };
        let region = partition(&graph, &samples, &actions, start, &seeds);
        reached.push(reach(&graph, &samples, &region, &seeds));
        covered_blocks.extend(start);
        covered_blocks.extend(&region.internal_blocks);
        covered_blocks.extend(&region.exit_sample_blocks);
        total_gpio_action_blocks.extend(&region.gpio_action_blocks);
        regions.push(region);
    }
    let uncovered_blocks = graph
        .keys()
        .filter(|b| !covered_blocks.contains(b))
        .copied()
        .collect();
    let regions_with_internal_cycles = regions
        .iter()
        .filter(|r| !r.internal_cycle_blocks.is_empty())
        .count();
    let reach = Reach {
        total_blocks: reached.iter().map(|r| r.blocks.len()).sum(),
        total_edges: reached.iter().map(|r| r.edges.len()).sum(),
        max_region_blocks: reached.iter().map(|r| r.blocks.len()).max().unwrap_or(0),
        max_region_edges: reached.iter().map(|r| r.edges.len()).max().unwrap_or(0),
        regions: reached,
    };
    Regions {
        microstates: Microstates {
            regions,
            sample_blocks: samples,
            covered_blocks,
            uncovered_blocks,
            regions_with_internal_cycles,
            total_gpio_action_blocks,
        },
        reach,
    }
}

impl Regions {
    pub(super) fn reach_size(&self) -> (usize, usize) {
        (self.reach.total_blocks, self.reach.total_edges)
    }
    pub(super) fn reachable(&self) -> &[ReachRegion] {
        &self.reach.regions
    }
    pub(super) fn samples(&self) -> &Set<usize> {
        &self.microstates.sample_blocks
    }
}

impl Boundaries {
    pub(super) fn from_blocks(boundaries: &[crate::semantic_boundary::Boundary]) -> Self {
        Self {
            samples: boundaries
                .iter()
                .filter(|b| b.reads_external_input)
                .map(|b| b.block_id)
                .collect(),
            actions: boundaries
                .iter()
                .filter(|b| !b.output_kinds.is_empty())
                .map(|b| b.block_id)
                .collect(),
        }
    }
}
impl Regions {
    pub(super) fn validate(&self) -> Result<(), String> {
        if !self.microstates.uncovered_blocks.is_empty() {
            return Err("semantic microstate partition does not cover the complete CFG".into());
        }
        if self.microstates.regions_with_internal_cycles != 0 {
            return Err("semantic region contains an unsampled internal temporal cycle".into());
        }
        Ok(())
    }
}
