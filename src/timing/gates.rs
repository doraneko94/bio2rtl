//! Shared TR-1um gates and wrapping phase counter for clocked circuits.
use crate::physical::Cell;
use std::collections::BTreeMap;
pub(super) struct Logic {
    pub(super) cells: Vec<Cell>,
    shared: BTreeMap<(String, String, String), String>,
    pub(super) group: &'static str,
}
impl Logic {
    pub(super) fn new(group: &'static str) -> Self {
        Self {
            cells: Vec::new(),
            shared: BTreeMap::new(),
            group,
        }
    }
    pub(super) fn phase_counter(&mut self, clk: &str, last: usize, restart: usize) -> usize {
        let width = (usize::BITS - last.leading_zeros()).max(1) as usize;
        let mut carry = String::new();
        for bit in 0..width {
            let q = format!("phase_{bit}");
            let qb = format!("phase_n{bit}");
            let inc = if bit == 0 {
                qb.clone()
            } else {
                self.gate("XOR2", &q, &carry)
            };
            let expected = (last + 1) >> bit & 1;
            let d = if expected == restart >> bit & 1 {
                inc
            } else if restart >> bit & 1 == 1 {
                let terminal = self.eq(last, width);
                self.gate("OR2", &inc, &terminal)
            } else {
                let terminal = self.eq(last, width);
                let nonterminal = self.gate("INV_X1", &terminal, "");
                self.gate("AND2_X1", &inc, &nonterminal)
            };
            self.ff(clk, &d, &q, &qb);
            if bit + 1 < width {
                carry = if bit == 0 {
                    q
                } else {
                    self.gate("AND2_X1", &carry, &q)
                };
            }
        }
        width
    }
    fn cell(&mut self, kind: &str, pins: &[(&str, &str)]) {
        self.cells.push(Cell {
            name: format!("g{}", self.cells.len()),
            kind: kind.to_owned(),
            component: Some(self.group.into()),
            ports: pins
                .iter()
                .map(|&(p, n)| (p.to_owned(), n.to_owned()))
                .collect(),
            extra: Default::default(),
        });
    }
    pub(super) fn gate(&mut self, kind: &str, a: &str, b: &str) -> String {
        let (a, b) = if kind != "INV_X1" && a > b {
            (b, a)
        } else {
            (a, b)
        };
        let key = (kind.to_owned(), a.to_owned(), b.to_owned());
        if let Some(n) = self.shared.get(&key) {
            return n.clone();
        }
        let y = format!("n{}", self.cells.len());
        if kind == "INV_X1" {
            self.cell(kind, &[("A", a), ("Y", &y)])
        } else {
            self.cell(kind, &[("A", a), ("B", b), ("Y", &y)])
        }
        self.shared.insert(key, y.clone());
        y
    }
    pub(super) fn reduce(&mut self, kind: &str, mut nets: Vec<String>) -> String {
        while nets.len() > 1 {
            nets = nets
                .chunks(2)
                .map(|v| {
                    if v.len() == 1 {
                        v[0].clone()
                    } else {
                        self.gate(kind, &v[0], &v[1])
                    }
                })
                .collect();
        }
        nets.pop().unwrap()
    }
    pub(super) fn eq(&mut self, index: usize, width: usize) -> String {
        self.reduce(
            "AND2_X1",
            (0..width)
                .map(|b| {
                    if index & (1 << b) == 0 {
                        format!("phase_n{b}")
                    } else {
                        format!("phase_{b}")
                    }
                })
                .collect(),
        )
    }
    pub(super) fn mux(&mut self, select: &str, low: &str, high: &str) -> String {
        let y = format!("n{}", self.cells.len());
        self.cell("MUX2", &[("A", low), ("B", high), ("S", select), ("Y", &y)]);
        y
    }
    pub(super) fn all(&mut self, nets: &[String]) -> String {
        match nets {
            [a] => a.clone(),
            [a, b] => self.gate("AND2_X1", a, b),
            [a, b, c] => {
                let y = format!("n{}", self.cells.len());
                self.cell("AND3_X1", &[("A", a), ("B", b), ("C", c), ("Y", &y)]);
                y
            }
            [a, b, c, d] => {
                let y = format!("n{}", self.cells.len());
                self.cell(
                    "AND4_X1",
                    &[("A", a), ("B", b), ("C", c), ("D", d), ("Y", &y)],
                );
                y
            }
            _ => {
                assert!(!nets.is_empty());
                let terms = nets
                    .chunks(4)
                    .map(|group| self.all(group))
                    .collect::<Vec<_>>();
                self.all(&terms)
            }
        }
    }
    pub(super) fn ff(&mut self, clk: &str, d: &str, q: &str, qb: &str) {
        self.cell(
            "DFFR",
            &[
                ("CK", clk),
                ("D", d),
                ("Q", q),
                ("QB", qb),
                ("RST", "reset"),
            ],
        )
    }
}
