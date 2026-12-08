//! Identify minimal GPIO edge detectors and coalesce alternate spellings of one hardware event.
mod detect;
mod report;
use super::{Condition, Map, Model, Node, OpKind, Set, polling::Test};
use crate::{
    edge_model::{
        Expr, Write,
        physical::Physical,
        regions::{Edge, EdgeKind, ReachRegion},
    },
    lower::IrBlock,
};
use indexmap::IndexMap;
use num_bigint::BigInt;
use serde::Serialize;
use serde_json::{Number, Value, json};

#[derive(Serialize)]
struct Latch {
    family: String,
    width: Number,
    sample_block: Option<usize>,
    gpio_value: Option<String>,
    #[serde(serialize_with = "crate::integer::json_number")]
    bit: BigInt,
    matching_writes: usize,
    total_effective_writes: usize,
}
#[derive(Serialize)]
struct Candidate {
    event_id: String,
    region: String,
    sample_block: Option<usize>,
    family: String,
    #[serde(serialize_with = "crate::integer::json_number")]
    gpio_bit: BigInt,
    edge: &'static str,
    current_level: u8,
    previous_level: u8,
    detector_block: usize,
    success_target: usize,
    path_blocks: Vec<usize>,
    qualifiers: Vec<String>,
    matching_paths: usize,
}
#[derive(Serialize)]
pub(crate) struct CanonicalEvent {
    pub event_id: String,
    pub region: String,
    pub latch: String,
    #[serde(serialize_with = "crate::integer::json_number")]
    pub gpio_bit: BigInt,
    pub edge: &'static str,
    pub qualifiers: Vec<String>,
    pub(crate) source_candidates: Vec<String>,
    pub detector_blocks: Set<usize>,
    pub success_targets: Set<usize>,
}
#[derive(Serialize)]
struct Edges {
    sample_latches: Vec<Latch>,
    event_candidates: Vec<Candidate>,
    gpio_predicate_blocks: usize,
    gpio_level_signatures: Set<String>,
    candidate_events: usize,
    rise_events: usize,
    fall_events: usize,
    qualified_events: usize,
    regions_with_events: usize,
    physical_write_edges: usize,
    write_edges_in_event_regions: usize,
    notes: [&'static str; 3],
}

fn physical_bit(expr: &Expr) -> Option<(String, BigInt)> {
    fn operands(e: &Expr, op: OpKind) -> Option<(&Expr, &Expr)> {
        if let Expr::Op { operation, args } = e
            && *operation == op
            && let [a, b] = args.as_slice()
        {
            Some((a, b))
        } else {
            None
        }
    }
    fn constant(e: &Expr) -> Option<BigInt> {
        if let Expr::Const { value } = e {
            value.to_string().parse().ok()
        } else {
            None
        }
    }
    fn mask(e: &Expr) -> Option<(String, BigInt)> {
        let (a, b) = operands(e, OpKind::And)?;
        [(a, b), (b, a)].into_iter().find_map(|(g, m)| {
            let Expr::Gpio { gpio_value } = g else {
                return None;
            };
            let mask = constant(m)?;
            (mask > 0.into() && (&mask & (&mask - 1u8)) == 0.into())
                .then(|| (gpio_value.clone(), (mask.bits() - 1).into()))
        })
    }
    if let Some((a, b)) = operands(expr, OpKind::Shr)
        && let Some((name, bit)) = mask(a)
        && constant(b).as_ref() == Some(&bit)
    {
        return Some((name, bit));
    }
    let (a, b) = operands(expr, OpKind::And)?;
    for (s, k) in [(a, b), (b, a)] {
        if constant(k) == Some(1.into())
            && let Some((Expr::Gpio { gpio_value }, shift)) = operands(s, OpKind::Shr)
            && let Some(bit) = constant(shift)
        {
            return Some((gpio_value.clone(), bit));
        }
    }
    mask(expr)
}
fn latches(model: &Model, physical: &Physical, blocks: &[IrBlock], writes: &[Write]) -> Vec<Latch> {
    let gpio_blocks: Map<_, _> = blocks
        .iter()
        .flat_map(|b| {
            b.ops
                .iter()
                .filter(|op| op.kind == OpKind::GpioRead)
                .filter_map(move |op| Some((op.dst.as_deref()?, b.id)))
        })
        .collect();
    let mut latches = IndexMap::new();
    for f in physical
        .families
        .iter()
        .filter(|f| f.structural_role == "GPIO_SAMPLE_LATCH")
    {
        let mut hits: IndexMap<_, usize> = IndexMap::new();
        for w in writes.iter().filter(|w| w.family == f.family) {
            if let Some(hit) = w.expression.as_ref().and_then(physical_bit) {
                *hits.entry(hit).or_default() += 1
            }
        }
        // On equal counts Counter.most_common selects the first observed input.
        if let Some(((gpio, bit), n)) = hits.into_iter().rev().max_by_key(|(_, n)| *n) {
            latches.insert(
                f.family.clone(),
                Latch {
                    family: f.family.clone(),
                    width: f.width.clone(),
                    sample_block: gpio_blocks.get(gpio.as_str()).copied(),
                    gpio_value: Some(gpio),
                    bit,
                    matching_writes: n,
                    total_effective_writes: f.effective_writes,
                },
            );
        }
    }
    for (name, d) in model
        .semantic_state_definitions
        .iter()
        .collect::<Map<_, _>>()
    {
        let mut hits: Map<_, usize> = Map::new();
        let mut pending = Vec::new();
        for &(_, i) in &d.incoming {
            if let Some(hit) = model.gpio_bit(i) {
                *hits.entry(hit).or_default() += 1
            }
            pending.push(i);
        }
        if hits.len() != 1 {
            continue;
        }
        let mut seen = Set::new();
        while let Some(i) = pending.pop() {
            if !seen.insert(i) {
                continue;
            }
            match &model.nodes[i] {
                Node::SemanticState {
                    semantic_state_name,
                } if semantic_state_name == name => {
                    let ((block, bit), n) = hits.pop_first().unwrap();
                    latches.insert(
                        name.clone(),
                        Latch {
                            family: name.clone(),
                            width: 1.into(),
                            sample_block: Some(block),
                            gpio_value: None,
                            bit,
                            matching_writes: n,
                            total_effective_writes: d.incoming.len(),
                        },
                    );
                    break;
                }
                Node::Op { args, .. } => pending.extend(args),
                Node::Phi { phi_inputs, .. } => pending.extend(phi_inputs.iter().map(|&(_, i)| i)),
                _ => {}
            }
        }
    }
    latches.into_values().collect()
}
fn comparator<'a>(model: &'a Model, cond: &Condition) -> Option<(usize, BigInt, &'a str)> {
    if !matches!(cond.operation, "EQ" | "NE") {
        return None;
    }
    for (g, s) in [(cond.lhs, cond.rhs), (cond.rhs, cond.lhs)] {
        if let Some((block, bit)) = model.gpio_bit(g) {
            let family = match &model.nodes[s] {
                Node::State { state_family } => state_family,
                Node::SemanticState {
                    semantic_state_name,
                } => semantic_state_name,
                _ => continue,
            };
            return Some((block, bit, family));
        }
    }
    None
}

