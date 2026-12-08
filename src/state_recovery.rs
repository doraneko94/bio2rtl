//! Classify PHIs at natural-loop headers and group persistent state by its original storage.
use crate::lower::{IrBlock, IrOp, OpKind};
use crate::ssa::SsaProgram;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct BackEdge {
    pub source: usize,
    pub target: usize,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PhiKind {
    State,
    Mux,
}

#[derive(Debug, Serialize)]
pub struct ClassifiedPhi {
    pub block_id: usize,
    pub block_start: u64,
    pub destination: String,
    pub incoming: BTreeMap<usize, String>,
    pub backedge_predecessors: Vec<usize>,
    pub kind: PhiKind,
}

#[derive(Debug, Serialize)]
pub struct Family {
    pub base_name: String,
    pub source_kind: crate::ssa::Namespace,
    /// Indices into phi_nodes, in block-ID then destination order.
    pub members: Vec<usize>,
    pub header_blocks: BTreeSet<usize>,
    pub initial_values: BTreeSet<String>,
    pub feedback_values: BTreeSet<String>,
}

#[derive(Debug, Serialize)]
pub struct Recovery {
    pub back_edges: Vec<BackEdge>,
    pub phi_nodes: Vec<ClassifiedPhi>,
    pub families: Vec<Family>,
}

fn incoming(op: &IrOp, block: &IrBlock) -> Result<BTreeMap<usize, String>, String> {
    let mut values = BTreeMap::new();
    for arg in &op.args {
        let edge = arg.split_once('=').and_then(|(pred, value)| {
            Some((pred.strip_prefix("BB")?.parse::<usize>().ok()?, value))
        });
        let (pred, value) = edge
            .filter(|(_, value)| !value.is_empty())
            .ok_or_else(|| format!("BB{} has invalid PHI input {arg}", block.id))?;
        if values.insert(pred, value.to_owned()).is_some() {
            return Err(format!(
                "BB{} has duplicate PHI predecessor BB{pred}",
                block.id
            ));
        }
    }
    if !values
        .keys()
        .copied()
        .eq(block.predecessors.iter().copied().collect::<BTreeSet<_>>())
    {
        return Err(format!(
            "BB{} PHI inputs disagree with CFG predecessors",
            block.id
        ));
    }
    Ok(values)
}

fn back_edges(ssa: &SsaProgram, blocks: &[IrBlock]) -> Result<Vec<BackEdge>, String> {
    // Optimization preserves edges. Reuse the SSA dominator tree: a successor
    // on the source's chain of dominators closes a natural loop.
    let mut by_id: Vec<_> = blocks.iter().collect();
    by_id.sort_by_key(|b| b.id);
    let mut back_edges = Vec::new();
    for block in by_id {
        let mut ancestors = BTreeSet::new();
        let mut next = Some(block.id);
        while let Some(id) = next {
            if !ancestors.insert(id) {
                return Err(format!("cycle in dominator tree at BB{id}"));
            }
            next = *ssa
                .immediate_dominators
                .get(&id)
                .ok_or_else(|| format!("missing dominator information for BB{id}"))?;
        }
        for &target in &block.successors {
            if ancestors.contains(&target) {
                back_edges.push(BackEdge {
                    source: block.id,
                    target,
                });
            }
        }
    }

    Ok(back_edges)
}

fn group_states(phi_nodes: &[ClassifiedPhi]) -> Result<Vec<Family>, String> {
    // Keep first-encounter order for downstream passes that iterate over families.
    let mut families = Vec::<Family>::new();
    let mut family_indices = BTreeMap::<String, usize>::new();
    for (index, phi) in phi_nodes
        .iter()
        .enumerate()
        .filter(|(_, phi)| phi.kind == PhiKind::State)
    {
        let (base, source_kind) = crate::ssa_opt::versioned_base(&phi.destination)
            .ok_or_else(|| format!("unknown state PHI destination {}", phi.destination))?;
        let family_index = *family_indices.entry(base.to_owned()).or_insert_with(|| {
            let index = families.len();
            families.push(Family {
                base_name: base.to_owned(),
                source_kind,
                members: Vec::new(),
                header_blocks: BTreeSet::new(),
                initial_values: BTreeSet::new(),
                feedback_values: BTreeSet::new(),
            });
            index
        });
        let family = &mut families[family_index];
        family.members.push(index);
        family.header_blocks.insert(phi.block_id);
        for (&pred, value) in &phi.incoming {
            if phi.backedge_predecessors.binary_search(&pred).is_ok() {
                family.feedback_values.insert(value.clone());
            } else {
                family.initial_values.insert(value.clone());
            }
        }
    }
    for family in &mut families {
        family.members.sort_by_key(|&index| {
            let phi = &phi_nodes[index];
            (phi.block_id, &phi.destination)
        });
    }
    Ok(families)
}

pub fn recover(ssa: &SsaProgram, blocks: &[IrBlock]) -> Result<Recovery, String> {
    let back_edges = back_edges(ssa, blocks)?;
    let mut feedback: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for edge in &back_edges {
        feedback.entry(edge.target).or_default().insert(edge.source);
    }
    let mut phi_nodes = Vec::new();
    for block in blocks {
        for op in block.ops.iter().filter(|op| op.kind == OpKind::Phi) {
            let destination = op
                .dst
                .as_ref()
                .ok_or_else(|| format!("BB{} PHI has no destination", block.id))?;
            let incoming = incoming(op, block)?;
            let back_preds = feedback.get(&block.id);
            let backedge_predecessors: Vec<_> = incoming
                .keys()
                .copied()
                .filter(|pred| back_preds.is_some_and(|set| set.contains(pred)))
                .collect();
            let kind = if backedge_predecessors.is_empty() {
                PhiKind::Mux
            } else {
                PhiKind::State
            };
            phi_nodes.push(ClassifiedPhi {
                block_id: block.id,
                block_start: block.start,
                destination: destination.clone(),
                incoming,
                backedge_predecessors,
                kind,
            });
        }
    }
    let families = group_states(&phi_nodes)?;
    Ok(Recovery {
        back_edges,
        phi_nodes,
        families,
    })
}
