//! Reduced, ordered decision diagrams; all compared functions share one variable order.
use super::*;
use dag::{Dag, Lit, Node, Op};
use std::collections::HashMap;
pub type Id = usize;
pub struct Bdd {
    pub vars: Map<String, Id>,
    nodes: Vec<(usize, Id, Id)>,
    rank: Vec<usize>,
    unique: HashMap<(usize, Id, Id), Id>,
    negations: HashMap<Id, Id>,
    conjunctions: HashMap<(Id, Id), Id>,
    exclusive: HashMap<(Id, Id), Id>,
}
impl Bdd {
    pub fn new(names: impl IntoIterator<Item = String>) -> Self {
        Self::with_operand_order(names, &[])
    }
    /// Stable variable IDs identify the source bits. The optional order places
    /// related operand bits consecutively, after the remaining variables.
    pub(crate) fn with_operand_order(
        names: impl IntoIterator<Item = String>,
        operands: &[usize],
    ) -> Self {
        let mut b = Self {
            vars: Map::new(),
            nodes: vec![(usize::MAX, 0, 0), (usize::MAX, 1, 1)],
            rank: Vec::new(),
            unique: HashMap::new(),
            negations: HashMap::new(),
            conjunctions: HashMap::new(),
            exclusive: HashMap::new(),
        };
        for (i, name) in names.into_iter().enumerate() {
            let v = b.mk(i, 0, 1);
            b.vars.insert(name, v);
        }
        if !operands.is_empty() {
            let count = b.nodes.len() - 2;
            b.rank = vec![usize::MAX; count];
            for (i, &v) in operands.iter().enumerate() {
                b.rank[v] = count + i;
            }
            for (v, rank) in b.rank.iter_mut().enumerate() {
                if *rank == usize::MAX {
                    *rank = v;
                }
            }
        }
        b
    }
    /// Shannon decision (variable, low, high); terminals have no children.
    pub(crate) fn decision(&self, id: Id) -> Option<(usize, Id, Id)> {
        (id >= 2).then(|| self.nodes[id])
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    fn mk(&mut self, var: usize, lo: Id, hi: Id) -> Id {
        if lo == hi {
            return lo;
        }
        let n = (var, lo, hi);
        *self.unique.entry(n).or_insert_with(|| {
            let i = self.nodes.len();
            self.nodes.push(n);
            i
        })
    }
    pub fn not(&mut self, u: Id) -> Id {
        if u < 2 {
            return 1 - u;
        }
        if let Some(&v) = self.negations.get(&u) {
            return v;
        }
        let (var, lo, hi) = self.nodes[u];
        let lo = self.not(lo);
        let hi = self.not(hi);
        let v = self.mk(var, lo, hi);
        self.negations.insert(u, v);
        self.negations.insert(v, u);
        v
    }
    pub fn and(&mut self, a: Id, b: Id) -> Id {
        if a == 0 || b == 0 {
            return 0;
        }
        if a == 1 {
            return b;
        }
        if b == 1 || a == b {
            return a;
        }
        self.apply(a, b, false)
    }
    // The resubstitution diagnostic exposes the ROBDD allocation count for Shannon XOR.
    // The structural proof format counts a different, expanded XOR realization.
    pub(super) fn shannon_xor(&mut self, a: Id, b: Id) -> Id {
        match (a, b) {
            (0, b) => b,
            (a, 0) => a,
            (1, b) => self.not(b),
            (a, 1) => self.not(a),
            _ if a == b => 0,
            _ => self.apply(a, b, true),
        }
    }
    fn apply(&mut self, a: Id, b: Id, xor: bool) -> Id {
        let (a, b) = (a.min(b), a.max(b));
        if let Some(&res) = if xor {
            self.exclusive.get(&(a, b))
        } else {
            self.conjunctions.get(&(a, b))
        } {
            return res;
        }
        let (va, la, ha) = self.nodes[a];
        let (vb, lb, hb) = self.nodes[b];
        let var = if self.rank.is_empty() {
            va.min(vb)
        } else if self.rank[va] <= self.rank[vb] {
            va
        } else {
            vb
        };
        let recur = if xor { Self::shannon_xor } else { Self::and };
        let lo = recur(
            self,
            if va == var { la } else { a },
            if vb == var { lb } else { b },
        );
        let hi = recur(
            self,
            if va == var { ha } else { a },
            if vb == var { hb } else { b },
        );
        let v = self.mk(var, lo, hi);
        if xor {
            self.exclusive.insert((a, b), v);
        } else {
            self.conjunctions.insert((a, b), v);
        }
        v
    }
    pub fn or(&mut self, a: Id, b: Id) -> Id {
        let a = self.not(a);
        let b = self.not(b);
        let v = self.and(a, b);
        self.not(v)
    }
    pub fn xor(&mut self, a: Id, b: Id) -> Id {
        if a == 0 {
            return b;
        }
        if b == 0 {
            return a;
        }
        if a == 1 {
            return self.not(b);
        }
        if b == 1 {
            return self.not(a);
        }
        if a == b {
            return 0;
        }
        let nb = self.not(b);
        let y = self.and(a, nb);
        let na = self.not(a);
        let n = self.and(na, b);
        self.or(y, n)
    }
    pub fn mux(&mut self, s: Id, t: Id, f: Id) -> Id {
        let y = self.and(s, t);
        let ns = self.not(s);
        let n = self.and(ns, f);
        self.or(y, n)
    }
    /// Substitute assigned variables while preserving sharing between all output bits.
    pub(crate) fn restrict_word(
        &mut self,
        roots: [Id; 32],
        assignment: &impl Fn(usize) -> Option<bool>,
    ) -> [Id; 32] {
        fn visit(
            b: &mut Bdd,
            id: Id,
            a: &impl Fn(usize) -> Option<bool>,
            cache: &mut HashMap<Id, Id>,
        ) -> Id {
            let Some((v, l, h)) = b.decision(id) else {
                return id;
            };
            if let Some(&out) = cache.get(&id) {
                return out;
            }
            let out = if let Some(value) = a(v) {
                visit(b, if value { h } else { l }, a, cache)
            } else {
                let lo = visit(b, l, a, cache);
                let hi = visit(b, h, a, cache);
                b.mk(v, lo, hi)
            };
            cache.insert(id, out);
            out
        }
        let mut cache = HashMap::new();
        roots.map(|id| visit(self, id, assignment, &mut cache))
    }
    /// Existentially abstract the selected variables using Shannon cofactors.
    pub(crate) fn exists(&mut self, root: Id, quantified: &impl Fn(usize) -> bool) -> Id {
        fn rec(b: &mut Bdd, n: Id, q: &impl Fn(usize) -> bool, memo: &mut HashMap<Id, Id>) -> Id {
            let Some((v, l, h)) = b.decision(n) else {
                return n;
            };
            if let Some(&hit) = memo.get(&n) {
                return hit;
            }
            let (a, c) = (rec(b, l, q, memo), rec(b, h, q, memo));
            let out = if q(v) { b.or(a, c) } else { b.mk(v, a, c) };
            memo.insert(n, out);
            out
        }
        rec(self, root, quantified, &mut HashMap::new())
    }
    pub(crate) fn support(&self, root: Id) -> Set<usize> {
        let mut variables = Set::new();
        let mut visited = std::collections::HashSet::new();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if node >= 2 && visited.insert(node) {
                let (var, lo, hi) = self.nodes[node];
                variables.insert(var);
                pending.extend([lo, hi]);
            }
        }
        variables
    }
    pub fn function(&mut self, g: &Dag, l: Lit, memo: &mut [Option<Id>]) -> Result<Id> {
        let id = if let Some(id) = memo[l.0] {
            id
        } else {
            let id = match &g.nodes[l.0] {
                Node::Zero => 0,
                Node::Input(n) => *self.vars.get(n).ok_or_else(|| format!("source leaf {n}"))?,
                Node::Gate(op, args) => match op {
                    Op::And | Op::Or => {
                        let mut r = usize::from(*op == Op::And);
                        for &x in args {
                            let q = self.function(g, x, memo)?;
                            r = if *op == Op::And {
                                self.and(r, q)
                            } else {
                                self.or(r, q)
                            };
                        }
                        r
                    }
                    Op::Xor => {
                        let a = self.function(g, args[0], memo)?;
                        let b = self.function(g, args[1], memo)?;
                        self.xor(a, b)
                    }
                    Op::Mux => {
                        let s = self.function(g, args[0], memo)?;
                        let t = self.function(g, args[1], memo)?;
                        let f = self.function(g, args[2], memo)?;
                        self.mux(s, t, f)
                    }
                },
            };
            memo[l.0] = Some(id);
            id
        };
        Ok(if l.1 { self.not(id) } else { id })
    }
    pub fn aliases(graph: &Dag) -> Result<Vec<Lit>> {
        let words = graph
            .nodes
            .iter()
            .filter_map(|n| {
                if let Node::Input(s) = n {
                    Some(s.clone())
                } else {
                    None
                }
            })
            .collect::<Set<_>>();
        let mut b = Self::new(words);
        let mut functions = vec![None; graph.nodes.len()];
        let mut seen = HashMap::from([(0, Lit::ZERO), (1, Lit::ONE)]);
        let mut aliases = Vec::new();
        for i in 0..graph.nodes.len() {
            let l = Lit(i, false);
            let v = b.function(graph, l, &mut functions)?;
            let resolved = if let Some(&a) = seen.get(&v) {
                a
            } else {
                let neg = b.not(v);
                seen.insert(v, l);
                seen.insert(neg, l.not());
                l
            };
            aliases.push(resolved);
        }
        Ok(aliases)
    }
}

