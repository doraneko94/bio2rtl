//! Bind the live cone of an initialized sample transfer to shared word operators.
//! Values used on the last read edge can share a register with that edge's result.
use super::{DATA, Expr, OE, SAMPLE, cuts::Circuits};
use crate::word_updates::expressions::binary_rtl;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

fn inputs(e: &Expr) -> Vec<usize> {
    match *e {
        Expr::Binary(_, a, b) => vec![a, b],
        Expr::Select(c, t, f) => vec![c, t, f],
        _ => vec![],
    }
}

fn bits(count: usize) -> usize {
    (usize::BITS - count.saturating_sub(1).leading_zeros()).max(1) as usize
}

// A combinational decoder. Only the listed phases consume its output.
// Group equal choices to expose shared control and constant data to synthesis.
fn choices(v: &mut String, name: &str, width: usize, index: &str, cases: &[(usize, String)]) {
    let mut groups = BTreeMap::<&str, Vec<usize>>::new();
    for (i, expr) in cases {
        groups.entry(expr.as_str()).or_default().push(*i);
    }
    let default = groups
        .iter()
        .max_by_key(|(_, indices)| indices.len())
        .map_or("0", |(s, _)| *s);
    if groups.len() <= 1 {
        writeln!(v, "wire [{}:0] {name} = {default};", width - 1).unwrap();
        return;
    }
    writeln!(
        v,
        "reg [{}:0] {name}; always @* begin case ({index})",
        width - 1
    )
    .unwrap();
    for (expr, indices) in groups {
        if expr != default {
            let labels = indices
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(",");
            writeln!(v, "{labels}: {name} = {expr};").unwrap();
        }
    }
    writeln!(v, "default: {name} = {default}; endcase end").unwrap();
}

#[derive(serde::Serialize)]
struct Stage {
    node: usize,
    slot: usize,
    op: &'static str,
    args: Vec<usize>,
}

struct Binding {
    stages: Vec<Stage>,
    nets: Vec<String>,
    slots: usize,
}

fn bind(graph: &super::Graph, roots: &mut BTreeMap<usize, usize>) -> Binding {
    let mut aliases: Vec<usize> = Vec::new();
    // Remove full-width masks introduced at cut boundaries. Resolve transitively
    // before computing lifetimes; never reassociate the feedback arithmetic.
    for (i, n) in graph.nodes.iter().enumerate() {
        let id = match *n {
            Expr::Binary("and", a, b)
                if matches!(graph.nodes[aliases[b]], Expr::Constant(u32::MAX)) =>
            {
                aliases[a]
            }
            Expr::Binary("and", a, b)
                if matches!(graph.nodes[aliases[a]], Expr::Constant(u32::MAX)) =>
            {
                aliases[b]
            }
            _ => i,
        };
        aliases.push(id);
    }
    for id in roots.values_mut() {
        *id = aliases[*id];
    }
    let mut live: BTreeSet<usize> = roots.values().copied().collect();
    let mut uses = BTreeMap::new();
    for &id in roots.values() {
        uses.insert(id, usize::MAX);
    }
    for i in (0..graph.nodes.len()).rev() {
        if live.contains(&i) {
            for arg in inputs(&graph.nodes[i]) {
                let id = aliases[arg];
                live.insert(id);
                uses.entry(id).or_insert(i);
            }
        }
    }
    let mut free = BTreeSet::new();
    let mut slots = 0;
    let mut binding = BTreeMap::new();
    let mut stages = Vec::new();
    let mut nets = vec![String::new(); graph.nodes.len()];
    for i in live {
        let node = &graph.nodes[i];
        nets[i] = match *node {
            Expr::Constant(c) => format!("32'h{c:08x}"),
            Expr::Register(SAMPLE) => "snapshot".into(),
            Expr::Register(r) => format!("state{r}"),
            _ => {
                let args: Vec<_> = inputs(node).iter().map(|&id| aliases[id]).collect();
                for id in &args {
                    if uses[id] == i
                        && let Some(&slot) = binding.get(id)
                    {
                        free.insert(slot);
                    }
                }
                let slot = free.pop_first().unwrap_or_else(|| {
                    slots += 1;
                    slots - 1
                });
                let op = match *node {
                    Expr::Binary(op, ..) => op,
                    Expr::Select(..) => "select",
                    _ => unreachable!(),
                };
                stages.push(Stage {
                    node: i,
                    slot,
                    op,
                    args,
                });
                binding.insert(i, slot);
                format!("tmp{slot}")
            }
        };
    }
    Binding {
        stages,
        nets,
        slots,
    }
}

