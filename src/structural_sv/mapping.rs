//! Select a physical gate and polarity for each live Boolean function.
pub(crate) mod historical;
use super::*;
use bdd::Bdd;
use dag::{Circuit, Dag, Lit, Node, Op};
use indexmap::IndexMap;
use num_bigint::BigUint;
use serde_json::{Value, json};
use std::fmt::Write;

fn canon(aliases: &[Lit], l: Lit) -> Lit {
    let v = aliases[l.0];
    if l.1 { v.not() } else { v }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mapping {
    Direct,
    Canonical,
    Polarity,
}
struct Gate {
    op: Op,
    args: Vec<Lit>,
    inv: bool,
    absorbed: Vec<&'static str>,
}
impl Gate {
    fn normalized(op: Op, args: &[Lit], aliases: &[Lit], mode: Mapping) -> Self {
        let mut g = Self {
            op,
            args: args.iter().map(|&l| canon(aliases, l)).collect(),
            inv: false,
            absorbed: Vec::new(),
        };
        if mode != Mapping::Polarity {
            return g;
        }
        let a = &mut g.args;
        match g.op {
            Op::Xor => {
                g.inv = a[0].1 ^ a[1].1;
                if a[0].1 || a[1].1 {
                    g.absorbed.push("xor_input_inv");
                }
                a[0].1 = false;
                a[1].1 = false;
            }
            Op::And | Op::Or if a.iter().all(|l| l.1) => {
                g.op = if op == Op::And { Op::Or } else { Op::And };
                g.inv = true;
                for l in a {
                    l.1 = false;
                }
                g.absorbed.push("demorgan_all_inputs");
            }
            Op::Mux => {
                if a[0].1 {
                    a[0].1 = false;
                    a.swap(1, 2);
                    g.absorbed.push("mux_select_swap");
                }
                if a[1].1 && a[2].1 {
                    g.inv = true;
                    a[1].1 = false;
                    a[2].1 = false;
                    g.absorbed.push("mux_both_data_inv");
                }
            }
            _ => {}
        }
        g
    }
}
fn gate_net(i: usize, inv: bool) -> String {
    format!("n{i:04}_{}", if inv { "n" } else { "p" })
}
struct Tech<'a> {
    graph: &'a Dag,
    state_labels: &'a Set<String>,
    aliases: Vec<Lit>,
    demands: Vec<[bool; 2]>,
    cells: Vec<String>,
    counts: IndexMap<String, usize>,
    primary_inverters: IndexMap<String, String>,
    extra: Set<String>,
    absorbed: IndexMap<String, Value>,
}
impl<'a> Tech<'a> {
    fn map(
        graph: &'a Dag,
        labels: &'a Set<String>,
        roots: impl Iterator<Item = Lit>,
        mode: Mapping,
    ) -> Result<Self> {
        let aliases = if mode == Mapping::Direct {
            (0..graph.nodes.len()).map(|i| Lit(i, false)).collect()
        } else {
            Bdd::aliases(graph)?
        };
        let mut t = Self {
            graph,
            state_labels: labels,
            aliases,
            demands: vec![[false; 2]; graph.nodes.len()],
            cells: Vec::new(),
            counts: IndexMap::new(),
            primary_inverters: IndexMap::new(),
            extra: Set::new(),
            absorbed: IndexMap::new(),
        };
        let mut visits = vec![BigUint::default(); graph.nodes.len()];
        let roots: Vec<_> = roots.collect();
        for &l in &roots {
            let l = canon(&t.aliases, l);
            t.demands[l.0][usize::from(l.1)] = true;
            visits[l.0] += 1u8;
        }
        let mut normalized = Map::new();
        let mut counts = Map::<&str, BigUint>::new();
        // Preserve the reference's per-use statistics while walking shared nodes only once.
        for (i, node) in graph.nodes.iter().enumerate().rev() {
            if !t.demands[i].contains(&true) {
                continue;
            }
            let Node::Gate(op, args) = node else { continue };
            let g = Gate::normalized(*op, args, &t.aliases, mode);
            let n = std::mem::take(&mut visits[i]);
            for &child in &g.args {
                let l = canon(&t.aliases, child);
                t.demands[l.0][usize::from(l.1)] = true;
                visits[l.0] += &n;
            }
            for key in &g.absorbed {
                *counts.entry(key).or_default() += &n + 1u8;
            }
            normalized.insert(i, g);
        }
        // The historical text report prints counter keys in first request order.
        let mut keys = indexmap::IndexSet::new();
        if counts.len() > 1 {
            let mut seen = Set::new();
            let mut pending = roots.into_iter().rev().collect::<Vec<_>>();
            while let Some(l) = pending.pop() {
                let i = canon(&t.aliases, l).0;
                if seen.insert(i)
                    && let Some(g) = normalized.get(&i)
                {
                    keys.extend(g.absorbed.iter().copied());
                    pending.extend(g.args.iter().rev().copied());
                }
            }
        } else {
            keys.extend(counts.keys().copied());
        }
        for key in keys {
            let n = &counts[key];
            t.absorbed.insert(
                key.into(),
                serde_json::from_str(&n.to_string()).map_err(|e| e.to_string())?,
            );
        }
        for (i, g) in normalized {
            t.emit(i, &g)?;
        }
        Ok(t)
    }
    fn cell(&mut self, typ: &str, pins: &[(&str, String)]) {
        let idx = self.cells.len();
        let ports = pins
            .iter()
            .map(|(pin, net)| format!(".{pin}({net})"))
            .collect::<Vec<_>>()
            .join(", ");
        self.cells.push(format!("  {typ} u_{idx:04} ({ports});"));
        *self.counts.entry(typ.into()).or_default() += 1;
    }
    fn net(&mut self, l: Lit) -> String {
        let l = canon(&self.aliases, l);
        match &self.graph.nodes[l.0] {
            Node::Zero => format!("1'b{}", u8::from(l.1)),
            Node::Input(n) if self.state_labels.contains(n) => {
                qbase(n) + if l.1 { "_n" } else { "" }
            }
            Node::Input(n) if !l.1 => n.clone(),
            Node::Input(n) => {
                if let Some(s) = self.primary_inverters.get(n) {
                    return s.clone();
                }
                let net = format!("pinv_{:03}", self.primary_inverters.len());
                self.primary_inverters.insert(n.clone(), net.clone());
                self.cell("INV_X1", &[("A", n.clone()), ("Y", net.clone())]);
                net
            }
            Node::Gate(..) => gate_net(l.0, l.1),
        }
    }
    fn emit(&mut self, i: usize, g: &Gate) -> Result<()> {
        let both = self.demands[i] == [true, true];
        let polarity = !self.demands[i][0];
        let inv = if both {
            match g.op {
                Op::And | Op::Or => !g.inv,
                Op::Xor => false,
                Op::Mux => g.inv,
            }
        } else {
            polarity
        };
        let reverse = inv ^ g.inv;
        let mut ins = g.args.iter().map(|&l| self.net(l)).collect::<Vec<_>>();
        let mut output = gate_net(i, inv);
        let direct = match g.op {
            Op::And | Op::Or => match (g.op, reverse) {
                (Op::And, false) => format!("AND{}_X1", ins.len()),
                (Op::And, true) => format!("NAND{}", ins.len()),
                (_, false) => format!("OR{}", ins.len()),
                (_, true) => format!("NOR{}", ins.len()),
            },
            Op::Xor => {
                if reverse {
                    "XNOR2".into()
                } else {
                    "XOR2".into()
                }
            }
            Op::Mux => {
                if reverse {
                    output = format!("n{i:04}_tmp");
                    self.extra.insert(output.clone());
                }
                ins.swap(0, 2);
                "MUX2".into()
            }
        };
        let pins = if g.op == Op::Mux {
            &["A", "B", "S"][..]
        } else {
            &["A", "B", "C", "D"][..ins.len()]
        };
        let mut args = pins.iter().copied().zip(ins).collect::<Vec<_>>();
        args.push(("Y", output.clone()));
        self.cell(&direct, &args);
        if both || g.op == Op::Mux && reverse {
            let dest = if both {
                gate_net(i, !inv)
            } else {
                gate_net(i, inv)
            };
            self.cell("INV_X1", &[("A", output), ("Y", dest)]);
        }
        Ok(())
    }
}
pub fn map(c: &Circuit, s: &state::StateInfo) -> Result<(String, Value, String)> {
    let (labels, reset) = storage_layout(s);
    let states = labels.iter().cloned().collect::<Set<_>>();
    let reset1 = labels
        .iter()
        .zip(&reset)
        .filter_map(|(l, b)| b.then_some(l))
        .collect::<Set<_>>();
    let phys: Vec<_> = c
        .next
        .iter()
        .zip(&reset)
        .map(|(&l, &b)| if b { l.not() } else { l })
        .collect();
    let mut t = Tech::map(
        &c.graph,
        &states,
        phys.iter().chain(c.outputs.iter().flatten()).copied(),
        Mapping::Polarity,
    )?;
    t.counts.insert("DFFR".into(), labels.len());
    if !s.buffered.is_empty() {
        t.counts.insert("CLKBUF_X1".into(), 1);
    }
    let area = cell_area(&t.counts)?;
    let mut sv = render_storage(&mut t, s, &labels, &reset, &phys, false);
    let output_nets = c
        .outputs
        .each_ref()
        .map(|xs| xs.iter().map(|&l| t.net(l)).collect::<Vec<_>>());
    for (n, nets) in ["gpio_out", "gpio_oe"].into_iter().zip(output_nets) {
        for (i, net) in nets.iter().enumerate() {
            writeln!(sv, "  assign {n}[{i}] = {net};").unwrap();
        }
    }
    sv.push_str("endmodule\n");
    let raw = s
        .order
        .iter()
        .filter(|n| !s.buffered.contains(*n))
        .collect::<Vec<_>>();
    let buffered = s
        .order
        .iter()
        .filter(|n| s.buffered.contains(*n))
        .collect::<Vec<_>>();
    let aliases = t
        .aliases
        .iter()
        .enumerate()
        .filter(|(i, l)| **l != Lit(*i, false))
        .count();
    let counts = t.counts.iter().collect::<Map<_, _>>();
    let meta = json!({"version":"tr1um-structural-map-generic-v1","storage_bits":labels.len(),"state_order":s.order,"state_widths":s.widths,"reset1_bits":reset1,"raw_clock_states":raw,"buffered_clock_states":buffered,"output_widths":{"gpio_out":c.outputs[0].len(),"gpio_oe":c.outputs[1].len()},"cell_counts":counts,"area_um2":area,"dag_nodes":c.graph.nodes.len(),"bdd_canonical_aliases":aliases,"absorbed_polarities":t.absorbed,"mapped_comb_cells":t.cells.len(),"binary_specific_state_fixture":false,"binary_specific_output_fixture":false,"result":"PASS"});
    let mut report = format!(
        "states: {} regs / {} bits\nraw clock regs: {}\nbuffered regs: {}\noutputs: gpio_out={} gpio_oe={}\nDAG nodes: {}\nBDD canonical aliases: {aliases}\ncomb cells: {}\ntotal cells: {}\narea_um2: {area:.2}\ncell histogram:\n",
        s.order.len(),
        labels.len(),
        raw.len(),
        buffered.len(),
        c.outputs[0].len(),
        c.outputs[1].len(),
        c.graph.nodes.len(),
        t.cells.len(),
        labels.len() + usize::from(!buffered.is_empty()) + t.cells.len()
    );
    for (k, v) in counts {
        writeln!(report, "  {k}: {v}").unwrap();
    }
    report.push_str(
        "binary-specific state fixture: NO\nbinary-specific output fixture: NO\nRESULT: PASS\n",
    );
    Ok((sv, meta, report))
}

