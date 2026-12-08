//! Explain each persistent register using its writes, control dependencies and GPIO fanout.
mod report;
use super::{Expr, Write, structure::Structure};
use crate::{lower::IrBlock, semantic_ssa::Model};
use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
type Counter = Map<String, usize>;

#[derive(Deserialize)]
pub(super) struct FamilyInput {
    proof: String,
    header_blocks: Vec<usize>,
    initial_values: Set<String>,
    feedback_values: Set<String>,
}
#[derive(Serialize)]
pub(crate) struct Family {
    pub family: String,
    pub width: Number,
    proof: String,
    pub structural_role: &'static str,
    phi_headers: Vec<usize>,
    initial_values: Set<String>,
    feedback_values: Set<String>,
    edge_writes: usize,
    pub effective_writes: usize,
    write_kinds: Counter,
    hardware_patterns: Counter,
    expression_ops: Counter,
    expression_depth_max: usize,
    expression_nodes: usize,
    state_dependencies: Set<String>,
    semantic_dependencies: Set<String>,
    gpio_dependencies: Set<String>,
    pub(super) branch_predicate_count: usize,
    gpio_effect_dependency_count: usize,
    gpio_effect_kinds: Counter,
    defining_blocks: Set<usize>,
    defining_addresses: Vec<String>,
    evidence: Vec<String>,
}
#[derive(Serialize)]
pub(crate) struct Physical {
    pub families: Vec<Family>,
    total_families: usize,
    total_bits: Number,
    total_edge_writes: usize,
    total_effective_writes: usize,
    families_used_by_control: usize,
    families_used_by_gpio_effects: usize,
    effective_write_edges: usize,
    max_effective_writes_on_edge: usize,
    max_write_edges: Vec<String>,
    state_copy_relations: Counter,
    repeated_rhs_groups: usize,
}
#[derive(Default)]
struct Sources {
    nodes: usize,
    depth: usize,
    states: Set<String>,
    semantic: Set<String>,
    gpio: Set<String>,
    ops: Counter,
}
impl Sources {
    fn visit(&mut self, e: &Expr, depth: usize) {
        self.nodes += 1;
        self.depth = self.depth.max(depth);
        match e {
            Expr::State { state_family } => {
                self.states.insert(state_family.clone());
            }
            Expr::Semantic { semantic_value } => {
                self.semantic.insert(semantic_value.clone());
            }
            Expr::Gpio { gpio_value } => {
                self.gpio.insert(gpio_value.clone());
            }
            Expr::Op { operation, args } => {
                *self.ops.entry(operation.name().into()).or_default() += 1;
                for a in args {
                    self.visit(a, depth + 1)
                }
            }
            Expr::Const { .. } => {}
        }
    }
}
fn role(
    width: &Number,
    patterns: &Counter,
    writes: &Counter,
    evidence: &mut Vec<String>,
) -> &'static str {
    let has = |k: &str| patterns.contains_key(k);
    let (role, note) = if has("SHIFT_LEFT_INSERT") {
        ("SHIFT_REGISTER", "recurrence matches q'=(q<<k)|input")
    } else if has("UP_COUNTER") && !has("DOWN_COUNTER") {
        ("UP_COUNTER", "self recurrence contains increment")
    } else if has("DOWN_COUNTER") && !has("UP_COUNTER") {
        ("DOWN_COUNTER", "self recurrence contains decrement")
    } else if width.as_u64() == Some(1) {
        (
            "FLAG",
            if has("LOAD_CONST") {
                "1-bit persistent state with constant loads"
            } else {
                ""
            },
        )
    } else if has("LOAD_CONST") && !has("GENERIC_EXPR") {
        (
            "ENUM_OR_SMALL_REGISTER",
            "multi-bit state dominated by constant/copy loads",
        )
    } else {
        if writes.contains_key("STATE_COPY") {
            evidence.push("receives data from another persistent state".into())
        }
        (
            "DATA_OR_CONTROL_REGISTER",
            if has("GENERIC_EXPR") {
                "generic arithmetic/logic next-state expression present"
            } else {
                ""
            },
        )
    };
    if !note.is_empty() {
        evidence.push(note.into())
    }
    role
}
#[derive(Default)]
struct Incoming<'a> {
    writes: Counter,
    patterns: Counter,
    values: Set<&'a str>,
    effective: usize,
    sources: Sources,
}

