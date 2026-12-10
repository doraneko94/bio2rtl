//! Dominance information shared by the two SSA passes. Inlined blocks can have
//! sparse IDs. Edges here use indices into the block slice, never BIO addresses.
use crate::lower::IrBlock;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Dominance {
    pub entry: usize,
    pub successors: Vec<Vec<usize>>,
    pub children: Vec<Vec<usize>>,
    pub frontier: Vec<BTreeSet<usize>>,
    pub parent: Vec<Option<usize>>,
}

impl Dominance {
    pub fn compute(blocks: &[IrBlock]) -> Result<Self, String> {
        let indices: BTreeMap<_, _> = blocks.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
        let (_, &entry) = indices.first_key_value().ok_or("no blocks for SSA")?;
        if indices.len() != blocks.len() {
            return Err("duplicate block ID in SSA input".into());
        }
        let index_of = |id: &usize| {
            indices
                .get(id)
                .copied()
                .ok_or_else(|| format!("missing SSA block BB{id}"))
        };
        let mut successors = Vec::new();
        let mut predecessors = vec![BTreeSet::new(); blocks.len()];
        for (i, b) in blocks.iter().enumerate() {
            let edges = b
                .successors
                .iter()
                .map(index_of)
                .collect::<Result<Vec<_>, _>>()?;
            for &j in &edges {
                predecessors[j].insert(i);
            }
            successors.push(edges);
        }
        for (i, b) in blocks.iter().enumerate() {
            let incoming = b
                .predecessors
                .iter()
                .map(index_of)
                .collect::<Result<BTreeSet<_>, _>>()?;
            if incoming != predecessors[i] {
                return Err(format!("inconsistent predecessors at BB{}", b.id));
            }
        }
        let mut reachable = BTreeSet::new();
        let mut work = vec![entry];
        while let Some(i) = work.pop() {
            if reachable.insert(i) {
                work.extend(&successors[i]);
            }
        }
        if let Some(i) = (0..blocks.len()).find(|i| !reachable.contains(i)) {
            return Err(format!("unreachable SSA block BB{}", blocks[i].id));
        }

        // dom(b) = {b} union the intersection of its predecessors' sets.
        let mut dom = vec![reachable; blocks.len()];
        dom[entry] = BTreeSet::from([entry]);
        loop {
            let mut changed = false;
            for &b in indices.values().filter(|&&i| i != entry) {
                let mut preds = predecessors[b].iter();
                let Some(&first) = preds.next() else {
                    return Err("missing predecessor in reachable CFG".into());
                };
                let mut intersection = dom[first].clone();
                for &pred in preds {
                    intersection.retain(|id| dom[pred].contains(id));
                }
                intersection.insert(b);
                if intersection != dom[b] {
                    dom[b] = intersection;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let mut parent = vec![None; blocks.len()];
        let mut children = vec![Vec::new(); blocks.len()];
        for &i in indices.values().filter(|&&i| i != entry) {
            let idom = dom[i]
                .iter()
                .copied()
                .filter(|&d| d != i)
                .max_by_key(|&d| dom[d].len())
                .ok_or("missing immediate dominator")?;
            parent[i] = Some(idom);
            children[idom].push(i); // indices.values() visits children in block-ID order
        }
        let mut frontier = vec![BTreeSet::new(); blocks.len()];
        for (i, preds) in predecessors
            .iter()
            .enumerate()
            .filter(|(_, preds)| preds.len() >= 2)
        {
            for &p in preds {
                let mut runner = Some(p);
                while runner != parent[i] {
                    let Some(r) = runner else {
                        return Err("broken immediate-dominator chain".into());
                    };
                    frontier[r].insert(i);
                    runner = parent[r];
                }
            }
        }
        Ok(Self {
            entry,
            successors,
            children,
            frontier,
            parent,
        })
    }
}
