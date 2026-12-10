//! A shared directed acyclic graph of 32-bit modular arithmetic expressions.
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Serialize)]
#[serde(tag = "op", content = "args")]
pub(super) enum Expr {
    Constant(u32),
    Register(u8),
    Binary(&'static str, usize, usize),
    Select(usize, usize, usize),
}
#[derive(Default)]
pub(super) struct Graph {
    pub nodes: Vec<Expr>,
    ids: BTreeMap<Expr, usize>,
}
pub(crate) fn constant_binary(op: &str, x: u32, y: u32) -> u32 {
    match op {
        "add" => x.wrapping_add(y),
        "sub" => x.wrapping_sub(y),
        "and" => x & y,
        "or" => x | y,
        "xor" => x ^ y,
        "shl" => x.wrapping_shl(y),
        "shr" => x.wrapping_shr(y),
        "sar" => (x as i32).wrapping_shr(y) as u32,
        "ltu" => u32::from(x < y),
        "lts" => u32::from((x as i32) < (y as i32)),
        "eq" => u32::from(x == y),
        "ne" => u32::from(x != y),
        "both" => u32::from(x != 0 && y != 0),
        "either" => u32::from(x != 0 || y != 0),
        _ => unreachable!(),
    }
}
impl Graph {
    pub fn add(&mut self, n: Expr) -> usize {
        *self.ids.entry(n.clone()).or_insert_with(|| {
            self.nodes.push(n);
            self.nodes.len() - 1
        })
    }
    pub fn constant(&mut self, v: u32) -> usize {
        self.add(Expr::Constant(v))
    }
    pub fn select(&mut self, g: usize, t: usize, f: usize) -> usize {
        if t == f {
            return t;
        }
        if let Expr::Constant(n) = self.nodes[g] {
            return if n != 0 { t } else { f };
        }
        self.add(Expr::Select(g, t, f))
    }
    pub fn op(&mut self, op: &'static str, a: usize, b: usize) -> usize {
        if let (Expr::Constant(x), Expr::Constant(y)) = (&self.nodes[a], &self.nodes[b]) {
            let (x, y) = (*x, *y);
            let n = constant_binary(op, x, y);
            return self.constant(n);
        }
        match (op, &self.nodes[a], &self.nodes[b]) {
            ("both", Expr::Constant(0), _) | ("both", _, Expr::Constant(0)) => {
                return self.constant(0);
            }
            ("both", Expr::Constant(1), _) | ("either", Expr::Constant(0), _) => return b,
            ("both", _, Expr::Constant(1)) | ("either", _, Expr::Constant(0)) => return a,
            ("add" | "or" | "xor" | "shl" | "shr" | "sar", _, Expr::Constant(0)) => return a,
            ("or" | "add" | "xor", Expr::Constant(0), _) => return b,
            _ => (),
        }
        self.add(Expr::Binary(op, a, b))
    }
    /// Normalize a word-transfer view for function recognition. Existing
    /// circuit emitters retain their original graph and node numbering.
    pub fn normalized(&self) -> (Self, Vec<usize>) {
        let mut graph = Self::default();
        let mut ids = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let id = match *n {
                Expr::Constant(v) => graph.constant(v),
                Expr::Register(r) => graph.add(Expr::Register(r)),
                Expr::Select(c, t, f) => graph.select(ids[c], ids[t], ids[f]),
                Expr::Binary(op, l, r) => {
                    let (a, b) = (ids[l], ids[r]);
                    let is_zero_test = |test, word| {
                        matches!(graph.nodes[test],Expr::Binary("eq",x,y)
                        if x==word && matches!(graph.nodes[y],Expr::Constant(0))
                        || y==word && matches!(graph.nodes[x],Expr::Constant(0)))
                    };
                    if op == "either" && (is_zero_test(a, b) || is_zero_test(b, a)) {
                        graph.constant(1)
                    } else if a == b && matches!(op, "sub" | "xor" | "ne" | "ltu" | "lts") {
                        graph.constant(0)
                    } else if a == b && op == "eq" {
                        graph.constant(1)
                    } else if a == b && matches!(op, "or" | "and") {
                        a
                    } else {
                        graph.op(op, a, b)
                    }
                }
            };
            ids.push(id);
        }
        (graph, ids)
    }
    pub fn dependencies(&self) -> Vec<BTreeSet<u8>> {
        let mut deps: Vec<BTreeSet<u8>> = Vec::new();
        for e in &self.nodes {
            let mut reads = BTreeSet::new();
            match e {
                Expr::Register(r) => {
                    reads.insert(*r);
                }
                Expr::Binary(_, a, b) => {
                    reads.extend(&deps[*a]);
                    reads.extend(&deps[*b]);
                }
                Expr::Select(g, t, f) => {
                    for i in [g, t, f] {
                        reads.extend(&deps[*i]);
                    }
                }
                Expr::Constant(_) => (),
            }
            deps.push(reads);
        }
        deps
    }
    pub fn emit_nodes(&self, s: &mut String, input: impl Fn(u8) -> String) {
        for (i, node) in self.nodes.iter().enumerate() {
            let rhs = match node {
                Expr::Register(r) => input(*r),
                Expr::Constant(c) => format!("32'h{c:08x}"),
                Expr::Select(g, t, f) => format!("n{g} ? n{t} : n{f}"),
                Expr::Binary(op, a, b) => match *op {
                    "lts" => format!("$signed(n{a}) < $signed(n{b})"),
                    "sar" => format!("$signed(n{a}) >>> n{b}[4:0]"),
                    "shl" | "shr" => {
                        format!("n{a} {} n{b}[4:0]", if *op == "shl" { "<<" } else { ">>" })
                    }
                    op => {
                        let v = match op {
                            "add" => "+",
                            "sub" => "-",
                            "and" => "&",
                            "or" => "|",
                            "xor" => "^",
                            "ltu" => "<",
                            "eq" => "==",
                            "ne" => "!=",
                            "both" => "&&",
                            "either" => "||",
                            _ => unreachable!(),
                        };
                        format!("n{a} {v} n{b}")
                    }
                },
            };
            writeln!(s, "wire [31:0] n{i} = {rhs};").unwrap();
        }
    }
    pub fn verilog(
        &self,
        outputs: &[usize; 16],
        live: &[u8],
        bounds: Option<&[super::invariant::Bits; 16]>,
    ) -> String {
        let inputs = (1..16).map(|r| format!("input [31:0] x{r}"));
        let outputs_decl = live.iter().map(|r| format!("output [31:0] next_x{r}"));
        let mut s = format!(
            "module bio_word_updates({});\n",
            inputs.chain(outputs_decl).collect::<Vec<_>>().join(",\n")
        );
        self.emit_nodes(&mut s, |r| {
            let name = format!("x{r}");
            bounds.map_or_else(|| name.clone(), |b| b[r as usize].restricted(&name))
        });
        for &r in live {
            let node = outputs[r as usize];
            writeln!(s, "assign next_x{r} = n{node};").unwrap();
        }
        s.push_str("endmodule\n");
        s
    }
}
