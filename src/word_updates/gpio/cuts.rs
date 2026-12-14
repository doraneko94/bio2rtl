//! A simultaneous sample transfer. Net IDs address shared expressions; a
//! register input reads the old bank even when its D net was evaluated first.
use super::{DATA, Expr, OE, SAMPLE, WORDS, cone::Cone, sampled::SampledTransfer};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Clone, Serialize)]
pub(crate) struct Net {
    pub op: &'static str,
    pub inputs: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<u32>,
    pub variable_mask: u32,
    pub fixed_ones: u32,
    pub kind: &'static str,
    pub operand_widths: Vec<u32>,
}
#[derive(Clone, Serialize)]
pub(crate) struct Storage {
    pub word: usize,
    pub d: usize,
    pub initial: u32,
    pub variable_mask: u32,
    pub retained_mask: u32,
    pub role: &'static str,
    /// Every predicate must hold for the write. Nested mux priority is
    /// preserved by the ordered path. Other branches feed Q back unchanged.
    pub write_when: Vec<(usize, bool)>,
    pub write_data: usize,
    /// A shared write bus carries bits outside the projection at d. A
    /// register-level reconstruction must keep the original enable and data
    /// pins to reproduce the full physical bank of the sampled wrapper.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub preserve_write_bus: bool,
    pub priority_clear: Option<(usize, bool)>,
    pub reload: Option<(usize, bool, usize, u32)>,
    pub feedback: Option<&'static str>,
}
#[derive(Clone, Serialize)]
pub(crate) struct Circuits {
    pub groups: Vec<serde_json::Value>,
    pub parallel_capture: Option<ParallelCapture>,
    pub nets: BTreeMap<usize, Net>,
    pub storage: Vec<Storage>,
    pub pad_enable: Option<u32>,
    pub negated_sample_edges: BTreeMap<usize, (u8, &'static str)>,
    pub sample_edges: BTreeMap<usize, (u8, &'static str)>,
}
/// Bits are ordered by ascending driven BIO pin. The common trigger and
/// all data inputs are sampled together before publishing the previous value.
#[derive(Clone, Serialize)]
pub(crate) struct ParallelCapture {
    pub trigger: u8,
    pub edge: &'static str,
    pub history: u32,
    pub initial: u32,
    pub bits: Vec<(u8, u8)>,
    pub state_word: usize,
}
/// A backend may supply an equivalent computation for a subgraph root.
/// Sources are the cut boundary; shared internal nets stay live if used elsewhere.
pub(crate) struct Replacement {
    pub sources: Vec<usize>,
    pub expression: String,
}
impl Circuits {
    /// Zero-initialized low words retained by the fixed point of DATA/OE demand.
    /// Bits above this projection can still vary in the BIO register file.
    pub(crate) fn low_state_words(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.storage.iter().filter_map(|s| {
            let width = s.variable_mask.trailing_ones();
            (s.word < DATA && s.initial == 0 && width > 0 && width == s.variable_mask.count_ones())
                .then_some((s.word, width as usize))
        })
    }

    pub(crate) fn sample_mask(&self) -> u32 {
        self.nets
            .values()
            .filter(|n| n.op == "sample")
            .fold(0, |bits, n| bits | n.variable_mask)
    }

    pub(super) fn extract(t: &SampledTransfer) -> Self {
        Self::with_roots(t, Cone::observable(t))
    }

    /// The official CPU timing relation observes every live register, including
    /// bits that cannot influence the pins of the portable sample-only core.
    pub(super) fn timing_words(t: &SampledTransfer) -> Self {
        let roots = std::array::from_fn(|r| {
            if t.live.contains(&r)
                && (r == DATA || r == OE || t.bounds[r].ones != t.bounds[r].possible)
            {
                u32::MAX
            } else {
                0
            }
        });
        Self::with_roots(t, (Cone::new(t), roots))
    }

    fn with_roots(t: &SampledTransfer, (cone, roots): (Cone, [u32; WORDS])) -> Self {
        let live: Vec<_> = t.live.iter().copied().filter(|&r| roots[r] != 0).collect();
        let zero = t
            .step
            .graph
            .nodes
            .iter()
            .position(|n| matches!(n, Expr::Constant(0)));
        let mask_select = |a: usize, b: usize| -> Option<Vec<usize>> {
            let z = zero?;
            for (guard_mask, data) in [(a, b), (b, a)] {
                match t.step.graph.nodes[guard_mask] {
                    Expr::Binary("add", x, y) => {
                        for (pred, k) in [(x, y), (y, x)] {
                            if cone.is_boolean(pred)
                                && matches!(t.step.graph.nodes[k], Expr::Constant(u32::MAX))
                            {
                                return Some(vec![pred, z, data]);
                            }
                        }
                    }
                    Expr::Binary("sub", x, pred) if x == z && cone.is_boolean(pred) => {
                        return Some(vec![pred, data, z]);
                    }
                    _ => {}
                }
            }
            None
        };
        let mut nets = BTreeMap::new();
        let mut pending: Vec<_> = live.iter().map(|&r| t.step.end.words[r]).collect();
        while let Some(id) = pending.pop() {
            if nets.contains_key(&id) {
                continue;
            }
            let mask = cone.variable(id);
            let ones = cone.constant(id);
            let (op, inputs, value) = if mask == 0 {
                ("literal", vec![], Some(ones))
            } else {
                match t.step.graph.nodes[id] {
                    Expr::Register(SAMPLE) => ("sample", vec![], None),
                    Expr::Register(r) => ("previous", vec![], Some(r.into())),
                    Expr::Constant(v) => ("literal", vec![], Some(v)),
                    Expr::Select(c, a, b) => ("select", vec![c, a, b], None),
                    Expr::Binary("and", a, b) if let Some(pins) = mask_select(a, b) => {
                        ("select", pins, None)
                    }
                    Expr::Binary(op, a, b) => (op, vec![a, b], None),
                }
            };
            let kind = match op {
                "literal" | "sample" | "previous" => "wire",
                "select" => "multiplexer",
                "eq" | "ne" | "ltu" | "lts" => "comparator",
                "add" | "sub" => "arithmetic",
                "shl" | "shr" | "sar" => "shift",
                "and" | "or" | "xor" | "either" | "both" => "logic",
                _ => "generic_operation",
            };
            let operand_widths = inputs
                .iter()
                .map(|&n| 32 - (cone.variable(n) | cone.constant(n)).leading_zeros())
                .collect();
            pending.extend(&inputs);
            nets.insert(
                id,
                Net {
                    op,
                    inputs,
                    value,
                    kind,
                    variable_mask: mask,
                    fixed_ones: ones,
                    operand_widths,
                },
            );
        }
        let mut storage = Vec::new();
        for &word in &live {
            let d = t.step.end.words[word];
            let mut data = d;
            let mut guards = Vec::new();
            let is_q =
                |id: usize| nets[&id].op == "previous" && nets[&id].value == Some(word as u32);
            let mut priority_clear = None;
            // A zero arm in the variable-bit cone clears only those bits.
            // Expose a full-register clear only when no fixed-one bit survives.
            if nets[&d].fixed_ones == 0
                && let [c, a, b] = nets[&d].inputs.as_slice()
            {
                let clear = |id: usize| nets[&id].op == "literal" && nets[&id].value == Some(0);
                if clear(*a) {
                    priority_clear = Some((*c, true));
                    data = *b;
                } else if clear(*b) {
                    priority_clear = Some((*c, false));
                    data = *a;
                }
            }
            while let [c, a, b] = nets[&data].inputs.as_slice() {
                if is_q(*b) {
                    guards.push((*c, true));
                    data = *a;
                } else if is_q(*a) {
                    guards.push((*c, false));
                    data = *b;
                } else {
                    break;
                }
            }
            let variable_mask = roots[word] & (t.bounds[word].ones ^ t.bounds[word].possible);
            let feedback = Self::feedback(&nets, data, word, variable_mask);
            storage.push(Storage {
                word,
                d,
                initial: t.seed[word],
                variable_mask,
                retained_mask: roots[word],
                role: if word == DATA {
                    "pad_data"
                } else if word == OE {
                    "pad_enable"
                } else {
                    "internal"
                },
                write_data: data,
                preserve_write_bus: data != d
                    && ((nets[&data].variable_mask
                        | (nets[&data].fixed_ones ^ nets[&d].fixed_ones))
                        & !nets[&d].variable_mask
                        != 0),
                priority_clear,
                write_when: guards,
                reload: None,
                feedback,
            });
        }
        Self {
            nets,
            groups: Vec::new(),
            parallel_capture: None,
            storage,
            pad_enable: (t.bounds[OE].ones == t.bounds[OE].possible).then_some(t.seed[OE]),
            sample_edges: BTreeMap::new(),
            negated_sample_edges: BTreeMap::new(),
        }
    }
    // Match a register recurrence, including its feedback operand. A shift in
    // the publication cone alone does not make the state a shift register.
    fn feedback(
        nets: &BTreeMap<usize, Net>,
        mut data: usize,
        word: usize,
        mask: u32,
    ) -> Option<&'static str> {
        if mask == 0 || mask & mask.wrapping_add(1) != 0 {
            return None;
        }
        let q = |id: usize| nets[&id].op == "previous" && nets[&id].value == Some(word as u32);
        let literal = |id: usize| {
            (nets[&id].op == "literal")
                .then_some(nets[&id].value)
                .flatten()
        };
        if nets[&data].op == "and" {
            let args = &nets[&data].inputs;
            for (a, b) in [(args[0], args[1]), (args[1], args[0])] {
                if literal(b).is_some_and(|v| v & mask == mask) {
                    data = a;
                    break;
                }
            }
        }
        let n = &nets[&data];
        if n.op == "add" || n.op == "sub" {
            for (i, &a) in n.inputs.iter().enumerate() {
                if q(a)
                    && let Some(k) = literal(n.inputs[1 - i])
                {
                    if n.op == "sub" && i != 0 {
                        continue;
                    }
                    let delta = if n.op == "add" { k } else { k.wrapping_neg() };
                    if delta & mask == 1 {
                        return Some("wrapping_up");
                    }
                    if delta & mask == mask {
                        return Some("wrapping_down");
                    }
                }
            }
        }
        if n.op == "or" {
            for (i, &id) in n.inputs.iter().enumerate() {
                let other = &nets[&n.inputs[1 - i]];
                if (other.variable_mask | other.fixed_ones) & !1 != 0 {
                    continue;
                }
                let mut shifted = &nets[&id];
                if shifted.op == "and" {
                    for (a, b) in [
                        (shifted.inputs[0], shifted.inputs[1]),
                        (shifted.inputs[1], shifted.inputs[0]),
                    ] {
                        if literal(b).is_some_and(|v| v & (mask & !1) == mask & !1) {
                            shifted = &nets[&a];
                            break;
                        }
                    }
                }
                if shifted.op == "shl"
                    && q(shifted.inputs[0])
                    && literal(shifted.inputs[1]) == Some(1)
                {
                    return Some("serial_shift_left");
                }
            }
        }
        None
    }
    /// Combinational inputs actually connected to the register bank in the
    /// corresponding graph. Expanded write controls each have an observable port.
    pub(crate) fn register_inputs(&self, functional_ports: bool) -> BTreeSet<usize> {
        let mut roots = BTreeSet::new();
        for r in &self.storage {
            if !functional_ports || r.preserve_write_bus {
                roots.insert(r.write_data);
                roots.extend(
                    r.write_when
                        .iter()
                        .chain(&r.priority_clear)
                        .map(|guard| guard.0),
                );
            } else {
                roots.insert(r.d);
            }
        }
        roots
    }
    pub(crate) fn needed(&self, replacements: &BTreeMap<usize, Replacement>) -> BTreeSet<usize> {
        self.needed_from(self.storage.iter().map(|s| s.d), replacements)
    }
    pub(crate) fn needed_from(
        &self,
        roots: impl IntoIterator<Item = usize>,
        replacements: &BTreeMap<usize, Replacement>,
    ) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut stack: Vec<_> = roots.into_iter().collect();
        while let Some(n) = stack.pop() {
            if seen.insert(n) {
                stack.extend(
                    replacements
                        .get(&n)
                        .map_or(&self.nets[&n].inputs, |r| &r.sources),
                );
            }
        }
        seen
    }
    pub(crate) fn kernel(
        &self,
        replacements: &BTreeMap<usize, Replacement>,
    ) -> Option<super::WordKernel> {
        let outputs = self.pad_enable.filter(|&m| m != 0)?;
        let mut body = String::from("#include <stdint.h>\n");
        for s in &self.storage {
            writeln!(body, "static uint32_t w{} = {}u;", s.word, s.initial).ok()?;
        }
        writeln!(body,"uint32_t bio_output(void) {{ return w{DATA} & {outputs}u; }}\nvoid bio_step(uint32_t input) {{").ok()?;
        let mut inputs = 0;
        let mut operators = 0;
        for id in self.needed(replacements) {
            let n = &self.nets[&id];
            let expr = if let Some(r) = replacements.get(&id) {
                r.expression.clone()
            } else {
                match (n.op, n.inputs.as_slice()) {
                    ("sample", []) => {
                        inputs |= n.variable_mask;
                        "input".into()
                    }
                    ("literal", []) => format!("{}u", n.value?),
                    ("previous", []) => format!("w{}", n.value?),
                    ("select", [c, a, b]) => format!("n{c} ? n{a} : n{b}"),
                    (op, [a, b]) => match op {
                        "sar" => format!("(uint32_t)((int32_t)n{a} >> (n{b} & 31u))"),
                        "shl" | "shr" => format!(
                            "n{a} {} (n{b} & 31u)",
                            if op == "shl" { "<<" } else { ">>" }
                        ),
                        "lts" => format!("(int32_t)n{a} < (int32_t)n{b}"),
                        _ => {
                            let sign = match op {
                                "and" => "&",
                                "or" => "|",
                                "xor" => "^",
                                "add" => "+",
                                "sub" => "-",
                                "ltu" => "<",
                                "eq" => "==",
                                "ne" => "!=",
                                "both" => "&&",
                                "either" => "||",
                                _ => return None,
                            };
                            format!("n{a} {sign} n{b}")
                        }
                    },
                    _ => return None,
                }
            };
            operators += usize::from(!n.inputs.is_empty() && !replacements.contains_key(&id));
            if n.op == "literal" {
                writeln!(body, "    const uint32_t n{id} = {expr};").ok()?;
            } else {
                writeln!(
                    body,
                    "    const uint32_t n{id} = (((uint32_t)({expr})) & {}u) | {}u;",
                    n.variable_mask, n.fixed_ones
                )
                .ok()?;
            }
        }
        if inputs & outputs != 0 {
            return None;
        }
        for s in &self.storage {
            writeln!(body, "    w{} = n{};", s.word, s.d).ok()?;
        }
        body.push_str("}\n");
        Some(super::WordKernel {
            body,
            inputs,
            outputs,
            operators,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clearing_one_direction_preserves_other_enabled_pads() {
        use crate::word_updates::invariant::{Bits, evaluate};
        let dis = crate::disassembly::parse(include_str!(
            "../../../tests/comprehensive/listings/open_drain_handshake.dis"
        ))
        .unwrap();
        let (_, cuts) = super::super::functions::inspect_or_words(
            &dis,
            true,
            |s, c| (Some(s), c),
            |_, _, c| (None, c),
        )
        .unwrap();
        let (graph, _, roots) = cuts.circuit_graph();
        let enable = cuts.storage.iter().find(|s| s.word == OE).unwrap();
        assert!(
            enable.priority_clear.is_none(),
            "partial clear exposed as full-word clear"
        );
        let mut bank = [Bits::exact(0); WORDS + 1];
        for storage in &cuts.storage {
            bank[storage.word] = Bits::exact(storage.initial);
        }
        bank[SAMPLE as usize] = Bits::exact(8);
        assert_eq!(evaluate(&graph, &bank)[roots[&OE]].ones, 1 << 16);
    }

    #[test]
    fn cut_replacement_keeps_shared_uses_and_old_state() {
        let dis =
            crate::disassembly::parse(include_str!("../../../tests/spec/parallel.dis")).unwrap();
        let (_, cuts) = super::super::functions::inspect_or_words(
            &dis,
            true,
            |s, c| (Some(s), c),
            |_, _, c| (None, c),
        )
        .unwrap();
        let live = cuts.needed(&BTreeMap::new());
        assert!(
            cuts.nets
                .iter()
                .all(|(id, net)| net.inputs.iter().all(|input| input < id))
        );
        for s in &cuts.storage {
            assert!(live.contains(&s.d));
            assert!(cuts.nets.contains_key(&s.write_data));
        }
        let root = cuts
            .storage
            .iter()
            .find(|s| s.role == "internal" && !cuts.nets[&s.d].inputs.is_empty())
            .unwrap()
            .d;
        let m = BTreeMap::from([(
            root,
            Replacement {
                sources: vec![],
                expression: "external_word()".into(),
            },
        )]);
        let reduced = cuts.needed(&m);
        assert!(reduced.is_subset(&live));
        assert!(reduced.contains(&root));
        assert!(cuts.kernel(&m).unwrap().body.contains("external_word()"));
        assert!(cuts.rtl().contains("state <= next_state;"));
    }
}