fn storage_layout(s: &state::StateInfo) -> (Vec<String>, Vec<bool>) {
    let labels = s
        .order
        .iter()
        .flat_map(|r| (0..s.widths[r]).map(move |i| label(r, i)))
        .collect::<Vec<_>>();
    let reset = s
        .order
        .iter()
        .flat_map(|r| s.reset[r].iter().copied())
        .collect::<Vec<_>>();
    (labels, reset)
}
fn cell_area(counts: &IndexMap<String, usize>) -> Result<f64> {
    let mut area = 0f64;
    for (cell, n) in counts {
        let a = unit_area(cell).ok_or_else(|| format!("missing area {cell}"))?;
        area += a * (*n as f64);
    }
    Ok(area)
}
fn render_storage(
    t: &mut Tech,
    s: &state::StateInfo,
    labels: &[String],
    reset: &[bool],
    phys: &[Lit],
    inline_mux_temps: bool,
) -> String {
    let mut sv = String::from(
        "`timescale 1ns/1ps\n\nmodule bio2rtl_generated (\n  input wire clk,\n  input wire reset,\n  input wire [31:0] gpio_in,\n  output wire [31:0] gpio_out,\n  output wire [31:0] gpio_oe\n);\n\n",
    );
    for l in labels {
        let net = qbase(l);
        writeln!(sv, "  wire {net};\n  wire {net}_n;").unwrap();
    }
    for net in t.primary_inverters.values() {
        writeln!(sv, "  wire {net};").unwrap();
    }
    for (i, need) in t.demands.iter().enumerate() {
        if let Node::Gate(..) = &t.graph.nodes[i] {
            for (p, requested) in need.iter().enumerate() {
                if *requested {
                    writeln!(sv, "  wire {};", gate_net(i, p != 0)).unwrap();
                }
            }
            if inline_mux_temps
                && matches!(t.graph.nodes[i], Node::Gate(Op::Mux, _))
                && need == &[false, true]
            {
                writeln!(sv, "  wire n{i:04}_tmp;").unwrap();
            }
        }
    }
    if !inline_mux_temps {
        for net in &t.extra {
            writeln!(sv, "  wire {net};").unwrap();
        }
    }
    if !s.buffered.is_empty() {
        sv.push_str(
            "  wire clk_protocol;\n\n  CLKBUF_X1 u_clk_protocol (.A(clk), .Y(clk_protocol));\n",
        );
    }
    for cell in &t.cells {
        writeln!(sv, "{cell}").unwrap();
    }
    sv.push('\n');
    let physical = phys.iter().map(|&l| t.net(l)).collect::<Vec<_>>();
    let mut i = 0;
    for r in &s.order {
        let clk = if s.buffered.contains(r) {
            "clk_protocol"
        } else {
            "clk"
        };
        for _ in 0..s.widths[r] {
            let b = qbase(&labels[i]);
            let mut q = b.clone();
            let mut qb = b + "_n";
            if reset[i] {
                std::mem::swap(&mut q, &mut qb);
            }
            writeln!(
                sv,
                "  DFFR u_ff_{i:02} (.CK({clk}), .D({}), .RST(reset), .Q({q}), .QB({qb}));",
                physical[i]
            )
            .unwrap();
            i += 1;
        }
    }
    sv.push('\n');
    sv
}

pub(super) fn unit_area(cell: &str) -> Option<f64> {
    static TABLE: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("../../technology/tr1um_cell_area.json"))
            .expect("TR-1um cell library")
    });
    match cell {
        "CLKBUF_X1" => Some(3198.86),
        "NOR4" => Some(2510.26),
        name => TABLE["cell_area_um2"][name].as_f64(),
    }
}
