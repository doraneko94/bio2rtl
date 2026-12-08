//! Report Boolean contradictions before checking numeric bounds in first-use order.
use super::{Map, Sequence, Set};
use crate::semantic_ssa::executor::{
    constraints::{Bounds, Predicate},
    expression::Symbol,
};
use indexmap::{IndexMap, IndexSet};
use num_bigint::BigInt;

#[derive(Default)]
pub(super) struct Analyzer {
    atoms: Map<(usize, bool), (Symbol, &'static str, BigInt)>,
}

impl Analyzer {
    pub fn register(&mut self, id: usize, predicate: &Predicate) {
        for truth in [false, true] {
            if let Some((x, op, n)) = predicate.integer_bound(truth) {
                self.atoms.insert((id, truth), (x.clone(), op, n.clone()));
            }
        }
    }
    pub fn contradiction(&self, seq: &Sequence, keys: &IndexSet<String>) -> Vec<String> {
        let mut levels = Map::new();
        let mut bad = Set::new();
        for &(p, v) in seq {
            if levels.insert(p, v).is_some_and(|old| old != v) {
                bad.insert(keys[p].clone());
            }
        }
        if !bad.is_empty() {
            return bad.into_iter().collect();
        }
        let mut values: IndexMap<&Symbol, Bounds> = IndexMap::new();
        for label in seq {
            if let Some((x, op, c)) = self.atoms.get(label)
                && let Some(reason) = values.entry(x).or_default().require(op, c)
            {
                return vec![format!("{}: {reason}", x.repr())];
            }
        }
        for (x, b) in values {
            if let Some(reason) = b.conflict() {
                return vec![format!("{}: {reason}", x.repr())];
            }
        }
        Vec::new()
    }
}
