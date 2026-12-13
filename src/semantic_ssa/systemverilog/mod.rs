//! Emit the sampled semantic RTL used as input to scheduler and proof recovery.
mod boundary;
pub(super) mod composition;
mod equivalence;
mod folded;
mod fused_events;
mod graph;
mod macro_transitions;
mod startup;
pub(crate) use macro_transitions::EventReports;
mod values;
mod widths;
use super::{Id, Map, Model, Node, OpKind, Result, Set};
use crate::{
    edge_model::{
        DefinitionWrites, Write,
        regions::{EdgeKind, ReachRegion},
    },
    lower::IrBlock,
};
use graph::Graph;
use num_bigint::BigUint;
use num_traits::Zero;
use std::fmt::Write as _;
use values::{Term, Widths};

fn identifier(s: &str) -> String {
    let mut id: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if id.is_empty() {
        return "unnamed".into();
    }
    if id.as_bytes()[0].is_ascii_digit() {
        id.insert(0, '_')
    }
    id
}
fn register(n: &str) -> String {
    format!("r_{}", identifier(n))
}
fn semantic(n: &str) -> String {
    format!("sem_{}", identifier(n))
}
fn sample(b: usize) -> String {
    format!("sampled_gpio_bb{b:03}")
}
fn bit(b: usize, i: u32) -> String {
    format!("{}_b{i:02}", sample(b))
}
fn reach(region: &str, b: usize) -> String {
    format!("reach_{region}_bb{b:03}")
}
fn edge(region: &str, a: usize, b: usize) -> String {
    format!("edge_{region}_bb{a:03}_bb{b:03}")
}
fn selected(mask: u32) -> impl Iterator<Item = u32> {
    (0..32).filter(move |&i| mask & (1 << i) != 0)
}
fn state_code(name: &str) -> String {
    format!("SS_{}", identifier(name).to_ascii_uppercase())
}
fn storage(n: &str, width: u32) -> String {
    let n = semantic(n);
    if width < 32 {
        format!("{n}_storage")
    } else {
        n
    }
}
pub(crate) enum Assignments<'a> {
    Edges,
    Definitions(&'a DefinitionWrites),
    Proven(&'a crate::edge_model::ProvenWrites<'a>),
}
pub(crate) struct Design<'a> {
    ssa: &'a Model,
    widths: Widths,
    semantic_bits: Map<String, u32>,
    pins: Map<usize, u32>,
    graphs: Vec<Graph<'a>>,
    codes: Vec<(String, usize)>,
    samples: Set<usize>,
    writes: Map<(usize, usize), Vec<&'a Write>>,
    effects: Map<usize, Vec<(OpKind, Id)>>,
}
impl<'a> Design<'a> {
    pub(crate) fn has_effects(&self, block: usize) -> bool {
        self.effects.contains_key(&block)
    }
    pub(crate) fn new(
        ssa: &'a Model,
        registers: &Map<String, serde_json::Number>,
        regions: &'a [ReachRegion],
        writes: &'a [Write],
        blocks: &[IrBlock],
    ) -> Result<Self> {
        let mut widths = Widths::new();
        for (f, w) in registers {
            let n: BigUint = w
                .to_string()
                .parse()
                .map_err(|_| format!("{f}: invalid width {w}"))?;
            if n.is_zero() {
                return Err(format!("{f}: invalid width {w}"));
            }
            widths.insert(f.clone(), n);
        }
        let semantic_bits = widths::semantic(ssa, &widths)?;
        let pins = widths::sampled(ssa, writes, &widths)?;
        let graphs = regions.iter().map(Graph::new).collect::<Result<_>>()?;
        let samples: Set<_> = regions.iter().filter_map(|r| r.start_sample).collect();
        let mut codes = vec![("ENTRY".into(), 0)];
        codes.extend(
            samples
                .iter()
                .enumerate()
                .map(|(i, b)| (format!("SAMPLE_BB{b:03}"), i + 1)),
        );
        let mut updates: Map<_, Vec<_>> = Map::new();
        for w in writes.iter().filter(|w| w.expression.is_some()) {
            updates
                .entry((w.source_block, w.target_block))
                .or_default()
                .push(w)
        }
        let args: Map<_, _> = ssa
            .gpio_arguments
            .iter()
            .map(|&(b, k, i)| ((b, k), i))
            .collect();
        let mut effects = Map::new();
        for b in blocks {
            let mut pins = Vec::new();
            for op in &b.ops {
                if matches!(
                    op.kind,
                    OpKind::GpioMask
                        | OpKind::GpioWrite
                        | OpKind::GpioSet
                        | OpKind::GpioClearN
                        | OpKind::GpioDirSet
                        | OpKind::GpioDirClear
                ) {
                    let id = *args
                        .get(&(b.id, pins.len()))
                        .ok_or_else(|| format!("missing GPIO semantic argument BB{:03}", b.id))?;
                    pins.push((op.kind, id));
                }
            }
            if !pins.is_empty() {
                effects.insert(b.id, pins);
            }
        }
        Ok(Self {
            ssa,
            widths,
            semantic_bits,
            pins,
            graphs,
            codes,
            samples,
            writes: updates,
            effects,
        })
    }
    fn declarations(&self, s: &mut String, pruned: &Set<&str>) {
        s.push_str("`timescale 1ns/1ps\n\nmodule bio2rtl_generated (\n    input logic clk,\n    input logic reset,\n    input logic [31:0] gpio_in,\n");
        for n in &self.ssa.liveins {
            writeln!(s, "    input logic [31:0] livein_{},", identifier(n)).unwrap()
        }
        s.push_str("    output logic [31:0] gpio_out,\n    output logic [31:0] gpio_oe\n);\n\n");
        let state_width = usize::BITS - (self.codes.len().max(2) - 1).leading_zeros();
        writeln!(
            s,
            "logic [{}:0] sample_state;\nlogic [{}:0] sample_state_next;\n",
            state_width - 1,
            state_width - 1
        )
        .unwrap();
        for (name, i) in &self.codes {
            writeln!(
                s,
                "localparam logic [{}:0] {} = {state_width}'d{i};",
                state_width - 1,
                state_code(name)
            )
            .unwrap()
        }
        s.push_str("\nlogic [6:0] fsm_state;\n\n");
        for (&b, &mask) in &self.pins {
            let sampled = sample(b);
            let mut expr = "32'd0".to_owned();
            for i in selected(mask) {
                let n = bit(b, i);
                writeln!(s, "logic {n};").unwrap();
                write!(expr, " | ({{{{31{{1'b0}}}}, {n}}} << 32'd{i})").unwrap();
            }
            writeln!(s, "logic [31:0] {sampled};\nassign {sampled} = {expr};").unwrap()
        }
        s.push('\n');
        for (f, width) in &self.widths {
            let n = register(f);
            let msb = width - 1u8;
            writeln!(s, "logic [{msb}:0] {n};").unwrap();
            if pruned.contains(f.as_str()) {
                writeln!(s, "assign {n} = {width}'d0;").unwrap();
            }
            writeln!(s, "logic [{msb}:0] {n}_next;").unwrap()
        }
        s.push('\n');
        for (f, &width) in &self.semantic_bits {
            let n = semantic(f);
            if width < 32 {
                let store = storage(f, width);
                writeln!(s,"logic [{}:0] {store};\nlogic [31:0] {n};\nassign {n} = {{{{{}{{1'b0}}}}, {store}}};",width-1,32-width).unwrap();
            } else {
                writeln!(s, "logic [31:0] {n};").unwrap()
            }
            writeln!(s, "logic [31:0] {n}_next;").unwrap()
        }
        s.push_str("\nlogic [31:0] gpio_data;\nlogic [31:0] gpio_data_next;\nlogic [31:0] gpio_direction;\nlogic [31:0] gpio_direction_next;\nlogic [31:0] gpio_mask;\nlogic [31:0] gpio_mask_next;\n\nassign gpio_out = gpio_data;\nassign gpio_oe = gpio_direction;\n\n");
        for (name, _) in &self.codes {
            let active = format!("active_{}", identifier(name).to_ascii_lowercase());
            writeln!(
                s,
                "logic {active};\nassign {active} = (sample_state == {});",
                state_code(name)
            )
            .unwrap()
        }
        s.push('\n');
    }
    fn connections(&self, s: &mut String) -> Result<()> {
        for g in &self.graphs {
            for &b in &g.region.blocks {
                writeln!(s, "logic {};", reach(&g.token, b)).unwrap()
            }
            for e in &g.region.edges {
                writeln!(s, "logic {};", edge(&g.token, e.source, e.target)).unwrap()
            }
        }
        s.push('\n');
        for g in &self.graphs {
            let r = g.region;
            if r.start_sample.is_none() {
                writeln!(s, "assign {} = {};", reach(&g.token, g.entry), g.active).unwrap()
            }
            for &b in &r.blocks {
                if r.start_sample.is_none() && b == g.entry {
                    continue;
                }
                let incoming = g
                    .incoming
                    .get(&b)
                    .ok_or_else(|| format!("{}: BB{b:03} has no incoming edge", r.name))?;
                writeln!(
                    s,
                    "assign {} = {};",
                    reach(&g.token, b),
                    incoming.join(" | ")
                )
                .unwrap()
            }
            for e in &r.edges {
                let predicate = match e.kind {
                    EdgeKind::Goto => "1'b1".into(),
                    EdgeKind::True => values::condition(self.ssa, e.source, &self.widths, g)?,
                    EdgeKind::False => format!(
                        "!({})",
                        values::condition(self.ssa, e.source, &self.widths, g)?
                    ),
                };
                writeln!(
                    s,
                    "assign {} = {} & ({predicate});",
                    edge(&g.token, e.source, e.target),
                    g.source(e.source)
                )
                .unwrap()
            }
            s.push('\n');
        }
        Ok(())
    }
    fn assign<'e>(
        &self,
        s: &mut String,
        graph: &Graph,
        guard: String,
        writes: impl Iterator<Item = (&'e str, &'e crate::edge_model::Expr)>,
    ) -> Result<()> {
        writeln!(s, "    if ({guard}) begin").unwrap();
        for (family, expression) in writes {
            let value = values::render(Term::Register(expression), self.ssa, &self.widths, graph)?;
            writeln!(s, "        {}_next = {value};", register(family)).unwrap();
        }
        s.push_str("    end\n");
        Ok(())
    }
    fn updates(&self, s: &mut String, assignments: Assignments) -> Result<()> {
        s.push_str("always_comb begin\n    sample_state_next = sample_state;\n");
        for family in self.widths.keys() {
            let n = register(family);
            writeln!(s, "    {n}_next = {n};").unwrap()
        }
        for family in &self.ssa.semantic_states {
            let n = semantic(family);
            writeln!(s, "    {n}_next = {n};").unwrap()
        }
        s.push_str("    gpio_data_next = gpio_data;\n    gpio_direction_next = gpio_direction;\n    gpio_mask_next = gpio_mask;\n\n");
        for g in &self.graphs {
            for e in &g.region.edges {
                if self.samples.contains(&e.target) {
                    writeln!(s,"    if ({}) begin\n        sample_state_next = SS_SAMPLE_BB{:03};\n    end",g.edge_signal(e.source,e.target),e.target).unwrap()
                }
            }
        }
        s.push('\n');
        for g in &self.graphs {
            if let Assignments::Proven(plan) = assignments {
                let mut edges = g.edges.iter().peekable();
                for &b in &g.blocks {
                    if let Some(rows) = plan.blocks.get(&b) {
                        self.assign(s, g, reach(&g.token, b), rows.iter().copied())?;
                    }
                    while let Some(e) = edges.next_if(|e| e.source == b) {
                        if let Some(rows) = plan.edges.get(&(e.source, e.target)) {
                            self.assign(
                                s,
                                g,
                                edge(&g.token, e.source, e.target),
                                rows.iter().copied(),
                            )?;
                        }
                    }
                }
            } else if let Assignments::Definitions(definitions) = assignments {
                for b in &g.blocks {
                    if let Some(writes) = definitions.get(b) {
                        self.assign(
                            s,
                            g,
                            reach(&g.token, *b),
                            writes.iter().map(|(f, e)| (f.as_str(), e)),
                        )?;
                    }
                }
            } else if let Some(ir) = &g.folded {
                for e in &g.region.edges {
                    if let Some(writes) = self.writes.get(&(e.source, e.target)) {
                        for w in writes {
                            self.assign(
                                s,
                                g,
                                ir.edge(e.source, e.target).to_owned(),
                                std::iter::once((
                                    w.family.as_str(),
                                    w.expression.as_ref().unwrap(),
                                )),
                            )?;
                        }
                    }
                }
            } else {
                for e in &g.edges {
                    if let Some(writes) = self.writes.get(&(e.source, e.target)) {
                        self.assign(
                            s,
                            g,
                            edge(&g.token, e.source, e.target),
                            writes
                                .iter()
                                .map(|w| (w.family.as_str(), w.expression.as_ref().unwrap())),
                        )?;
                    }
                }
            }
        }
        s.push('\n');
        for (n, d) in self
            .ssa
            .semantic_state_definitions
            .iter()
            .collect::<Map<_, _>>()
        {
            for &(p, i) in &d.incoming {
                let Ok(p) = usize::try_from(p) else { continue };
                for g in &self.graphs {
                    if g.pairs.contains(&(p, d.block_id)) {
                        let v = values::render(Term::Ssa(i), self.ssa, &self.widths, g)?;
                        writeln!(
                            s,
                            "    if ({}) begin\n        {}_next = {v};\n    end",
                            g.edge_signal(p, d.block_id),
                            semantic(n)
                        )
                        .unwrap();
                    }
                }
            }
        }
        s.push('\n');
        for g in &self.graphs {
            for &b in &g.blocks {
                let Some(effects) = self.effects.get(&b) else {
                    continue;
                };
                let gate = if let Some(ir) = &g.folded {
                    ir.block(b).to_owned()
                } else if g.region.start_sample == Some(b) {
                    g.active.clone()
                } else {
                    reach(&g.token, b)
                };
                writeln!(s, "    if ({gate}) begin").unwrap();
                for &(k, i) in effects {
                    let v = values::render(Term::Ssa(i), self.ssa, &self.widths, g)?;
                    let assignment = match k {
                        OpKind::GpioMask => format!("gpio_mask_next = {v}"),
                        OpKind::GpioWrite => format!(
                            "gpio_data_next = (gpio_data_next & ~gpio_mask_next) | ({v} & gpio_mask_next)"
                        ),
                        OpKind::GpioSet => {
                            format!("gpio_data_next = gpio_data_next | ({v} & gpio_mask_next)")
                        }
                        OpKind::GpioClearN => {
                            format!("gpio_data_next = gpio_data_next & ({v} | ~gpio_mask_next)")
                        }
                        OpKind::GpioDirSet => format!(
                            "gpio_direction_next = gpio_direction_next | ({v} & gpio_mask_next)"
                        ),
                        OpKind::GpioDirClear => format!(
                            "gpio_direction_next = gpio_direction_next & ~({v} & gpio_mask_next)"
                        ),
                        _ => unreachable!(),
                    };
                    writeln!(s, "        {assignment};").unwrap()
                }
                s.push_str("    end\n");
            }
        }
        s.push_str("end\n\n");
        Ok(())
    }
    fn sequential(&self, s: &mut String, pruned: &Set<&str>) {
        s.push_str("always_comb begin\n    fsm_state = 7'd0;\n    case (sample_state)\n");
        for b in &self.samples {
            writeln!(s, "        SS_SAMPLE_BB{b:03}: fsm_state = 7'd{b};").unwrap()
        }
        s.push_str("        default: fsm_state = 7'd0;\n    endcase\nend\n\nalways_ff @(posedge clk) begin\n    if (reset) begin\n        sample_state <= SS_ENTRY;\n");
        for (&b, &mask) in &self.pins {
            for i in selected(mask) {
                writeln!(s, "        {} <= 1'b0;", bit(b, i)).unwrap()
            }
        }
        for (f, w) in &self.widths {
            if !pruned.contains(f.as_str()) {
                writeln!(s, "        {} <= {w}'d0;", register(f)).unwrap()
            } else if !s.ends_with("\n\n") {
                s.push('\n');
            }
        }
        for (f, &w) in &self.semantic_bits {
            writeln!(s, "        {} <= {w}'d0;", storage(f, w)).unwrap()
        }
        s.push_str("        gpio_data <= 32'd0;\n        gpio_direction <= 32'd0;\n        gpio_mask <= 32'hFFFF_FFFF;\n    end else begin\n");
        for (&b, &mask) in &self.pins {
            writeln!(
                s,
                "        if (sample_state_next == SS_SAMPLE_BB{b:03}) begin"
            )
            .unwrap();
            for i in selected(mask) {
                writeln!(s, "            {} <= gpio_in[{i}];", bit(b, i)).unwrap()
            }
            s.push_str("        end\n");
        }
        s.push_str("        sample_state <= sample_state_next;\n");
        for f in self.widths.keys() {
            let n = register(f);
            if !pruned.contains(f.as_str()) {
                writeln!(s, "        {n} <= {n}_next;").unwrap()
            } else if !s.ends_with("\n\n") {
                s.push('\n');
            }
        }
        for (f, &w) in &self.semantic_bits {
            let n = semantic(f);
            let slice = if w < 32 {
                format!("[{}:0]", w - 1)
            } else {
                String::new()
            };
            writeln!(s, "        {} <= {n}_next{slice};", storage(f, w)).unwrap()
        }
        s.push_str("        gpio_data <= gpio_data_next;\n        gpio_direction <= gpio_direction_next;\n        gpio_mask <= gpio_mask_next;\n    end\nend\n\nendmodule\n");
    }
    pub(crate) fn render(&self, pruned: &Set<&str>, assignments: Assignments) -> Result<String> {
        let mut text = String::new();
        self.declarations(&mut text, pruned);
        if self.graphs.first().is_some_and(|g| g.folded.is_some()) {
            self.folded_connections(&mut text)?;
        } else {
            self.connections(&mut text)?;
        }
        self.updates(&mut text, assignments)?;
        self.sequential(&mut text, pruned);
        Ok(text)
    }
}
