//! Branch and event conditions that dominate each requested block or directed edge.
use super::{Analysis, EdgeDominance, EdgeKind, Map, ReachRegion, Set};

pub(super) type Edge = (usize, usize);
#[derive(Clone, Copy)]
pub(super) struct Literal<'a> {
    pub block: usize,
    pub truth: bool,
    pub label: &'a str,
    pub residual: bool,
}
impl Literal<'_> {
    pub fn parts(&self) -> (&str, &str) {
        self.label.split_once(':').expect("classified predicate")
    }
}
#[derive(Default)]
pub(super) struct Facts<'a> {
    pub region: Option<&'a str>,
    pub events: Set<&'a str>,
    pub raw_events: Vec<(&'a str, &'static str)>,
    pub required: Vec<Literal<'a>>,
    pub residual: Vec<&'a str>,
}
pub(super) type Edges<'a> = Map<(&'a str, Edge), Facts<'a>>;
#[derive(Default)]
pub(super) struct Locations<'a> {
    pub blocks: Map<usize, Vec<Facts<'a>>>,
    pub edges: Edges<'a>,
}
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Target {
    Block(usize),
    Edge(Edge),
}

// All targets reached through a removed edge disappear. The edge itself also disappears,
// even though deleting an outgoing edge cannot make its own source unreachable.
fn impacted<'a>(
    dom: &'a mut EdgeDominance,
    by_block: &'a Map<usize, Vec<Target>>,
    edge_targets: &Set<Edge>,
    edge: Edge,
) -> impl Iterator<Item = Target> + 'a {
    dom.blocks(edge)
        .iter()
        .filter_map(|b| by_block.get(b))
        .flatten()
        .copied()
        .chain(edge_targets.contains(&edge).then_some(Target::Edge(edge)))
}

pub(super) fn locations<'a>(
    blocks: &Set<usize>,
    families: &Map<Edge, Vec<&str>>,
    regions: &'a [ReachRegion],
    events: &'a Analysis,
    literals: &'a Map<usize, [String; 2]>,
) -> Locations<'a> {
    let detectors = events.detectors();
    let mut result = Locations::default();
    for region in regions {
        let block_targets = blocks
            .intersection(&region.blocks)
            .copied()
            .map(Target::Block);
        let edge_targets = region
            .edges
            .iter()
            .map(|e| (e.source, e.target))
            .filter(|e| families.contains_key(e))
            .map(Target::Edge);
        let mut local: Map<_, _> = block_targets
            .chain(edge_targets)
            .map(|t| {
                (
                    t,
                    (
                        Facts {
                            region: Some(region.name.as_str()),
                            ..Facts::default()
                        },
                        Set::new(),
                    ),
                )
            })
            .collect();
        if local.is_empty() {
            continue;
        }
        let mut by_block: Map<_, Vec<_>> = Map::new();
        let mut edge_targets = Set::new();
        for &target in local.keys() {
            let block = match target {
                Target::Block(b) => b,
                Target::Edge(e) => {
                    edge_targets.insert(e);
                    e.0
                }
            };
            by_block.entry(block).or_default().push(target);
        }
        let mut dominance = EdgeDominance::new(region);
        for d in detectors.iter().filter(|d| d.region == region.name) {
            for target in impacted(&mut dominance, &by_block, &edge_targets, d.edge) {
                let (facts, covered) = local.get_mut(&target).unwrap();
                facts.events.insert(d.canonical);
                if matches!(target, Target::Edge(_)) {
                    facts.raw_events.push((d.raw, d.direction));
                }
                covered.extend(d.predicate_blocks.iter().copied());
            }
        }
        for (&block, labels) in literals {
            let branches: Vec<_> = dominance
                .outgoing
                .get(&block)
                .into_iter()
                .flatten()
                .filter(|e| e.kind != EdgeKind::Goto)
                .copied()
                .collect();
            if branches.len() < 2 {
                continue;
            }
            let mut necessary = Map::new();
            for e in branches {
                for target in impacted(
                    &mut dominance,
                    &by_block,
                    &edge_targets,
                    (e.source, e.target),
                ) {
                    let (count, truth) = necessary.entry(target).or_insert((0, false));
                    *count += 1;
                    *truth = e.kind == EdgeKind::True;
                }
            }
            for (target, (count, truth)) in necessary {
                if count == 1 {
                    let (facts, covered) = local.get_mut(&target).unwrap();
                    let label = labels[usize::from(truth)].as_str();
                    let residual = !covered.contains(&block);
                    facts.required.push(Literal {
                        block,
                        truth,
                        label,
                        residual,
                    });
                    if residual {
                        facts.residual.push(label);
                    }
                }
            }
        }
        for (target, (facts, _)) in local {
            match target {
                Target::Block(b) => result.blocks.entry(b).or_default().push(facts),
                Target::Edge(edge) => {
                    result.edges.insert((region.name.as_str(), edge), facts);
                }
            }
        }
    }
    result
}
