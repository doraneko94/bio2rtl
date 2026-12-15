//! Conservative backwards bit demand on the shared word transfer. Every
//! demanded bit is computed exactly. Comparisons retain both entire operands.
use super::{DATA, Expr, OE, WORDS, sampled::SampledTransfer};
use crate::word_updates::invariant::{self, Bits};
use std::collections::BTreeMap;

pub(super) struct Cone {
    masks: Vec<u32>,
    values: Vec<Bits>,
}
pub(crate) struct WordKernel {
    pub body: String,
    pub inputs: u32,
    pub outputs: u32,
    pub operators: usize,
}
impl Cone {
    pub(super) fn new(t: &SampledTransfer) -> Self {
        let values = t
            .certified_nodes
            .clone()
            .unwrap_or_else(|| invariant::evaluate(&t.step.graph, &t.bounds));
        let roots = std::array::from_fn(|i| if t.live.contains(&i) { u32::MAX } else { 0 });
        Self {
            masks: Self::demands(t, &values, &roots),
            values,
        }
    }
    pub(super) fn observable(t: &SampledTransfer) -> (Self, [u32; WORDS]) {
        let values = t
            .certified_nodes
            .clone()
            .unwrap_or_else(|| invariant::evaluate(&t.step.graph, &t.bounds));
        let mut roots = [0u32; WORDS];
        roots[DATA] = u32::MAX;
        roots[OE] = u32::MAX;
        loop {
            let masks = Self::demands(t, &values, &roots);
            let prev = roots;
            for (id, n) in t.step.graph.nodes.iter().enumerate() {
                if let Expr::Register(r) = n
                    && usize::from(*r) < WORDS
                {
                    roots[usize::from(*r)] |= masks[id] & (values[id].possible ^ values[id].ones);
                }
            }
            if roots == prev {
                return (Self { masks, values }, roots);
            }
        }
    }
    fn demands(t: &SampledTransfer, values: &[Bits], roots: &[u32; WORDS]) -> Vec<u32> {
        let graph = &t.step.graph;
        let mut masks = vec![0u32; graph.nodes.len()];
        for (&id, &m) in t.step.end.words.iter().zip(roots) {
            masks[id] |= m;
        }
        for (i, node) in graph.nodes.iter().enumerate().rev() {
            let m = masks[i] & (values[i].possible ^ values[i].ones);
            if m == 0 {
                continue;
            }
            match *node {
                Expr::Select(c, a, b) => {
                    masks[c] = u32::MAX;
                    masks[a] |= m;
                    masks[b] |= m;
                }
                Expr::Binary(op, a, b) => {
                    let shift = values[b].ones & 31;
                    let fixed_shift = shift == values[b].possible & 31;
                    let (x, y) = match op {
                        "and" | "or" | "xor" => (m, m),
                        // A signed comparison against zero reads only the sign bit.
                        // Compilers use this after a left shift to test a GPIO lane.
                        "lts" if values[b].possible == 0 => (1 << 31, 0),
                        "add" | "sub" => {
                            let low = u32::MAX >> m.leading_zeros();
                            (low, low)
                        }
                        "shl" if fixed_shift => (m >> shift, 31),
                        "shr" if fixed_shift => (m << shift, 31),
                        "sar" if fixed_shift => (
                            (m << shift)
                                | if (m << shift) >> shift != m {
                                    1 << 31
                                } else {
                                    0
                                },
                            31,
                        ),
                        "shl" | "shr" | "sar" => (u32::MAX, 31),
                        _ => (u32::MAX, u32::MAX),
                    };
                    masks[a] |= x;
                    masks[b] |= y;
                }
                _ => {}
            }
        }
        masks
    }
    pub(super) fn is_boolean(&self, i: usize) -> bool {
        self.values[i].possible <= 1
    }
    pub(super) fn variable(&self, i: usize) -> u32 {
        self.masks[i] & (self.values[i].ones ^ self.values[i].possible)
    }
    pub(super) fn constant(&self, i: usize) -> u32 {
        self.values[i].ones & self.masks[i]
    }
    pub(super) fn inventory(&self, t: &SampledTransfer) -> serde_json::Value {
        let mut ops = BTreeMap::new();
        let mut dynamic_bits = 0usize;
        for (i, n) in t.step.graph.nodes.iter().enumerate() {
            let m = self.variable(i);
            if m == 0 {
                continue;
            }
            dynamic_bits += m.count_ones() as usize;
            let op = match n {
                Expr::Binary(op, ..) => op,
                Expr::Select(..) => "select",
                _ => continue,
            };
            let width = 32 - m.leading_zeros();
            *ops.entry(op)
                .or_insert_with(BTreeMap::new)
                .entry(width)
                .or_insert(0usize) += 1;
        }
        serde_json::json!({"word_nodes":self.masks.len(),"demanded_variable_bits":dynamic_bits,
            "operations_by_highest_demanded_bit_width":ops,"live_word_masks":t.live.iter().map(|&r|(r,t.bounds[r].possible^t.bounds[r].ones)).collect::<BTreeMap<_,_>>(),
            "scope":"Distinct operators in the live feedback and output DAG. Width includes positions through the highest demanded variable bit. Counts are implementation resources, not a minimum circuit count."})
    }
}
