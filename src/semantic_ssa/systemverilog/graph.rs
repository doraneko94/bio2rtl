//! Order assignments by their longest reachable path within one sampling interval.
use super::{Map, Result, Set, edge, identifier, reach};
use crate::edge_model::regions::{Edge, ReachRegion};

pub(super) struct Graph<'a> {
    pub folded: Option<super::folded::Guards>,
    pub region: &'a ReachRegion,
    pub token: String,
    pub active: String,
    pub entry: usize,
    pub pairs: Set<(usize, usize)>,
    pub incoming: Map<usize, Vec<String>>,
    pub blocks: Vec<usize>,
    pub edges: Vec<Edge>,
}
impl<'a> Graph<'a> {
    pub fn new(r: &'a ReachRegion) -> Result<Self> {
        let entry = if let Some(b) = r.start_sample {
            b
        } else {
            let mut roots = r.blocks.clone();
            for e in &r.edges {
                if !r.exit_samples.contains(&e.target) {
                    roots.remove(&e.target);
                }
            }
            if roots.len() != 1 {
                return Err(format!(
                    "{}: expected one entry root, found {:?}",
                    r.name,
                    roots.into_iter().collect::<Vec<_>>()
                ));
            }
            *roots.first().unwrap()
        };
        let mut internal = r.blocks.clone();
        internal.extend(r.start_sample);
        let (depths, changed) = r.depths(entry, &internal, false);
        if changed {
            return Err(format!("{}: internal reachability graph is cyclic", r.name));
        }
        let missing: Vec<_> = internal
            .iter()
            .filter(|b| !depths.contains_key(b))
            .copied()
            .collect();
        if !missing.is_empty() {
            return Err(format!("{}: cannot assign depth to {missing:?}", r.name));
        }
        let mut blocks: Vec<_> = internal.into_iter().collect();
        blocks.sort_by_key(|b| (depths[b], *b));
        let mut edges: Vec<_> = r.edges.iter().copied().collect();
        edges.sort_by_key(|e| (depths.get(&e.source).copied().unwrap_or(1_000_000_000), *e));
        let token = identifier(&r.name).to_ascii_lowercase();
        let mut incoming: Map<_, Vec<_>> = Map::new();
        let mut pairs = Set::new();
        for e in &r.edges {
            pairs.insert((e.source, e.target));
            incoming
                .entry(e.target)
                .or_default()
                .push(edge(&token, e.source, e.target));
        }
        Ok(Self {
            folded: None,
            region: r,
            active: format!("active_{token}"),
            token,
            entry,
            pairs,
            incoming,
            blocks,
            edges,
        })
    }
    pub(super) fn boundary_blocks(&self, depths: Option<&Map<usize, usize>>) -> Vec<usize> {
        let mut ordered = self.blocks.clone();
        if let Some(depths) = depths {
            ordered.sort_by_key(|b| (depths.get(b).copied().unwrap_or(1_000_000_000), *b));
        }
        ordered
    }
    pub fn edge_signal(&self, a: usize, b: usize) -> String {
        self.folded
            .as_ref()
            .map_or_else(|| edge(&self.token, a, b), |g| g.edge(a, b).to_owned())
    }
    pub fn source(&self, b: usize) -> String {
        if self.entry == b {
            self.active.clone()
        } else {
            reach(&self.token, b)
        }
    }
}

impl ReachRegion {
    /// The RTL emitter stops at sampling exits. The boundary proof also ranks edges
    /// returning to the starting sample to preserve the reference write priority.
    pub(super) fn depths(
        &self,
        entry: usize,
        internal: &Set<usize>,
        include_returns: bool,
    ) -> (Map<usize, usize>, bool) {
        let mut depths = Map::from([(entry, 0usize)]);
        let mut changed = true;
        for _ in 0..=internal.len() {
            changed = false;
            for e in &self.edges {
                if (!include_returns && self.exit_samples.contains(&e.target))
                    || !internal.contains(&e.target)
                {
                    continue;
                }
                if let Some(n) = depths.get(&e.source).copied()
                    && depths.get(&e.target).is_none_or(|&old| old < n + 1)
                {
                    depths.insert(e.target, n + 1);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        (depths, changed)
    }
}
