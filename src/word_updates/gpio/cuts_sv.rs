//! Lower the reconnected cuts with the existing word-expression RTL emitter.
//! The first module is a combinational proof boundary. The wrapper makes the
//! old-value publication and the simultaneous register bank explicit.
use super::{DATA, Expr, Graph, OE, SAMPLE, WORDS, cuts::Circuits};
use std::{collections::BTreeMap, fmt::Write};

type Nodes = BTreeMap<usize, usize>;

impl Circuits {
    pub(super) fn circuit_graph(&self) -> (Graph, Nodes, Nodes) {
        let mut graph = Graph::default();
        let mut ids = BTreeMap::new();
        for (&id, n) in &self.nets {
            let rhs = match (n.op, n.inputs.as_slice()) {
                ("literal", []) => graph.constant(n.value.unwrap()),
                ("previous", []) => graph.add(Expr::Register(n.value.unwrap() as u8)),
                ("sample", []) => graph.add(Expr::Register(SAMPLE)),
                ("select", [c, a, b]) => graph.select(ids[c], ids[a], ids[b]),
                (op, [a, b]) => graph.op(op, ids[a], ids[b]),
                _ => unreachable!("malformed cut in typed compiler output"),
            };
            let mask = graph.constant(n.variable_mask);
            let ones = graph.constant(n.fixed_ones);
            let kept = graph.op("and", rhs, mask);
            ids.insert(id, graph.op("or", kept, ones));
        }
        let mut roots = BTreeMap::new();
        for s in &self.storage {
            // Extracted enables and clears describe the variable bits. The original
            // D bus also carries any fixed bits needed at publication.
            if s.preserve_write_bus {
                roots.insert(s.word, ids[&s.d]);
                continue;
            }
            let old = graph.add(Expr::Register(s.word as u8));
            let mut data = ids[&s.write_data];
            for &(c, polarity) in s.write_when.iter().rev() {
                data = if polarity {
                    graph.select(ids[&c], data, old)
                } else {
                    graph.select(ids[&c], old, data)
                };
            }
            if let Some((c, polarity)) = s.priority_clear {
                let zero = graph.constant(0);
                data = if polarity {
                    graph.select(ids[&c], zero, data)
                } else {
                    graph.select(ids[&c], data, zero)
                };
            }
            roots.insert(s.word, data);
        }
        (graph, ids, roots)
    }

    pub(crate) fn rtl(&self) -> String {
        self.reference_rtl(false, false)
    }
    pub(super) fn reference_rtl(&self, async_reset: bool, released_pads: bool) -> String {
        let (graph, ids, roots) = self.circuit_graph();
        self.emit_graph(graph, ids, roots, async_reset, released_pads)
    }

    /// Discard cut masks that cannot change their operand on any old word or
    /// input. Keep all 32 result bits and slice backwards from the state roots.
    pub(crate) fn simplified_rtl(&self, async_reset: bool) -> String {
        use crate::word_updates::invariant::{ANY, evaluate};
        let (graph, cut_ids, roots) = self.circuit_graph();
        let bounds = evaluate(&graph, &[ANY; 20]);
        let mut simple = Graph::default();
        let mut ids = Vec::<usize>::new();
        for node in &graph.nodes {
            let id = match *node {
                Expr::Binary("and", a, b) if bounds[a].possible & !bounds[b].ones == 0 => ids[a],
                Expr::Binary("and", a, b) if bounds[b].possible & !bounds[a].ones == 0 => ids[b],
                Expr::Binary("or", a, b) if bounds[b].possible & !bounds[a].ones == 0 => ids[a],
                Expr::Binary("or", a, b) if bounds[a].possible & !bounds[b].ones == 0 => ids[b],
                Expr::Binary(op, a, b) => simple.op(op, ids[a], ids[b]),
                Expr::Select(c, t, f) => simple.select(ids[c], ids[t], ids[f]),
                _ => simple.add(node.clone()),
            };
            ids.push(id);
        }
        let roots: Nodes = roots.into_iter().map(|(r, n)| (r, ids[n])).collect();
        let mut live: std::collections::BTreeSet<_> = roots.values().copied().collect();
        for i in (0..simple.nodes.len()).rev() {
            if live.contains(&i) {
                match simple.nodes[i] {
                    Expr::Binary(_, a, b) => live.extend([a, b]),
                    Expr::Select(c, t, f) => live.extend([c, t, f]),
                    _ => (),
                }
            }
        }
        let mut compact = Graph::default();
        let mut index = Nodes::new();
        for n in live {
            let expr = match simple.nodes[n] {
                Expr::Binary(op, a, b) => Expr::Binary(op, index[&a], index[&b]),
                Expr::Select(c, t, f) => Expr::Select(index[&c], index[&t], index[&f]),
                ref leaf => leaf.clone(),
            };
            index.insert(n, compact.add(expr));
        }
        let roots = roots.into_iter().map(|(r, n)| (r, index[&n])).collect();
        let cuts = cut_ids
            .into_iter()
            .filter_map(|(c, n)| index.get(&ids[n]).map(|&v| (c, v)))
            .collect();
        self.emit_graph(compact, cuts, roots, async_reset, false)
    }

