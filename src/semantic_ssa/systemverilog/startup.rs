//! Read the initialized pad bank and the first polling guard from semantic
//! objects. Only straight-line initialization with determinate data is accepted.
use super::*;
use serde_json::{Value, json};
impl Design<'_> {
    fn literal(&self, id: Id) -> Result<u32> {
        match Term::Ssa(id).view(self.ssa)? {
            values::View::Constant(v) => Ok(v),
            values::View::Op(op, args) => {
                let [Term::Ssa(a), Term::Ssa(b)] = args.as_slice() else {
                    return Err("invalid boot expression".into());
                };
                let op = match op {
                    OpKind::Add => "add",
                    OpKind::And => "and",
                    OpKind::Or => "or",
                    OpKind::Xor => "xor",
                    OpKind::Shl => "shl",
                    OpKind::Shr => "shr",
                    OpKind::Ult => "ltu",
                    _ => return Err("unresolved initialization operator".into()),
                };
                Ok(crate::word_updates::expressions::constant_binary(
                    op,
                    self.literal(*a)?,
                    self.literal(*b)?,
                ))
            }
            _ => Err("boot value depends on external or prior state".into()),
        }
    }
    fn wait_guard(&self, block: usize, g: &Graph) -> Option<Value> {
        let edge = g
            .edges
            .iter()
            .find(|e| e.source == block && e.target == block)?;
        let c = self.ssa.branch_conditions.get(&block)?;
        let polarity = match (c.operation, edge.kind) {
            ("EQ", EdgeKind::True) | ("NE", EdgeKind::False) => true,
            ("NE", EdgeKind::True) | ("EQ", EdgeKind::False) => false,
            _ => return None,
        };
        for (lhs, rhs) in [(c.lhs, c.rhs), (c.rhs, c.lhs)] {
            let Ok(v) = self.literal(rhs) else { continue };
            if let Node::Op {
                operation: OpKind::And,
                args,
            } = &self.ssa.nodes[lhs]
                && let [a, b] = args.as_slice()
            {
                for (a, b) in [(*a, *b), (*b, *a)] {
                    if matches!(self.ssa.nodes[a],Node::Gpio{gpio_block,..} if gpio_block==block)
                        && let Ok(mask) = self.literal(b)
                    {
                        return Some(json!({"equal":polarity,"mask":mask,"value":v}));
                    }
                }
            }
        }
        None
    }
    pub(crate) fn startup_contract(&self) -> Result<Value> {
        let entry = self
            .graphs
            .iter()
            .find(|g| g.region.start_sample.is_none())
            .ok_or("no entry region")?;
        if entry.region.exit_samples.len() != 1
            || entry.edges.iter().any(|e| e.kind != EdgeKind::Goto)
        {
            return Err("conditional or multiple initialization exits".into());
        }
        let mut gpio = [u32::MAX, 0, 0];
        for block in &entry.blocks {
            if let Some(effects) = self.effects.get(block) {
                for (kind, id) in effects {
                    let port = match kind {
                        OpKind::GpioMask => 26,
                        OpKind::GpioWrite => 21,
                        OpKind::GpioSet => 22,
                        OpKind::GpioClearN => 23,
                        OpKind::GpioDirSet => 24,
                        OpKind::GpioDirClear => 25,
                        _ => return Err("unexpected GPIO operation".into()),
                    };
                    crate::word_updates::gpio::constant_gpio_write(
                        &mut gpio,
                        port,
                        self.literal(*id)?,
                    )?;
                }
            }
        }
        let block = *entry.region.exit_samples.first().unwrap();
        let wait = self
            .graphs
            .iter()
            .find(|g| g.region.start_sample == Some(block))
            .and_then(|g| self.wait_guard(block, g));
        // The shared sampled word model initializes its retained state banks to zero.
        let resets: Map<_, _> = self
            .widths
            .keys()
            .map(|f| (register(f), 0))
            .chain(self.semantic_bits.iter().map(|(f, &w)| (storage(f, w), 0)))
            .collect();
        Ok(json!({"gpio":gpio,"widths":self.semantic_bits,"resets":resets,"wait":wait}))
    }
}
