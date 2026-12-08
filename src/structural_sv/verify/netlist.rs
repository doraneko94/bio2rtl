//! Structural drivers and flip-flop pins, read independently of the technology mapper.
use super::*;
use indexmap::IndexMap;
use std::collections::VecDeque;

pub struct Cell<'a> {
    pub typ: &'a str,
    pub pins: IndexMap<&'a str, &'a str>,
}
pub struct Netlist<'a> {
    pub gates: Map<&'a str, Cell<'a>>,
    pub ffs: IndexMap<&'a str, Cell<'a>>,
    pub drivers: Map<&'a str, Vec<String>>,
    pub refs: Vec<(String, &'a str)>,
}
impl<'a> Netlist<'a> {
    pub fn read(text: &'a str) -> Self {
        Self::read_with_ffs(text, |_| {})
    }
    pub(super) fn read_with_ffs(text: &'a str, mut observe_ff: impl FnMut(&Cell<'a>)) -> Self {
        static CELL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?ms)^[ \t]*(AND[234]_X1|CLKBUF_X1|DFFR|DFFS|INV_X1|MUX2|NAND[234]|NOR[234]|OR[234]|XNOR2|XOR2)[ \t]+(\S+)[ \t]*\((.*?)\)\s*;").unwrap()
        });
        static PIN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\.(\w+)\s*\(\s*([^\)]+?)\s*\)").unwrap());
        let mut out = Self {
            gates: Map::new(),
            ffs: IndexMap::new(),
            drivers: Map::new(),
            refs: Vec::new(),
        };
        for c in CELL.captures_iter(text) {
            let (_, [typ, inst, body]) = c.extract();
            let pins: IndexMap<_, _> = PIN
                .captures_iter(body)
                .map(|p| {
                    let (_, [k, v]) = p.extract();
                    (k, v.trim())
                })
                .collect();
            let cell = Cell { typ, pins };
            if matches!(typ, "DFFR" | "DFFS") {
                observe_ff(&cell);
                for pin in ["Q", "QB"] {
                    if let Some(&n) = cell.pins.get(pin).filter(|n| !n.is_empty()) {
                        out.drivers
                            .entry(n)
                            .or_default()
                            .push(format!("{inst}.{pin}"));
                    }
                }
                for pin in ["D", "CK", "RST", "SET"] {
                    if let Some(&n) = cell.pins.get(pin).filter(|n| !n.is_empty()) {
                        out.refs.push((format!("{inst}.{pin}"), n));
                    }
                }
                out.ffs.insert(inst, cell);
            } else {
                for (&pin, &net) in &cell.pins {
                    if pin != "Y" {
                        out.refs.push((format!("{inst}.{pin}"), net));
                    }
                }
                if let Some(&net) = cell.pins.get("Y").filter(|n| !n.is_empty()) {
                    out.drivers
                        .entry(net)
                        .or_default()
                        .push(format!("{inst}.Y"));
                    out.gates.insert(net, cell);
                }
            }
        }
        out
    }
    pub fn cycles(&self) -> Value {
        let mut dependencies = Map::new();
        let mut users: Map<&str, Vec<&str>> = Map::new();
        for (&n, cell) in &self.gates {
            let deps = cell
                .pins
                .iter()
                .filter_map(|(&k, &v)| (k != "Y" && self.gates.contains_key(v)).then_some(v))
                .collect::<Set<_>>();
            dependencies.insert(n, deps.len());
            for dep in deps {
                users.entry(dep).or_default().push(n);
            }
        }
        let mut queue = dependencies
            .iter()
            .filter_map(|(&n, &d)| (d == 0).then_some(n))
            .collect::<VecDeque<_>>();
        let mut done = 0;
        while let Some(n) = queue.pop_front() {
            done += 1;
            for user in users.get(n).into_iter().flatten() {
                let d = dependencies.get_mut(*user).unwrap();
                *d -= 1;
                if *d == 0 {
                    queue.push_back(user);
                }
            }
        }
        let remaining = dependencies
            .iter()
            .filter_map(|(n, d)| (*d != 0).then_some(n))
            .collect::<Vec<_>>();
        json!({"pass":remaining.is_empty(),"combinational_nets":dependencies.len(),"topologically_removed":done,"remaining_nets":remaining,"remaining_count":remaining.len()})
    }
}
pub struct Evaluation<'a> {
    pub netlist: &'a Netlist<'a>,
    pub bdd: &'a mut Bdd,
    pub logical: Map<String, (Id, bool)>,
    cache: Map<String, Id>,
    active: Set<String>,
}
impl<'a> Evaluation<'a> {
    pub fn new(netlist: &'a Netlist<'a>, bdd: &'a mut Bdd, labels: &[String]) -> Self {
        let mut logical = Map::new();
        for name in labels {
            let v = bdd.vars[name];
            let base = qbase(name);
            logical.insert(base.clone(), (v, false));
            logical.insert(base + "_n", (v, true));
        }
        Self {
            netlist,
            bdd,
            logical,
            cache: Map::new(),
            active: Set::new(),
        }
    }
    pub fn net(&mut self, n: &str) -> Result<Id> {
        match n {
            "1'b0" | "1'h0" => return Ok(0),
            "1'b1" | "1'h1" => return Ok(1),
            "1'd0" if !self.logical.contains_key(n) => return Ok(0),
            "1'd1" if !self.logical.contains_key(n) => return Ok(1),
            _ => {}
        }
        if let Some(&value) = self.cache.get(n) {
            return Ok(value);
        }
        let value = if let Some(&(v, invert)) = self.logical.get(n) {
            if invert { self.bdd.not(v) } else { v }
        } else if n == "clk" || n == "reset" || n.starts_with("gpio_in[") {
            *self
                .bdd
                .vars
                .get(n)
                .ok_or_else(|| format!("KeyError({})", quoted_name(n)))?
        } else {
            let c = self.netlist.gates.get(n).ok_or_else(|| {
                format!(
                    "KeyError({})",
                    quoted_name(&format!("undriven/unknown net {n}"))
                )
            })?;
            if !self.active.insert(n.into()) {
                return Err("RecursionError('maximum recursion depth exceeded')".into());
            }
            let value = self.gate(c);
            self.active.remove(n);
            value?
        };
        self.cache.insert(n.into(), value);
        Ok(value)
    }
    fn gate(&mut self, c: &Cell) -> Result<Id> {
        let mut pins = Map::new();
        for p in ["A", "B", "C", "D"] {
            if let Some(&n) = c.pins.get(p) {
                pins.insert(p, self.net(n)?);
            }
        }
        let pin = |n: &str| {
            pins.get(n)
                .copied()
                .ok_or_else(|| format!("KeyError({})", quoted_name(n)))
        };
        let value = match c.typ {
            "INV_X1" => self.bdd.not(pin("A")?),
            "CLKBUF_X1" => pin("A")?,
            "XOR2" | "XNOR2" => {
                let v = self.bdd.xor(pin("A")?, pin("B")?);
                if c.typ == "XNOR2" { self.bdd.not(v) } else { v }
            }
            "MUX2" => {
                let s = self.net(c.pins.get("S").ok_or("KeyError('S')")?)?;
                let ns = self.bdd.not(s);
                let a = self.bdd.and(ns, pin("A")?);
                let b = self.bdd.and(s, pin("B")?);
                self.bdd.or(a, b)
            }
            typ => {
                let and = typ.contains("AND");
                let mut v = usize::from(and);
                for &x in pins.values() {
                    v = if and {
                        self.bdd.and(v, x)
                    } else {
                        self.bdd.or(v, x)
                    };
                }
                if typ.starts_with('N') {
                    self.bdd.not(v)
                } else {
                    v
                }
            }
        };
        Ok(value)
    }
    pub fn output_expression(&mut self, e: &syntax::Expr) -> Result<Vec<Id>> {
        use syntax::Expr;
        let v = match e {
            Expr::Num(w, v) => (0..*w).map(|i| usize::from(v.bit(i as u64))).collect(),
            Expr::Id(n) => {
                if matches!(n.as_str(), "gpio_out" | "gpio_oe") {
                    (0..32)
                        .map(|i| self.net(&label(n, i)))
                        .collect::<Result<_>>()?
                } else {
                    vec![self.net(n)?]
                }
            }
            Expr::Index(e, i) => {
                if let Expr::Id(n) = e.as_ref() {
                    vec![self.net(&label(n, *i))?]
                } else {
                    vec![*self.output_expression(e)?.get(*i).unwrap_or(&0)]
                }
            }
            Expr::Select(e, hi, lo) => {
                let xs = self.output_expression(e)?;
                (0..=hi.abs_diff(*lo))
                    .map(|j| *xs.get(if hi >= lo { lo + j } else { lo - j }).unwrap_or(&0))
                    .collect()
            }
            Expr::Concat(es) => {
                let xs = es
                    .iter()
                    .map(|e| self.output_expression(e))
                    .collect::<Result<Vec<_>>>()?;
                xs.into_iter().rev().flatten().collect()
            }
            Expr::Unary(op, x) => {
                let v = self.output_expression(x)?;
                match op.as_str() {
                    "~" => v.into_iter().map(|x| self.bdd.not(x)).collect(),
                    "!" => {
                        let any = v.into_iter().fold(0, |a, b| self.bdd.or(a, b));
                        vec![self.bdd.not(any)]
                    }
                    _ => return Err(format!("KeyError('unsupported output AST u{op}')")),
                }
            }
            Expr::Binary(op, a, b) => {
                if !matches!(op.as_str(), "&" | "|" | "^") {
                    return Err(format!("KeyError('unsupported output AST {op}')"));
                }
                let mut a = self.output_expression(a)?;
                let mut b = self.output_expression(b)?;
                let w = a.len().max(b.len());
                a.resize(w, 0);
                b.resize(w, 0);
                a.into_iter()
                    .zip(b)
                    .map(|(a, b)| match op.as_str() {
                        "&" => self.bdd.and(a, b),
                        "|" => self.bdd.or(a, b),
                        _ => self.bdd.xor(a, b),
                    })
                    .collect()
            }
            Expr::Mux(s, t, f) => {
                let sv = self.output_expression(s)?;
                let s = sv.into_iter().fold(0, |a, b| self.bdd.or(a, b));
                let mut a = self.output_expression(t)?;
                let mut b = self.output_expression(f)?;
                let w = a.len().max(b.len());
                a.resize(w, 0);
                b.resize(w, 0);
                a.into_iter()
                    .zip(b)
                    .map(|(a, b)| self.bdd.mux(s, a, b))
                    .collect()
            }
        };
        Ok(v)
    }
}