    fn emit_graph(
        &self,
        graph: Graph,
        ids: Nodes,
        roots: Nodes,
        async_reset: bool,
        released_pads: bool,
    ) -> String {
        let mut v = String::from(
            "module bio_cut_step(input [639:0] old_and_input, output [607:0] next_state);\n",
        );
        graph.emit_nodes(&mut v, |r| {
            format!("old_and_input[{} +: 32]", 32 * usize::from(r))
        });
        // Candidate correspondence for partitioned verification. The checker
        // proves each pair before it can become a shared symbolic boundary.
        for (cut, lowered) in ids {
            writeln!(v, "// word-cut {cut} n{lowered}").unwrap();
        }
        for r in 0..WORDS {
            let rhs = roots
                .get(&r)
                .map_or("32'b0".to_string(), |id| format!("n{id}"));
            writeln!(v, "assign next_state[{} +: 32] = {rhs};", 32 * r).unwrap();
        }
        v.push_str("endmodule\nmodule bio_sampled(input clk, restart, sample_enable, input [31:0] sampled_gpio, output reg [31:0] pad_data, pad_oe);\nreg [607:0] state; wire [607:0] next_state;\nbio_cut_step evaluate({sampled_gpio,state},next_state);\n");
        let edge = if async_reset {
            "posedge clk or posedge restart"
        } else {
            "posedge clk"
        };
        writeln!(v, "always @({edge}) begin\n  if (restart) begin").unwrap();
        if async_reset {
            // Specify all lanes in a single async reset assignment. Some older
            // synthesizers otherwise infer independent set/reset controls for
            // the entire vector, including words outside the live projection.
            let seeds: BTreeMap<_, _> = self.storage.iter().map(|s| (s.word, s.initial)).collect();
            let seed = (0..WORDS)
                .rev()
                .map(|r| format!("{:08x}", seeds.get(&r).copied().unwrap_or(0)))
                .collect::<String>();
            writeln!(v, "    state <= {}'h{seed};", 32 * WORDS).unwrap();
        } else {
            for s in &self.storage {
                writeln!(
                    v,
                    "    state[{} +: 32] <= 32'h{:08x};",
                    32 * s.word,
                    s.initial
                )
                .unwrap();
            }
        }
        for (name, r) in [("pad_data", DATA), ("pad_oe", OE)] {
            let s = self
                .storage
                .iter()
                .find(|s| s.word == r)
                .expect("sampled pad root");
            writeln!(
                v,
                "    {name} <= 32'h{:08x};",
                if released_pads { 0 } else { s.initial }
            )
            .unwrap();
        }
        writeln!(v,"  end else if (sample_enable) begin\n    pad_data <= state[{} +: 32];\n    pad_oe <= state[{} +: 32];\n    state <= next_state;\n  end\nend\nendmodule",32*DATA,32*OE).unwrap();
        v
    }
}
