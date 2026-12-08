//! Compare single-cell functions against the target on its complete Boolean domain.
use super::{Bdd, Id};
use serde_json::{Value, json};
use std::collections::BTreeSet;
pub(super) type Signal<'a> = (Id, &'a str);
pub(super) struct Candidates<'a> {
    best: BTreeSet<(u32, &'static str, Vec<&'a str>)>,
    short: bool,
}
impl<'a> Candidates<'a> {
    pub fn new() -> Self {
        Self {
            best: BTreeSet::new(),
            short: false,
        }
    }
    fn add(&mut self, op: &'static str, pins: impl IntoIterator<Item = &'a str>) {
        let cell = match op {
            "INV" => "INV_X1",
            "AND2" => "AND2_X1",
            "AND3" => "AND3_X1",
            name => name,
        };
        let area = if op == "BUF" {
            0
        } else {
            (super::mapping::unit_area(cell).expect("resubstitution candidate is a library cell")
                * 100.)
                .round() as u32
        };
        self.short |= !matches!(op, "INV" | "MUX2");
        self.best.insert((area, op, pins.into_iter().collect()));
        if self.best.len() > 20 {
            self.best.pop_last();
        }
    }
    pub fn direct(&mut self, b: &mut Bdd, target: Id, (f, name): Signal<'a>) {
        if f == target {
            self.add("BUF", [name]);
        }
        if b.not(f) == target {
            self.add("INV", [name]);
        }
    }
    pub fn search(&mut self, b: &mut Bdd, target: Id, pool: &[Signal<'a>]) {
        for (i, &(x, a)) in pool.iter().enumerate() {
            for &(y, h) in &pool[i..] {
                let and = b.and(x, y);
                let or = b.or(x, y);
                let xor = b.shannon_xor(x, y);
                for (f, op) in [
                    (b.not(and), "NAND2"),
                    (b.not(or), "NOR2"),
                    (and, "AND2"),
                    (or, "OR2"),
                    (xor, "XOR2"),
                    (b.not(xor), "XNOR2"),
                ] {
                    if f == target {
                        self.add(op, [a, h]);
                    }
                }
            }
        }
        if !self.short {
            let triples = &pool[..pool.len().min(80)];
            for (i, &(x, a)) in triples.iter().enumerate() {
                for (j, &(y, h)) in triples.iter().enumerate().skip(i) {
                    let conj = b.and(x, y);
                    let disj = b.or(x, y);
                    for &(z, c) in &triples[j..] {
                        let and = b.and(conj, z);
                        let or = b.or(disj, z);
                        for (f, op) in [
                            (and, "AND3"),
                            (or, "OR3"),
                            (b.not(and), "NAND3"),
                            (b.not(or), "NOR3"),
                        ] {
                            if f == target {
                                self.add(op, [a, h, c]);
                            }
                        }
                    }
                }
            }
        }
        let diffs: Vec<_> = pool
            .iter()
            .map(|&(f, name)| (b.shannon_xor(target, f), name))
            .collect();
        for &(sel, s) in pool.iter().take(100) {
            let inverse = b.not(sel);
            let (mut low, mut high) = (Vec::new(), Vec::new());
            for &(d, n) in &diffs {
                if b.and(inverse, d) == 0 && low.len() < 4 {
                    low.push(n);
                }
                if b.and(sel, d) == 0 && high.len() < 4 {
                    high.push(n);
                }
            }
            for &a in &low {
                for &h in &high {
                    if a != h {
                        self.add("MUX2", [a, h, s]);
                    }
                }
            }
        }
    }
    pub fn output(self) -> Vec<Vec<Value>> {
        self.best
            .into_iter()
            .map(|(a, op, pins)| {
                [json!(f64::from(a) / 100.), json!(op)]
                    .into_iter()
                    .chain(pins.into_iter().map(|n| json!(n)))
                    .collect()
            })
            .collect()
    }
}