pub(crate) struct Analysis {
    edges: Edges,
    pub canonical: Vec<CanonicalEvent>,
}
pub(crate) struct Detector<'a> {
    pub raw: &'a str,
    pub direction: &'static str,
    pub region: &'a str,
    pub edge: (usize, usize),
    pub canonical: &'a str,
    pub predicate_blocks: &'a [usize],
}
impl Analysis {
    pub(crate) fn detectors(&self) -> Vec<Detector<'_>> {
        let canonical: Map<_, _> = self
            .canonical
            .iter()
            .flat_map(|e| {
                e.source_candidates
                    .iter()
                    .map(move |r| (r, e.event_id.as_str()))
            })
            .collect();
        self.edges
            .event_candidates
            .iter()
            .filter_map(|e| {
                Some(Detector {
                    raw: &e.event_id,
                    direction: e.edge,
                    region: &e.region,
                    edge: (e.detector_block, e.success_target),
                    canonical: canonical.get(&e.event_id)?,
                    predicate_blocks: &e.path_blocks[..e.path_blocks.len().saturating_sub(1)],
                })
            })
            .collect()
    }
    pub(crate) fn edge_report(&self) -> Value {
        json!({"data":self.edges,"text":self.edges.text()})
    }
    pub(crate) fn reports(&self) -> Value {
        json!({"edges":self.edge_report(),"canonical":self.canonical_report()})
    }
}
pub(crate) fn analyze(
    model: &Model,
    physical: &Physical,
    blocks: &[IrBlock],
    writes: &[Write],
    regions: &[ReachRegion],
    depth: usize,
) -> Analysis {
    let latches = latches(model, physical, blocks, writes);
    let atoms: Map<_, _> = model
        .branch_conditions
        .iter()
        .filter_map(|(&b, c)| Some((b, model.phase_test(c)?)))
        .collect();
    let written: Set<_> = writes
        .iter()
        .filter(|w| w.expression.is_some())
        .map(|w| (w.source_block, w.target_block))
        .collect();
    let mut found = Map::new();
    let mut written_in_regions = Set::new();
    for region in regions {
        let mut succ: Map<usize, Vec<Edge>> = Map::new();
        for &e in &region.edges {
            succ.entry(e.source).or_default().push(e);
            if written.contains(&(e.source, e.target)) {
                written_in_regions.insert((e.source, e.target));
            }
        }
        let mut search = detect::Search {
            region,
            succ,
            atoms: &atoms,
            depth,
            found: &mut found,
        };
        for latch in &latches {
            search.level_then_history(latch)
        }
        for (&b, c) in &model.branch_conditions {
            if (region.blocks.contains(&b) || region.start_sample == Some(b))
                && let Some((sample, bit, name)) = comparator(model, c)
                && let Some(latch) = latches.iter().find(|l| l.family == name && l.bit == bit)
            {
                search.history_then_level(
                    latch,
                    b,
                    sample,
                    if c.operation == "EQ" {
                        EdgeKind::False
                    } else {
                        EdgeKind::True
                    },
                );
            }
        }
    }
    let mut candidates: Vec<_> = found.into_values().collect();
    for (i, c) in candidates.iter_mut().enumerate() {
        c.event_id = format!("EVT{:03}", i + 1)
    }
    let gpio: Vec<_> = atoms
        .values()
        .filter_map(|(a, _)| {
            if let Test::Gpio(b, bit) = a {
                Some(format!("GPIO@BB{b:03}[{bit}]"))
            } else {
                None
            }
        })
        .collect();
    let edges = Edges {
        sample_latches: latches,
        gpio_predicate_blocks: gpio.len(),
        gpio_level_signatures: gpio.into_iter().collect(),
        candidate_events: candidates.len(),
        rise_events: candidates.iter().filter(|c| c.edge == "RISE").count(),
        fall_events: candidates.iter().filter(|c| c.edge == "FALL").count(),
        qualified_events: candidates
            .iter()
            .filter(|c| !c.qualifiers.is_empty())
            .count(),
        regions_with_events: candidates
            .iter()
            .map(|c| &c.region)
            .collect::<Set<_>>()
            .len(),
        physical_write_edges: written.len(),
        write_edges_in_event_regions: written_in_regions.len(),
        event_candidates: candidates,
        notes: [
            "Candidates are inferred from CFG branch paths containing a previous GPIO sample latch and a current GPIO bit at opposite levels.",
            "Qualifier GPIO/state tests are retained symbolically; no I2C-specific pin names or protocol states are used.",
            "This pass is diagnostic only and does not alter generated RTL.",
        ],
    };
    let mut groups: Map<_, Vec<_>> = Map::new();
    for c in &edges.event_candidates {
        groups
            .entry((&c.region, &c.family, &c.gpio_bit, c.edge))
            .or_default()
            .push(c)
    }
    let mut canonical = Vec::new();
    for ((region, family, bit, edge), cs) in groups {
        let mut shared: Set<_> = cs[0].qualifiers.iter().cloned().collect();
        for c in &cs[1..] {
            shared.retain(|q| c.qualifiers.contains(q))
        }
        canonical.push(CanonicalEvent {
            event_id: format!("HEVT{:03}", canonical.len() + 1),
            region: region.clone(),
            latch: family.clone(),
            gpio_bit: bit.clone(),
            edge,
            qualifiers: shared.into_iter().collect(),
            source_candidates: cs.iter().map(|c| c.event_id.clone()).collect(),
            detector_blocks: cs.iter().map(|c| c.detector_block).collect(),
            success_targets: cs.iter().map(|c| c.success_target).collect(),
        });
    }
    Analysis { edges, canonical }
}