pub(super) fn analyze(
    blocks: &[IrBlock],
    writes: &[Write],
    structure: &Structure,
    inputs: &Map<String, FamilyInput>,
    ssa: &Model,
) -> Result<Physical, String> {
    let mut incoming: Map<&str, Incoming<'_>> = Map::new();
    // Count repeated (kind, source value) pairs separately for each edge.
    let mut edges: Map<_, Map<_, usize>> = Map::new();
    let mut copies = Counter::new();
    let mut patterns = structure.pattern_names();
    for w in writes {
        let f = incoming.entry(&w.family).or_default();
        *f.writes.entry(w.kind.into()).or_default() += 1;
        if w.kind != "HOLD" {
            f.effective += 1;
            f.values.insert(&w.source_value);
            *edges
                .entry((w.source_block, w.target_block))
                .or_default()
                .entry((w.kind, &w.source_value))
                .or_default() += 1;
            if w.kind == "STATE_COPY"
                && let Some(src) = &w.source_family
            {
                *copies.entry(format!("{src} -> {}", w.family)).or_default() += 1
            }
        }
        if let Some(e) = &w.expression {
            f.sources.visit(e, 1);
            *f.patterns
                .entry(patterns.next().ok_or("missing register update pattern")?)
                .or_default() += 1;
        }
    }
    let mut gpio_kinds = structure.gpio_fanout();
    let definitions: Map<_, _> = blocks
        .iter()
        .flat_map(|b| {
            b.ops
                .iter()
                .filter_map(move |op| Some((op.dst.as_deref()?, (b.id, op))))
        })
        .collect();
    let mut families = Vec::new();
    for (name, input) in inputs {
        let width = structure
            .width(name)
            .ok_or_else(|| format!("missing register {name}"))?
            .clone();
        let f = incoming.remove(name.as_str()).unwrap_or_default();
        let mut evidence = Vec::new();
        let mut structural_role = role(&width, &f.patterns, &f.writes, &mut evidence);
        let mut sources = f.sources;
        if width.as_u64() == Some(1)
            && !sources.gpio.is_empty()
            && sources.states.is_empty()
            && sources.semantic.is_empty()
            && sources
                .ops
                .keys()
                .all(|op| matches!(op.as_str(), "AND" | "SHR" | "SHL"))
        {
            structural_role = "GPIO_SAMPLE_LATCH";
            evidence
                .push("1-bit state is loaded from a pure GPIO bit-extraction expression".into());
        }
        let branch_predicate_count = ssa.family_predicates(name)?;
        if branch_predicate_count > 0 {
            evidence.push(format!(
                "used by {branch_predicate_count} unique branch predicate(s)"
            ))
        }
        let gpio_effect_kinds = gpio_kinds.remove(name).unwrap_or_default();
        if !gpio_effect_kinds.is_empty() {
            evidence.push(format!(
                "feeds external GPIO effect(s): {}",
                report::counts(&gpio_effect_kinds)
            ))
        }
        if !sources.gpio.is_empty() {
            evidence.push("next-state depends directly on sampled GPIO".into())
        }
        if !sources.semantic.is_empty() {
            evidence.push("next-state depends on semantic SSA value(s)".into())
        }
        let mut defining_blocks = Set::new();
        let mut addresses = Set::new();
        let mut seen = Set::new();
        let mut pending: Vec<_> = f.values.into_iter().collect();
        while let Some(v) = pending.pop() {
            if seen.insert(v)
                && let Some(&(b, op)) = definitions.get(v)
            {
                defining_blocks.insert(b);
                addresses.extend(op.address);
                pending.extend(op.args.iter().map(String::as_str));
            }
        }
        sources.states.remove(name);
        families.push(Family {
            family: name.clone(),
            width,
            proof: input.proof.clone(),
            structural_role,
            phi_headers: input.header_blocks.clone(),
            initial_values: input.initial_values.clone(),
            feedback_values: input.feedback_values.clone(),
            edge_writes: f.writes.values().sum(),
            effective_writes: f.effective,
            write_kinds: f.writes,
            hardware_patterns: f.patterns,
            expression_ops: sources.ops,
            expression_depth_max: sources.depth,
            expression_nodes: sources.nodes,
            state_dependencies: sources.states,
            semantic_dependencies: sources.semantic,
            gpio_dependencies: sources.gpio,
            branch_predicate_count,
            gpio_effect_dependency_count: gpio_effect_kinds.values().sum(),
            gpio_effect_kinds,
            defining_blocks,
            defining_addresses: addresses
                .into_iter()
                .map(|a| format!("0x{a:04x}"))
                .collect(),
            evidence,
        });
    }
    let max = edges.values().map(|r| r.values().sum()).max().unwrap_or(0);
    Ok(Physical {
        total_families: families.len(),
        total_bits: structure.total_bits().clone(),
        total_edge_writes: families.iter().map(|f| f.edge_writes).sum(),
        total_effective_writes: families.iter().map(|f| f.effective_writes).sum(),
        families_used_by_control: families
            .iter()
            .filter(|f| f.branch_predicate_count > 0)
            .count(),
        families_used_by_gpio_effects: families
            .iter()
            .filter(|f| f.gpio_effect_dependency_count > 0)
            .count(),
        families,
        effective_write_edges: edges.len(),
        max_effective_writes_on_edge: max,
        max_write_edges: edges
            .iter()
            .filter(|(_, v)| v.values().sum::<usize>() == max)
            .map(|(&(a, b), _)| format!("BB{a:03}->BB{b:03}"))
            .collect(),
        state_copy_relations: copies,
        repeated_rhs_groups: edges
            .values()
            .map(|r| r.values().filter(|&&n| n > 1).count())
            .sum(),
    })
}

impl FamilyInput {
    pub(super) fn from_state(
        state: crate::final_state::State,
        family: Option<&crate::state_recovery::Family>,
    ) -> Self {
        Self {
            proof: state.proof,
            header_blocks: family
                .into_iter()
                .flat_map(|f| f.header_blocks.iter().copied())
                .collect(),
            initial_values: family.map(|f| f.initial_values.clone()).unwrap_or_default(),
            feedback_values: family
                .map(|f| f.feedback_values.clone())
                .unwrap_or_default(),
        }
    }
}