impl word::Logic for Bdd {
    type Bit = Id;
    const ZERO: Id = 0;
    const ONE: Id = 1;
    fn input(&mut self, name: String) -> Result<Id> {
        self.vars.get(&name).copied().ok_or_else(|| {
            crate::event_relation::quoted_name(&format!("unknown primary bit {name}"))
        })
    }
    fn cycle(_: &str) -> String {
        "maximum recursion depth exceeded".into()
    }
    fn invert(&mut self, x: Id) -> Id {
        self.not(x)
    }
    fn reduce(&mut self, op: Op, values: impl IntoIterator<Item = Id>) -> Id {
        if op == Op::And {
            values.into_iter().fold(1, |a, b| self.and(a, b))
        } else {
            values.into_iter().fold(0, |a, b| self.or(a, b))
        }
    }
    fn xor(&mut self, x: Id, y: Id) -> Id {
        self.shannon_xor(x, y)
    }
    fn mux(&mut self, s: Id, t: Id, f: Id) -> Id {
        self.mux(s, t, f)
    }
    fn carry(&mut self, x: Id, y: Id, xy: Id, c: Id) -> Id {
        let g = self.and(x, y);
        let p = self.and(c, xy);
        self.or(g, p)
    }
}

#[cfg(test)]
mod abstraction_tests {
    use super::Bdd;

