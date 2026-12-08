//! Bit-blast the supported Verilog expressions into a shared, topologically ordered gate graph.
use super::word::{Compile, Logic, pad};
use super::*;
use std::collections::HashMap;
use syntax::Model;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Lit(pub usize, pub bool);
impl Lit {
    pub const ZERO: Self = Self(0, false);
    pub const ONE: Self = Self(0, true);
    pub fn not(self) -> Self {
        Self(self.0, !self.1)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Op {
    And,
    Or,
    Xor,
    Mux,
}
#[derive(Debug)]
pub enum Node {
    Zero,
    Input(String),
    Gate(Op, Vec<Lit>),
}
pub struct Dag {
    pub nodes: Vec<Node>,
    intern: HashMap<(Op, Vec<Lit>), usize>,
    vars: HashMap<String, usize>,
}
impl Dag {
    pub fn new() -> Self {
        Self {
            nodes: vec![Node::Zero],
            intern: HashMap::new(),
            vars: HashMap::new(),
        }
    }
    fn input(&mut self, label: String) -> Lit {
        let idx = *self.vars.entry(label.clone()).or_insert_with(|| {
            let i = self.nodes.len();
            self.nodes.push(Node::Input(label));
            i
        });
        Lit(idx, false)
    }
    fn gate(&mut self, op: Op, args: Vec<Lit>) -> Lit {
        let idx = *self.intern.entry((op, args.clone())).or_insert_with(|| {
            let i = self.nodes.len();
            self.nodes.push(Node::Gate(op, args));
            i
        });
        Lit(idx, false)
    }
    fn combine(&mut self, op: Op, xs: impl IntoIterator<Item = Lit>) -> Lit {
        let identity = Lit(0, op == Op::And);
        let mut flat = Set::new();
        for x in xs {
            if x == identity.not() {
                return x;
            }
            if x == identity {
                continue;
            }
            if !x.1
                && let Node::Gate(other, args) = &self.nodes[x.0]
                && *other == op
            {
                flat.extend(args);
            } else {
                flat.insert(x);
            }
        }
        if flat.iter().any(|x| flat.contains(&x.not())) {
            return identity.not();
        }
        if flat.len() <= 1 {
            return flat.into_iter().next().unwrap_or(identity);
        }
        if flat.iter().all(|x| x.1) {
            let dual = if op == Op::And { Op::Or } else { Op::And };
            return self
                .combine(dual, flat.into_iter().map(Lit::not).collect::<Vec<_>>())
                .not();
        }
        let mut sorted: Vec<_> = flat.into_iter().collect();
        while sorted.len() > 4 {
            let node = self.gate(op, sorted.drain(..4).collect());
            let at = sorted.partition_point(|x| x < &node);
            sorted.insert(at, node);
        }
        self.gate(op, sorted)
    }
    fn xor(&mut self, a: Lit, b: Lit) -> Lit {
        if a.0 == 0 {
            return if a.1 { b.not() } else { b };
        }
        if b.0 == 0 {
            return if b.1 { a.not() } else { a };
        }
        let inv = a.1 ^ b.1;
        if a.0 == b.0 {
            return Lit(0, inv);
        }
        let n = self.gate(
            Op::Xor,
            vec![Lit(a.0.min(b.0), false), Lit(a.0.max(b.0), false)],
        );
        Lit(n.0, inv)
    }
    fn mux(&mut self, mut s: Lit, mut t: Lit, mut f: Lit) -> Lit {
        if s.1 {
            s = s.not();
            std::mem::swap(&mut t, &mut f);
        }
        if s == Lit::ZERO {
            return f;
        }
        if t == f {
            return t;
        }
        if t == Lit::ONE && f == Lit::ZERO {
            return s;
        }
        if t == Lit::ZERO && f == Lit::ONE {
            return s.not();
        }
        if f == Lit::ZERO {
            return self.combine(Op::And, [s, t]);
        }
        if t == Lit::ONE {
            return self.combine(Op::Or, [s, f]);
        }
        if t == Lit::ZERO {
            return self.combine(Op::And, [s.not(), f]);
        }
        if f == Lit::ONE {
            return self.combine(Op::Or, [s.not(), t]);
        }
        self.gate(Op::Mux, vec![s, t, f])
    }
}
impl Logic for Dag {
    type Bit = Lit;
    const ZERO: Lit = Lit::ZERO;
    const ONE: Lit = Lit::ONE;
    fn input(&mut self, name: String) -> Result<Lit> {
        Ok(self.input(name))
    }
    fn invert(&mut self, x: Lit) -> Lit {
        x.not()
    }
    fn reduce(&mut self, op: Op, values: impl IntoIterator<Item = Lit>) -> Lit {
        self.combine(op, values)
    }
    fn xor(&mut self, x: Lit, y: Lit) -> Lit {
        self.xor(x, y)
    }
    fn mux(&mut self, s: Lit, t: Lit, f: Lit) -> Lit {
        self.mux(s, t, f)
    }
    fn carry(&mut self, x: Lit, _y: Lit, xy: Lit, carry: Lit) -> Lit {
        self.mux(xy, carry, x)
    }
}
pub struct Circuit {
    pub graph: Dag,
    pub next: Vec<Lit>,
    pub outputs: [Vec<Lit>; 2],
}
impl Circuit {
    pub fn read(model: &Model, state: &state::StateInfo) -> Result<Self> {
        let mut c = Compile::new(model, Dag::new(), false);
        let mut next = Vec::new();
        for r in &state.order {
            next.extend(pad(c.eval(&state.next[r])?, state.widths[r], Lit::ZERO));
        }
        let outputs = [c.signal("gpio_out")?, c.signal("gpio_oe")?];
        Ok(Self {
            graph: c.logic,
            next,
            outputs,
        })
    }
}
