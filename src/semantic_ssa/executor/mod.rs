//! Symbolically execute the reachable paths of one GPIO event or startup interval.
pub(super) mod constraints;
pub(super) mod expression;
mod report;
use super::event_classes::labels::Labels;
use super::{Id, Map, Model, Node, OpKind, Report, Result, Set, polling};
use crate::edge_model::{
    DefinitionWrites,
    regions::{Edge, EdgeKind, ReachRegion},
};
use constraints::{Constraints, Predicate};
use expression::{Resolver, Symbol};
use serde::Deserialize;

#[derive(Deserialize)]
struct Event {
    event_id: String,
    detector_blocks: Set<usize>,
    success_targets: Set<usize>,
}
#[derive(Deserialize)]
pub(super) struct Input {
    pub(super) output: Option<std::path::PathBuf>,
    pub(super) definitions: Map<String, String>,
    events: Vec<Event>,
    transparent_samples: Set<usize>,
    effects: Map<usize, Vec<(String, String)>>,
    root_region: Option<String>,
    #[serde(default = "default_limit")]
    max_states: usize,
}
impl Input {
    pub(super) fn production(
        events: &[super::events::CanonicalEvent],
        transparent_samples: Set<usize>,
        effects: Map<usize, Vec<(String, String)>>,
    ) -> Self {
        Self {
            output: None,
            definitions: Map::new(),
            events: events
                .iter()
                .map(|e| Event {
                    event_id: e.event_id.clone(),
                    detector_blocks: e.detector_blocks.clone(),
                    success_targets: e.success_targets.clone(),
                })
                .collect(),
            transparent_samples,
            effects,
            root_region: None,
            max_states: default_limit(),
        }
    }
}

fn default_limit() -> usize {
    200000
}

#[derive(Clone, Default)]
struct State {
    region: usize,
    block: usize,
    preds: Map<usize, usize>,
    env: Map<String, Symbol>,
    constraints: Constraints,
    edges: Vec<(usize, usize)>,
}
type Outcome = Vec<(String, Symbol)>;
#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct Output {
    physical: Outcome,
    semantic: Outcome,
    effects: Vec<(String, String)>,
}
struct Transition {
    events: Vec<String>,
    predicates: Vec<(String, bool)>,
    output: Output,
    terminal: bool,
}
#[derive(Default)]
struct Counts {
    explored: usize,
    constants: usize,
    contradictions: usize,
    unresolved: Map<usize, usize>,
}

struct Context<'a> {
    model: &'a Model,
    resolver: Resolver<'a>,
    events: Labels<'a>,
    registers: &'a Set<String>,
    input: &'a Input,
    transitions: Vec<Transition>,
    counts: Counts,
}
impl Context<'_> {
    fn complete(&mut self, s: State, terminal: bool) {
        let edge_set = s.edges.iter().copied().collect();
        let (events, phase) = self.events.classify(&s.edges);
        let mut events: Vec<String> = events.into_iter().chain(phase).map(str::to_owned).collect();
        events.sort();
        let physical = self
            .registers
            .iter()
            .map(|r| {
                (
                    r.clone(),
                    s.env
                        .get(r)
                        .cloned()
                        .unwrap_or_else(|| Symbol::State(r.clone())),
                )
            })
            .collect();
        let semantic = self.resolver.semantic_outcome(&s.preds, &edge_set);
        let mut effects = Vec::new();
        let mut last = None;
        for &(a, b) in &s.edges {
            for block in [a, b] {
                if last != Some(block)
                    && let Some(items) = self.input.effects.get(&block)
                {
                    effects.extend_from_slice(items)
                }
                last = Some(block);
            }
        }
        self.transitions.push(Transition {
            events,
            predicates: s.constraints.trace,
            output: Output {
                physical,
                semantic,
                effects,
            },
            terminal,
        });
    }
}

