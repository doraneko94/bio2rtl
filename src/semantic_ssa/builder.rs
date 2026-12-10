use super::*;
use crate::{bitwidth::stack, lower::IrOp};
pub(super) struct Builder<'a> {
    input: &'a Input,
    defs: Map<&'a str, (usize, &'a IrOp)>,
    active: Set<String>,
    interned: std::collections::HashMap<Node, Id>,
    pub model: Model,
}
impl<'a> Builder<'a> {
    pub fn new(input: &'a Input) -> Self {
        let defs = input
            .blocks
            .iter()
            .flat_map(|b| {
                b.ops
                    .iter()
                    .filter_map(move |op| Some((op.dst.as_deref()?, (b.id, op))))
            })
            .collect();
        Self {
            input,
            defs,
            active: Set::new(),
            interned: Default::default(),
            model: Model::default(),
        }
    }
    fn node(&mut self, n: Node) -> Id {
        if let Some(&id) = self.interned.get(&n) {
            return id;
        }
        let id = self.model.nodes.len();
        self.interned.insert(n.clone(), id);
        self.model.nodes.push(n);
        id
    }
    pub fn value(&mut self, value: &str) -> Result<Id> {
        let v = value.trim();
        if v == "x0" {
            return Ok(self.node(Node::Const { value: 0.into() }));
        }
        if let Some(c) = constant(v) {
            return Ok(self.node(Node::Const { value: c }));
        }
        let state = stack(v).filter(|f| self.input.state_nodes.contains(*f));
        if self.input.collapse_state_versions
            && let Some(f) = state
        {
            return Ok(self.node(Node::State {
                state_family: f.into(),
            }));
        }
        if let Some(&id) = self.model.expressions.get(v) {
            return Ok(id);
        }
        let id = if let Some(&(b, op)) = self.defs.get(v) {
            if op.kind == OpKind::Phi && self.input.sample_blocks.contains(&b) {
                if let Some(f) = state {
                    self.node(Node::State {
                        state_family: f.into(),
                    })
                } else {
                    self.model.phi_values.insert(v.into());
                    self.model.semantic_states.insert(v.into());
                    self.node(Node::SemanticState {
                        semantic_state_name: v.into(),
                    })
                }
            } else {
                if !self.active.insert(v.into()) {
                    if let Some(f) = state {
                        return Ok(self.node(Node::State {
                            state_family: f.into(),
                        }));
                    }
                    return Err(format!("observable semantic SSA cycle at {v} (BB{b})"));
                }
                let result = self.operation(v, b, op);
                self.active.remove(v);
                result?
            }
        } else if let Some(f) = state {
            self.node(Node::State {
                state_family: f.into(),
            })
        } else if v
            .strip_prefix('x')
            .and_then(|s| s.strip_suffix("_0"))
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            self.model.liveins.insert(v.into());
            self.node(Node::Livein {
                livein_name: v.into(),
            })
        } else {
            return Err(format!("unresolved observable semantic SSA value {v}"));
        };
        self.model.expressions.insert(v.into(), id);
        Ok(id)
    }
    fn incoming(&mut self, v: &str, op: &IrOp, label: &str) -> Result<Vec<(i64, Id)>> {
        op.args
            .iter()
            .map(|s| {
                let (pred, arg) = s
                    .split_once('=')
                    .ok_or_else(|| format!("{v}: malformed {label} {s}"))?;
                let p = pred
                    .trim()
                    .strip_prefix("BB")
                    .unwrap_or(pred.trim())
                    .parse::<i64>()
                    .map_err(|e| e.to_string())?;
                Ok((p, self.value(arg)?))
            })
            .collect()
    }
    fn operation(&mut self, v: &str, b: usize, op: &IrOp) -> Result<Id> {
        let n = match op.kind {
            OpKind::GpioRead => {
                if !self.input.sample_blocks.contains(&b) {
                    return Err(format!("{v}: GPIO_READ at non-sample BB{b:03}"));
                }
                self.model.gpio_sample_blocks.insert(b);
                Node::Gpio {
                    gpio_block: b,
                    gpio_value: v.into(),
                }
            }
            OpKind::Const => {
                let arg = op
                    .args
                    .first()
                    .ok_or_else(|| format!("{v}: CONST without argument"))?;
                Node::Const {
                    value: constant(arg).ok_or_else(|| format!("{v}: invalid CONST {arg}"))?,
                }
            }
            OpKind::Assign => {
                let [arg] = op.args.as_slice() else {
                    return Err(format!(
                        "{v}: ASSIGN expected 1 operand, got {}",
                        op.args.len()
                    ));
                };
                return self.value(arg);
            }
            OpKind::Phi => {
                self.model.phi_values.insert(v.into());
                Node::Phi {
                    phi_block: b,
                    phi_inputs: self.incoming(v, op, "PHI input")?,
                }
            }
            OpKind::Add
            | OpKind::And
            | OpKind::Or
            | OpKind::Xor
            | OpKind::Ult
            | OpKind::Shl
            | OpKind::Shr => {
                let args = op
                    .args
                    .iter()
                    .map(|s| self.value(s))
                    .collect::<Result<Vec<_>>>()?;
                if args.len() != 2 {
                    return Err(format!("{v}: {} expected 2 operands", op.kind.name()));
                }
                Node::Op {
                    operation: op.kind,
                    args,
                }
            }
            k => {
                return Err(format!(
                    "{v}: unsupported semantic SSA op {} at BB{b}",
                    k.name()
                ));
            }
        };
        Ok(self.node(n))
    }
    pub fn gpio_reads(&mut self) -> Result<()> {
        let pins = self
            .defs
            .iter()
            .filter(|(_, (_, op))| op.kind == OpKind::GpioRead)
            .map(|(&v, (b, _))| (v, *b))
            .collect::<Vec<_>>();
        for (v, b) in pins {
            if !self.input.sample_blocks.contains(&b) {
                return Err(format!(
                    "{v}: GPIO_READ definition is not a semantic sample boundary: BB{b:03}"
                ));
            }
            self.value(v)?;
        }
        Ok(())
    }
    pub fn definitions(&mut self) -> Result<()> {
        loop {
            let pending = self
                .model
                .semantic_states
                .iter()
                .filter(|s| !self.model.semantic_state_definitions.contains_key(*s))
                .cloned()
                .collect::<Vec<_>>();
            if pending.is_empty() {
                break;
            }
            for name in pending {
                let &(block_id, op) = self
                    .defs
                    .get(name.as_str())
                    .ok_or_else(|| format!("semantic state has no definition: {name}"))?;
                if op.kind != OpKind::Phi {
                    return Err(format!("{name}: semantic state is not PHI"));
                }
                let incoming = self.incoming(&name, op, "semantic-state PHI")?;
                self.model.semantic_state_definitions.insert(
                    name.clone(),
                    Definition {
                        name,
                        block_id,
                        incoming,
                    },
                );
            }
        }
        Ok(())
    }
}