    #[test]
    fn reordered_decisions_keep_semantic_variable_ids_and_cofactors() {
        let mut b = Bdd::with_operand_order(["a", "b", "c", "d"].map(str::to_owned), &[2, 0, 3, 1]);
        let [a, bv, c, d] = ["a", "b", "c", "d"].map(|name| b.vars[name]);
        let sum = b.xor(a, bv);
        let unequal = b.xor(c, d);
        let cmp = b.and(sum, unequal);
        assert_eq!(b.decision(cmp).unwrap().0, 2);
        assert_eq!(
            b.support(cmp).into_iter().collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        for row in 0u32..16 {
            let bit = |v| row & (1u32 << v) != 0u32;
            let observed = b.restrict_word([cmp; 32], &|v| Some(bit(v)))[0];
            assert_eq!(
                observed,
                usize::from((bit(0) != bit(1)) && (bit(2) != bit(3)))
            );
        }
    }

    #[test]
    fn projecting_state_preserves_only_separable_events() {
        let mut b = Bdd::new(["q", "r", "previous", "sample"].map(str::to_owned));
        let [q, r, p, x] = ["q", "r", "previous", "sample"].map(|k| b.vars[k]);
        let low = b.not(x);
        let falling = b.and(p, low);
        let available = b.not(q);
        let guard = b.and(available, falling);
        let event = b.exists(guard, &|v| v < 2);
        assert_eq!(event, falling);
        assert_eq!(b.and(available, event), guard);
        assert_ne!(b.and(q, event), 0); // A second observer sees an edge even at the endpoint.
        let high = b.not(p);
        let rising = b.and(x, high);
        assert_ne!(b.and(available, rising), guard);
        let mixed = b.and(r, guard);
        let projected = b.exists(mixed, &|v| v < 2);
        assert_ne!(b.and(available, projected), mixed);
    }
}
