//! Recover wait-high and wait-low transitions from a sampled GPIO bit and its saved phase.
use super::{Condition, Id, Map, Model, Node, OpKind, Report, Result, Set};
use crate::{
    edge_model::regions::{Edge, EdgeKind, ReachRegion},
    semantic_literal::repr,
};
use num_bigint::BigInt;
use num_traits::{One, ToPrimitive};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write;

#[derive(Deserialize)]
pub(super) struct Input {
    pub(super) regions: Vec<ReachRegion>,
    write_edges: Set<(usize, usize)>,
    region_name: Option<String>,
}

#[derive(Eq, PartialEq)]
pub(super) enum Test<'a> {
    Gpio(usize, BigInt),
    Physical(&'a str),
    State(&'a str),
}
impl Model {
    fn number(&self, id: Id) -> Option<BigInt> {
        match &self.nodes[id] {
            Node::Const { value } => value.to_string().parse().ok(),
            _ => None,
        }
    }
    fn operands(&self, id: Id, op: OpKind) -> Option<(Id, Id)> {
        if let Node::Op { operation, args } = &self.nodes[id]
            && *operation == op
            && let [a, b] = args[..]
        {
            Some((a, b))
        } else {
            None
        }
    }
    fn gpio_mask(&self, id: Id) -> Option<(usize, BigInt)> {
        let (a, b) = self.operands(id, OpKind::And)?;
        [(a, b), (b, a)].into_iter().find_map(|(g, m)| {
            let Node::Gpio { gpio_block, .. } = self.nodes[g] else {
                return None;
            };
            let mask = self.number(m)?;
            (mask > BigInt::from(0) && (&mask & (&mask - 1u8)) == BigInt::from(0))
                .then(|| (gpio_block, (mask.bits() - 1).into()))
        })
    }
    pub(super) fn gpio_bit(&self, id: Id) -> Option<(usize, BigInt)> {
        if let Some((a, b)) = self.operands(id, OpKind::Shr)
            && let Some((block, bit)) = self.gpio_mask(a)
            && self.number(b).as_ref() == Some(&bit)
        {
            return Some((block, bit));
        }
        let (a, b) = self.operands(id, OpKind::And)?;
        for (shifted, one) in [(a, b), (b, a)] {
            if self.number(one).is_some_and(|n| n.is_one())
                && let Some((g, rhs)) = self.operands(shifted, OpKind::Shr)
                && let Node::Gpio { gpio_block, .. } = self.nodes[g]
                && let Some(shift) = self.number(rhs)
            {
                return Some((gpio_block, shift));
            }
        }
        self.gpio_mask(id)
    }
    pub(super) fn phase_test(&self, c: &Condition) -> Option<(Test<'_>, bool)> {
        let level = match c.operation {
            "NE" => true,
            "EQ" => false,
            _ => return None,
        };
        let zero = |id| matches!(&self.nodes[id], Node::Const {value} if value.as_i64()==Some(0));
        let (lhs, rhs) = if zero(c.lhs) {
            (c.rhs, c.lhs)
        } else {
            (c.lhs, c.rhs)
        };
        if !zero(rhs) {
            return None;
        }
        let source = match &self.nodes[lhs] {
            Node::SemanticState {
                semantic_state_name,
            } => Test::State(semantic_state_name),
            Node::State { state_family } => Test::Physical(state_family),
            _ => {
                let (b, bit) = self.gpio_mask(lhs)?;
                Test::Gpio(b, bit)
            }
        };
        Some((source, level))
    }
}

#[derive(Default)]
struct Combination {
    paths: usize,
    writes: usize,
    example: Vec<usize>,
}

struct Candidate<'a> {
    name: &'a str,
    sample: usize,
    bit: BigInt,
    has_self: bool,
    state_tests: Vec<usize>,
    gpio_tests: Vec<usize>,
    counts: Map<(bool, bool), Combination>,
}
type Tests<'a> = Map<usize, (Test<'a>, bool)>;