pub(super) fn run(
    model: &Model,
    regions: &[ReachRegion],
    definitions: &DefinitionWrites,
    registers: &Set<String>,
    input: &Input,
    polling: &Report,
) -> Result<Report> {
    let index: Map<_, _> = regions
        .iter()
        .enumerate()
        .map(|(i, r)| (r.name.as_str(), i))
        .collect();
    let root = polling::primary_region(regions, input.root_region.as_deref())?
        .or_else(|| index.get("ENTRY").map(|&i| &regions[i]))
        .ok_or("missing ENTRY sampling region")?;
    let root_start = if let Some(b) = root.start_sample {
        b
    } else {
        let mut sources = root.blocks.clone();
        for e in &root.edges {
            sources.remove(&e.target);
        }
        if sources.len() != 1 {
            return Err(format!(
                "startup-only semantic region requires one reach source, got {:?}",
                sources.into_iter().collect::<Vec<_>>()
            ));
        }
        *sources.first().unwrap()
    };
    let mut ctx = Context {
        model,
        resolver: Resolver::new(model, registers),
        events: Labels::new(
            model,
            root,
            input
                .events
                .iter()
                .map(|e| (e.event_id.as_str(), &e.detector_blocks, &e.success_targets)),
            Some(polling),
        ),
        registers,
        input,
        transitions: Vec::new(),
        counts: Counts::default(),
    };
    let writes: Map<_, Vec<_>> = definitions
        .iter()
        .map(|(b, v)| {
            (
                *b,
                v.iter()
                    .map(|(f, e)| (f.clone(), Symbol::physical(e)))
                    .collect(),
            )
        })
        .collect();
    let outgoing: Vec<Map<usize, Vec<Edge>>> = regions
        .iter()
        .map(|r| {
            let mut by_block: Map<_, Vec<_>> = Map::new();
            for &e in &r.edges {
                by_block.entry(e.source).or_default().push(e)
            }
            by_block
        })
        .collect();
    let mut work = vec![State {
        region: index[root.name.as_str()],
        block: root_start,
        ..State::default()
    }];
    while let Some(mut s) = work.pop() {
        if ctx.counts.explored >= input.max_states {
            return Err("feasible symbolic executor state limit reached".into());
        }
        ctx.counts.explored += 1;
        if let Some(items) = writes.get(&s.block) {
            for (family, source) in items {
                s.env
                    .insert(family.clone(), ctx.resolver.stored_value(source, &s.preds));
            }
        }
        let region = &regions[s.region];
        let Some(edges) = outgoing[s.region].get(&s.block) else {
            if region.terminal_blocks.contains(&s.block) {
                ctx.complete(s, true)
            }
            continue;
        };
        let predicate = model
            .branch_conditions
            .get(&s.block)
            .filter(|_| edges.len() >= 2)
            .map(|c| {
                let p = Predicate::new(
                    c.operation,
                    ctx.resolver.value(c.lhs, &s.preds, true).folded(),
                    ctx.resolver.value(c.rhs, &s.preds, true).folded(),
                );
                if p.key.contains("UNRESOLVED_VALUE_MUX") {
                    *ctx.counts.unresolved.entry(s.block).or_default() += 1
                }
                p
            });
        for e in edges {
            let mut next = s.clone();
            if let Some(p) = &predicate
                && e.kind != EdgeKind::Goto
            {
                let truth = e.kind == EdgeKind::True;
                if let Some(level) = p.known() {
                    if truth != level {
                        ctx.counts.constants += 1;
                        continue;
                    }
                } else if !next.constraints.assume(p, truth) {
                    ctx.counts.contradictions += 1;
                    continue;
                }
            }
            next.preds.insert(e.target, e.source);
            next.edges.push((e.source, e.target));
            next.block = e.target;
            if root.start_sample == Some(e.target) {
                ctx.complete(next, false)
            } else if input.transparent_samples.contains(&e.target) {
                next.region = *index
                    .get(format!("SAMPLE_BB{:03}", e.target).as_str())
                    .ok_or("transparent barrier has no sampling region")?;
                work.push(next)
            } else if region.exit_samples.contains(&e.target) {
                ctx.complete(next, false)
            } else {
                work.push(next)
            }
        }
    }
    Ok(report::finish(ctx))
}

#[cfg(test)]
mod tests;