impl Circuits {
    pub(crate) fn scheduled_rtl(
        &self,
        period: u32,
        async_reset: bool,
        released_pads: bool,
    ) -> Result<(String, Value), String> {
        let (graph, _, mut roots) = self.circuit_graph();
        let Binding {
            stages,
            nets,
            slots,
        } = bind(&graph, &mut roots);
        let count = stages.len();
        if count + 2 > period as usize {
            return Err(format!(
                "UNSUPPORTED: shared word datapath needs {} clocks between samples; project allows {period}",
                count + 2
            ));
        }
        let w = bits(count + 1);
        let mut v = format!(
            "module bio_sampled(input clk,restart,sample_enable,input [31:0] sampled_gpio,output reg [31:0] pad_data,pad_oe);\nreg active; reg [{}:0] phase; reg [31:0] snapshot;\n",
            w - 1
        );
        for s in &self.storage {
            writeln!(v, "reg [31:0] state{};", s.word).unwrap();
        }
        for i in 0..slots {
            writeln!(v, "reg [31:0] tmp{i};").unwrap();
        }
        let ops: BTreeSet<_> = stages.iter().map(|s| s.op).collect();
        emit_operators(&mut v, &ops, &stages, &nets);
        let edge = if async_reset {
            "posedge clk or posedge restart"
        } else {
            "posedge clk"
        };
        for slot in 0..slots {
            let writes = stages
                .iter()
                .enumerate()
                .filter(|(_, s)| s.slot == slot)
                .map(|(step, s)| (step, format!("result_{}", s.op)))
                .collect::<Vec<_>>();
            choices(&mut v, &format!("write{slot}"), 32, "phase", &writes);
            let enables = stages
                .iter()
                .enumerate()
                .map(|(step, s)| (step, format!("1'b{}", u8::from(s.slot == slot))))
                .collect::<Vec<_>>();
            choices(&mut v, &format!("enable{slot}"), 1, "phase", &enables);
            writeln!(v,"always @({edge}) if (restart) tmp{slot} <= 0; else if (active && phase < {count} && enable{slot}) tmp{slot} <= write{slot};").unwrap();
        }
        writeln!(
            v,
            "always @({edge}) begin if (restart) begin\nphase<=0; active<=0; snapshot<=0;"
        )
        .unwrap();
        for s in &self.storage {
            writeln!(v, "state{} <= 32'h{:08x};", s.word, s.initial).unwrap();
            for (reg, word) in [("pad_data", DATA), ("pad_oe", OE)] {
                if s.word == word {
                    writeln!(
                        v,
                        "{reg} <= 32'h{:08x};",
                        if released_pads { 0 } else { s.initial }
                    )
                    .unwrap();
                }
            }
        }
        writeln!(v,"end else if (!active && sample_enable) begin\nsnapshot<=sampled_gpio; pad_data<=state{DATA}; pad_oe<=state{OE}; phase<=0; active<=1;\nend else if (active && phase=={count}) begin\nactive<=0;").unwrap();
        for (&word, &id) in &roots {
            writeln!(v, "state{word} <= {};", nets[id]).unwrap();
        }
        v.push_str("end else if (active) phase<=phase+1'b1;\nend\nendmodule\n");
        let seed: BTreeMap<_, _> = self.storage.iter().map(|s| (s.word, s.initial)).collect();
        let record = json!({"schema":"bio2rtl-word-schedule-v1","source_node_count":graph.nodes.len(),"roots":roots,"seeds":seed,"stages":stages,"operators":ops,"temporary_words":slots,"operator_clocks":count,"minimum_strobe_spacing":count+2,"project_period":period,"commit_after_accept":count+1});
        Ok((v, record))
    }
}

fn emit_operators(v: &mut String, ops: &BTreeSet<&str>, stages: &[Stage], nets: &[String]) {
    for op in ops {
        let mut ports = Vec::new();
        for j in 0..if *op == "select" { 3 } else { 2 } {
            let port = format!("{op}_in{j}");
            let cases = stages
                .iter()
                .enumerate()
                .filter(|(_, s)| s.op == *op)
                .map(|(step, s)| (step, nets[s.args[j]].clone()))
                .collect::<Vec<_>>();
            choices(v, &port, 32, "phase", &cases);
            ports.push(port);
        }
        let expr = if *op == "select" {
            format!("{} ? {} : {}", ports[0], ports[1], ports[2])
        } else {
            binary_rtl(op, &ports[0], &ports[1])
        };
        writeln!(v, "wire [31:0] result_{op} = {expr};").unwrap();
    }
}