impl<'a> Candidate<'a> {
    fn from_state(model: &'a Model, name: &'a str, tests: &Tests<'_>) -> Option<Self> {
        let mut sources = Set::new();
        let mut has_self = false;
        let mut seen = Set::new();
        let mut pending: Vec<_> = model.semantic_state_definitions[name]
            .incoming
            .iter()
            .map(|&(_, id)| id)
            .collect();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(source) = model.gpio_bit(id) {
                sources.insert(source);
            }
            match &model.nodes[id] {
                Node::SemanticState {
                    semantic_state_name,
                } => has_self |= semantic_state_name == name,
                Node::Op { args, .. } => pending.extend(args),
                Node::Phi { phi_inputs, .. } => {
                    pending.extend(phi_inputs.iter().map(|&(_, id)| id))
                }
                _ => {}
            }
        }
        if sources.len() != 1 {
            return None;
        }
        let (sample, bit) = sources.pop_first()?;
        let mut state_tests = Vec::new();
        let mut gpio_tests = Vec::new();
        for (&b, (atom, _)) in tests {
            match atom {
                Test::State(n) if *n == name => state_tests.push(b),
                Test::Gpio(_, n) if *n == bit => gpio_tests.push(b),
                _ => {}
            }
        }
        if state_tests.is_empty() || gpio_tests.is_empty() {
            return None;
        }
        Some(Self {
            name,
            sample,
            bit,
            has_self,
            state_tests,
            gpio_tests,
            counts: Map::new(),
        })
    }
    fn observe(&mut self, nodes: &[usize], edges: &[Edge], tests: &Tests<'_>, writes: usize) {
        let (mut first_state, mut last_gpio) = (None, None);
        for e in edges {
            let Some((atom, level)) = tests.get(&e.source) else {
                continue;
            };
            let level = match e.kind {
                EdgeKind::True => *level,
                EdgeKind::False => !*level,
                EdgeKind::Goto => continue,
            };
            match atom {
                Test::State(n) if *n == self.name => {
                    first_state.get_or_insert(level);
                }
                Test::Gpio(_, n) if *n == self.bit => last_gpio = Some(level),
                _ => {}
            }
        }
        if let (Some(s), Some(g)) = (first_state, last_gpio) {
            let count = self.counts.entry((s, g)).or_default();
            if count.paths == 0 {
                count.example = nodes.to_vec()
            }
            count.paths += 1;
            count.writes += writes;
        }
    }
    fn row(&self, text: &mut String) -> Option<Value> {
        let fall = self.counts.get(&(true, false))?;
        let rise = self.counts.get(&(false, true))?;
        let numbers: Map<_, _> = self
            .counts
            .iter()
            .map(|(&(a, b), v)| (format!("{}->{}", u8::from(a), u8::from(b)), v.paths))
            .collect();
        writeln!(
            text,
            "{}: GPIO[{}] @ BB{:03} -> FALL/RISE pair",
            self.name, self.bit, self.sample
        )
        .unwrap();
        writeln!(
            text,
            "  self hold        : {}\n  phase tests      : {:?}\n  GPIO tests       : {:?}",
            if self.has_self { "True" } else { "False" },
            self.state_tests,
            self.gpio_tests
        )
        .unwrap();
        writeln!(
            text,
            "  path combinations: {}\n  FALL paths       : {}\n  RISE paths       : {}\n",
            repr(&json!(numbers)),
            fall.paths,
            rise.paths
        )
        .unwrap();
        // The GPIO tests only match single-bit masks, whose bit index fits u64.
        let bit = self.bit.to_u64().expect("bit index from a GPIO mask");
        Some(
            json!({"state":self.name,"sample_block":self.sample,"gpio_bit":bit,"has_self_hold":self.has_self,
            "state_test_blocks":self.state_tests,"gpio_test_blocks":self.gpio_tests,"combination_paths":numbers,
            "fall_paths":fall.paths,"rise_paths":rise.paths,"fall_avg_write_edges":fall.writes as f64/fall.paths as f64,
            "rise_avg_write_edges":rise.writes as f64/rise.paths as f64,"fall_example":fall.example,
            "rise_example":rise.example,"classification":"POLLING_PHASE_EDGE_PAIR"}),
        )
    }
}

pub(super) fn primary_region<'a>(
    regions: &'a [ReachRegion],
    name: Option<&str>,
) -> Result<Option<&'a ReachRegion>> {
    Ok(if let Some(name) = name {
        Some(
            regions
                .iter()
                .find(|r| r.name == name)
                .ok_or_else(|| format!("unknown sampling region {name}"))?,
        )
    } else {
        regions
            .iter()
            .filter(|r| r.name != "ENTRY" && r.start_sample.is_some())
            .max_by_key(|r| {
                (
                    r.start_sample.is_some_and(|b| r.exit_samples.contains(&b)),
                    r.edges.len(),
                    r.blocks.len(),
                    &r.name,
                )
            })
    })
}

pub(super) fn analyze(model: &Model, input: &Input) -> Result<Report> {
    recover(
        model,
        &input.regions,
        &input.write_edges,
        input.region_name.as_deref(),
    )
}

pub(super) fn recover(
    model: &Model,
    regions: &[ReachRegion],
    write_edges: &Set<(usize, usize)>,
    region_name: Option<&str>,
) -> Result<Report> {
    let region = primary_region(regions, region_name)?;
    let mut rows = Vec::new();
    let mut body = String::new();
    let notes = if let Some(region) = region {
        let tests = model
            .branch_conditions
            .iter()
            .filter_map(|(&b, c)| Some((b, model.phase_test(c)?)))
            .collect();
        let mut states: Vec<_> = model
            .semantic_state_definitions
            .keys()
            .filter_map(|name| Candidate::from_state(model, name, &tests))
            .collect();
        states.sort_by_key(|s| s.name);
        if !region.visit_paths(200000, |nodes, edges| {
            let writes = edges
                .iter()
                .filter(|e| write_edges.contains(&(e.source, e.target)))
                .count();
            for state in &mut states {
                state.observe(nodes, edges, &tests, writes)
            }
        }) {
            return Err("polling-phase path enumeration truncated".into());
        }
        rows = states.iter().filter_map(|s| s.row(&mut body)).collect();
        &[
            "A polling-phase edge pair is inferred from a 1-bit semantic control value that is assigned from one GPIO bit on some paths and tested together with that GPIO bit.",
            "Both phase=1/current=0 and phase=0/current=1 paths must exist; these are generic wait-high->low and wait-low->high completions.",
            "This pass does not use I2C signal names or stack offsets.",
        ][..]
    } else {
        &[
            "No sampled steady semantic region exists; polling-phase recovery is not applicable.",
            "A startup-only quiescent program must not acquire a synthetic polling phase or hardware clock.",
        ][..]
    };
    let mut text = format!(
        "POLLING-PHASE HARDWARE EVENT RECOVERY\n{}\ncandidates: {}\n\n{body}Notes\n{}\n",
        "=".repeat(78),
        rows.len(),
        "-".repeat(78)
    );
    for note in notes {
        writeln!(text, "- {note}").unwrap()
    }
    Ok(Report {
        data: json!({"candidates":rows.len(),"rows":rows,"notes":notes}),
        text,
    })
}
