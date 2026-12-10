//! Lower the reconnected cuts with the existing word-expression RTL emitter.
//! The first module is a combinational proof boundary. The wrapper makes the
//! old-value publication and the simultaneous register bank explicit.
use super::{DATA, Expr, Graph, OE, SAMPLE, WORDS, cuts::Circuits};
use std::{collections::BTreeMap, fmt::Write};

impl Circuits {
    pub(crate) fn rtl(&self) -> String {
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
        v.push_str("endmodule\nmodule bio_sampled(input clk, restart, sample_enable, input [31:0] sampled_gpio, output reg [31:0] pad_data, pad_oe);\nreg [607:0] state; wire [607:0] next_state;\nbio_cut_step evaluate({sampled_gpio,state},next_state);\nalways @(posedge clk) begin\n  if (restart) begin\n");
        for s in &self.storage {
            writeln!(
                v,
                "    state[{} +: 32] <= 32'h{:08x};",
                32 * s.word,
                s.initial
            )
            .unwrap();
        }
        for (name, r) in [("pad_data", DATA), ("pad_oe", OE)] {
            let s = self
                .storage
                .iter()
                .find(|s| s.word == r)
                .expect("sampled pad root");
            writeln!(v, "    {name} <= 32'h{:08x};", s.initial).unwrap();
        }
        writeln!(v,"  end else if (sample_enable) begin\n    pad_data <= state[{} +: 32];\n    pad_oe <= state[{} +: 32];\n    state <= next_state;\n  end\nend\nendmodule",32*DATA,32*OE).unwrap();
        v
    }
}
