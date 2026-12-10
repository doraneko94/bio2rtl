//! Recover assignments carried across sample boundaries, then test which barriers can be fused.
use super::{Behavior, DefinitionSites};
use crate::{
    edge_model::{
        Expr, Write,
        frontend::console::blocks,
        regions::{EdgeKind, ReachRegion},
    },
    lower::{IrBlock, OpKind},
    semantic_ssa::Report,
};
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    fmt::Write as _,
    path::Path,
};

#[derive(Serialize)]
pub(super) struct Crossing<'a> {
    pub(super) register: &'a str,
    operation_kind: &'static str,
    definition_blocks: Vec<usize>,
    edge_occurrences: usize,
    definition_regions: Set<&'a str>,
    occurrence_regions: Set<&'a str>,
    cross_region_occurrences: usize,
    pub(super) sample_barriers: Set<usize>,
}
pub(in crate::edge_model) struct Barriers<'a>(pub(super) Vec<Crossing<'a>>);
impl<'a> Behavior<'a> {
    pub(in crate::edge_model) fn barriers(
        &self,
        sites: &DefinitionSites,
        regions: &'a [ReachRegion],
    ) -> Barriers<'a> {
        let mut locations: Map<usize, Set<usize>> = Map::new();
        for (i, region) in regions.iter().enumerate() {
            for b in region.blocks.iter().copied().chain(region.start_sample) {
                locations.entry(b).or_default().insert(i);
            }
        }
        let mut rows = Vec::new();
        for (&family, rules) in &self.rules {
            for rule in rules {
                let defs = sites.for_expression(family, rule.expression);
                let origins: Set<_> = defs
                    .iter()
                    .filter_map(|b| locations.get(b))
                    .flatten()
                    .copied()
                    .collect();
                if origins.is_empty() {
                    continue;
                }
                let mut occurrences = Set::new();
                let mut samples = Set::new();
                let mut count = 0;
                for (source, _) in &rule.edges {
                    let locations = locations.get(source);
                    if let Some(locs) = locations {
                        occurrences.extend(locs.iter().map(|&i| regions[i].name.as_str()));
                    }
                    if locations.is_none_or(|locs| origins.is_disjoint(locs)) {
                        count += 1;
                        samples.extend(
                            locations
                                .into_iter()
                                .flatten()
                                .filter_map(|&i| regions[i].start_sample),
                        );
                    }
                }
                if count != 0 {
                    rows.push(Crossing {
                        register: family,
                        operation_kind: rule.kind(),
                        definition_blocks: defs.to_vec(),
                        edge_occurrences: rule.edges.len(),
                        definition_regions: origins
                            .into_iter()
                            .map(|i| regions[i].name.as_str())
                            .collect(),
                        occurrence_regions: occurrences,
                        cross_region_occurrences: count,
                        sample_barriers: samples,
                    });
                }
            }
        }
        Barriers(rows)
    }
}

