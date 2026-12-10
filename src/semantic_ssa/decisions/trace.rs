//! Replay the source-block assignments preceding each branch on one concrete path.
use super::{Id, Map, Model, Set};
use crate::{
    edge_model::{
        DefinitionWrites,
        regions::{Edge, EdgeKind},
    },
    event_relation::quoted_name,
    semantic_ssa::executor::{
        constraints::Predicate,
        expression::{Resolver, Symbol, node_repr},
    },
};
use indexmap::IndexSet;
pub(super) type Sequence = Vec<(usize, bool)>;
pub(super) type Env = Map<String, Symbol>;
pub(super) struct Branches<'a> {
    model: &'a Model,
    defs: &'a DefinitionWrites,
    pub resolver: Resolver<'a>,
    pub keys: IndexSet<String>,
    pub bounds: Option<super::feasibility::Analyzer>,
    sources: Map<usize, String>,
}
impl<'a> Branches<'a> {
    pub fn new(
        model: &'a Model,
        defs: &'a DefinitionWrites,
        regs: &Set<String>,
        want_core: bool,
    ) -> Self {
        Self {
            model,
            defs,
            resolver: Resolver::new(model, regs),
            keys: IndexSet::new(),
            bounds: want_core.then(Default::default),
            sources: Map::new(),
        }
    }
    pub fn trace(
        &mut self,
        nodes: &[usize],
        edges: &[Edge],
        preds: &Map<usize, usize>,
        mut env: Env,
    ) -> (Sequence, Env) {
        let mut trace = Vec::new();
        let mut seen = Map::new();
        let by_source: Map<_, _> = edges.iter().map(|e| (e.source, e)).collect();
        for &b in nodes {
            if let Some(writes) = self.defs.get(&b) {
                for (r, e) in writes {
                    let v = Symbol::physical_with_env(e, Some(&env));
                    env.insert(r.clone(), v);
                }
            }
            let Some(e) = by_source.get(&b).filter(|e| e.kind != EdgeKind::Goto) else {
                continue;
            };
            let Some(c) = self.model.branch_conditions.get(&b) else {
                continue;
            };
            let mut value = |id: Id| {
                self.resolver
                    .value_with_env(id, preds, false, Some(&env))
                    .folded()
            };
            let p = Predicate::new(c.operation, value(c.lhs), value(c.rhs));
            let truth = e.kind == EdgeKind::True;
            let id = if let Some(known) = p.known() {
                if known == truth {
                    continue;
                }
                let src = self.sources.entry(b).or_insert_with(|| {
                    quoted_name(&format!(
                        "SemanticCondition(operation='{}', lhs={}, rhs={})",
                        c.operation,
                        node_repr(self.model, c.lhs),
                        node_repr(self.model, c.rhs)
                    ))
                });
                let (level, reason) = if truth {
                    ("TRUE", "RESOLVED_FALSE_TAKES_TRUE")
                } else {
                    ("FALSE", "RESOLVED_TRUE_TAKES_FALSE")
                };
                self.keys.insert_full(format!(
                    "('NORMALIZATION_RESIDUAL', 'BB{b:03}', 'EDGE_{b}_{}_{level}', '{reason}', {src})",
                    e.target
                )).0
            } else if let Some(id) = self.keys.get_index_of(&p.key) {
                id
            } else {
                if let Some(bounds) = &mut self.bounds {
                    bounds.register(self.keys.len(), &p);
                }
                self.keys.insert_full(p.key).0
            };
            if seen.insert(id, truth) != Some(truth) {
                trace.push((id, truth));
            }
        }
        (trace, env)
    }
}