#[derive(Serialize)]
struct Candidate<'a> {
    sample_block: usize,
    region: &'a str,
    crossing_registers: Set<&'a str>,
    branch_blocks: Set<usize>,
    gpio_effect_blocks: Set<usize>,
    sample_dependent_registers: Set<&'a str>,
    pending_state_read_by_sample_updates: Set<&'a str>,
    unconditional_region: bool,
    fusable: bool,
}
pub(in crate::edge_model) struct Fusion<'a> {
    barriers: Vec<Candidate<'a>>,
    pub(super) fusable: Set<usize>,
    rules: usize,
}
fn dependencies<'a>(expr: &'a Expr, states: &mut Set<&'a str>, gpio: &mut Set<&'a str>) {
    match expr {
        Expr::State { state_family } => {
            states.insert(state_family);
        }
        Expr::Gpio { gpio_value } => {
            gpio.insert(gpio_value);
        }
        Expr::Op { args, .. } => {
            for arg in args {
                dependencies(arg, states, gpio);
            }
        }
        _ => {}
    }
}
fn list(values: &Set<&str>) -> String {
    if values.is_empty() {
        "-".into()
    } else {
        values.iter().copied().collect::<Vec<_>>().join(", ")
    }
}
impl<'a> Barriers<'a> {
    pub(in crate::edge_model) fn fusion(
        &self,
        regions: &'a [ReachRegion],
        writes: &'a [Write],
        blocks: &[IrBlock],
    ) -> Fusion<'a> {
        let mut crossing: Map<usize, Set<&str>> = Map::new();
        for row in &self.0 {
            for &b in &row.sample_barriers {
                crossing.entry(b).or_default().insert(row.register);
            }
        }
        let mut out = Fusion {
            barriers: Vec::new(),
            fusable: Set::new(),
            rules: 0,
        };
        if crossing.is_empty() {
            return out;
        }
        let mut gpio = Map::new();
        let mut branches = Set::new();
        let mut effects = Set::new();
        for b in blocks {
            for op in &b.ops {
                match op.kind {
                    OpKind::GpioRead => {
                        if let Some(dst) = &op.dst {
                            gpio.insert(dst.as_str(), b.id);
                        }
                    }
                    OpKind::Branch => {
                        branches.insert(b.id);
                    }
                    OpKind::GpioWrite
                    | OpKind::GpioSet
                    | OpKind::GpioClearN
                    | OpKind::GpioDirSet
                    | OpKind::GpioDirClear
                    | OpKind::GpioMask => {
                        effects.insert(b.id);
                    }
                    _ => {}
                }
            }
        }
        let by_sample: Map<_, _> = regions
            .iter()
            .filter_map(|r| Some((r.start_sample?, r)))
            .collect();
        let mut sampled_writes: Map<usize, Vec<_>> = Map::new();
        for w in writes {
            if let Some(e) = &w.expression {
                let mut states = Set::new();
                let mut reads = Set::new();
                dependencies(e, &mut states, &mut reads);
                let sources: Set<_> = reads.iter().filter_map(|g| gpio.get(*g)).collect();
                for &sample in sources {
                    if crossing.contains_key(&sample) {
                        sampled_writes
                            .entry(sample)
                            .or_default()
                            .push((w, states.clone()));
                    }
                }
            }
        }
        for (sample, regs) in crossing {
            let Some(r) = by_sample.get(&sample) else {
                continue;
            };
            let in_region = |b: &usize| *b == sample || r.blocks.contains(b);
            let branch_blocks = branches
                .iter()
                .copied()
                .filter(in_region)
                .collect::<Set<_>>();
            let gpio_effect_blocks = effects
                .iter()
                .copied()
                .filter(in_region)
                .collect::<Set<_>>();
            let mut sample_dependent_registers = Set::new();
            let mut reads = Set::new();
            for (w, deps) in sampled_writes.remove(&sample).unwrap_or_default() {
                if in_region(&w.source_block) {
                    sample_dependent_registers.insert(w.family.as_str());
                    reads.extend(regs.intersection(&deps).copied());
                }
            }
            let unconditional_region = r.edges.iter().all(|e| e.kind == EdgeKind::Goto);
            let fusable = unconditional_region
                && branch_blocks.is_empty()
                && gpio_effect_blocks.is_empty()
                && reads.is_empty()
                && regs.is_disjoint(&sample_dependent_registers);
            if fusable {
                out.fusable.insert(sample);
            }
            out.barriers.push(Candidate {
                sample_block: sample,
                region: &r.name,
                crossing_registers: regs,
                branch_blocks,
                gpio_effect_blocks,
                sample_dependent_registers,
                pending_state_read_by_sample_updates: reads,
                unconditional_region,
                fusable,
            });
        }
        out.rules = self
            .0
            .iter()
            .filter(|row| !row.sample_barriers.is_disjoint(&out.fusable))
            .count();
        out
    }
    pub(in crate::edge_model) fn write(&self, path: &Path) -> Result<(), String> {
        let notes = [
            "A cross-region occurrence is an edge-exit copy of an update expression in a semantic sampling region that contains no original definition of that expression.",
            "Such occurrences are direct evidence of a CPU-order sample barrier carrying a computed value before it becomes persistent hardware state.",
            "Eliminating a barrier requires retiming/data-dependency proof; this report does not alter RTL.",
        ];
        let total: usize = self.0.iter().map(|r| r.cross_region_occurrences).sum();
        let mut s = format!(
            "CROSS-SAMPLE PENDING UPDATE DIAGNOSTIC\n{}\ncrossing rules      : {}\ncrossing occurrences: {total}\n\n",
            "=".repeat(78),
            self.0.len()
        );
        let mut rows: Vec<_> = self.0.iter().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.cross_region_occurrences));
        for r in rows {
            writeln!(s,"{}: {}\n  definition BBs   : {}\n  definition regions: {}\n  occurrence regions: {}\n  cross-region copies: {}\n  sample barriers   : {}\n",r.register,r.operation_kind,blocks(&r.definition_blocks),list(&r.definition_regions),r.occurrence_regions.iter().copied().collect::<Vec<_>>().join(", "),r.cross_region_occurrences,blocks(&r.sample_barriers)).unwrap();
        }
        finish(&mut s, &notes);
        Report::from_parts(s,json!({"rules":self.0,"crossing_rules":self.0.len(),"crossing_occurrences":total,"notes":notes})).write(path)
    }
}
impl Fusion<'_> {
    pub(in crate::edge_model) fn write(&self, path: &Path) -> Result<(), String> {
        let notes = [
            "A sample barrier is fusable only when its semantic region is straight-line, has no branch predicate, has no GPIO output side effect, and sampled-data updates neither overwrite nor read the pending crossing states.",
            "Fusion retimes internal state across an input-only sample barrier; it is an observational transformation, not cycle-identical BIO execution.",
            "No protocol or pin names are used.",
        ];
        let mut s = format!(
            "PURE SAMPLE-BARRIER FUSION DIAGNOSTIC\n{}\nfusable barriers       : {}\ncrossing rules fusable : {}\n\n",
            "=".repeat(78),
            self.fusable.len(),
            self.rules
        );
        for b in &self.barriers {
            writeln!(s,"BB{:03} / {}\n  crossing state       : {}\n  straight-line        : {}\n  branch blocks        : {}\n  GPIO effect blocks   : {}\n  sample updates       : {}\n  pending-state reads  : {}\n  FUSABLE              : {}\n",b.sample_block,b.region,list(&b.crossing_registers),if b.unconditional_region{"True"}else{"False"},blocks(&b.branch_blocks),blocks(&b.gpio_effect_blocks),list(&b.sample_dependent_registers),list(&b.pending_state_read_by_sample_updates),if b.fusable {"YES"}else{"NO"}).unwrap();
        }
        finish(&mut s, &notes);
        Report::from_parts(s,json!({"barriers":self.barriers,"fusable_barriers":self.fusable.len(),"crossing_rules_fusable":self.rules,"notes":notes})).write(path)
    }
}
fn finish(text: &mut String, notes: &[&str]) {
    writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
    for note in notes {
        writeln!(text, "- {note}").unwrap();
    }
}
