//! Resolve symbolic operands against the predecessor selected on this path.
use super::{Id, Map, Model, Node, OpKind, Set};
use crate::{
    bitwidth::stack, edge_model::Expr, event_relation::quoted_name, semantic_literal::tuple_repr,
};
use num_bigint::BigInt;
use num_traits::ToPrimitive;
use serde_json::{Number, Value, json};

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub(in crate::semantic_ssa) enum Symbol {
    Const(BigInt),
    State(String),
    Hardware(String),
    Transition(String),
    GpioSample(usize, String),
    GpioValue(String),
    Livein(String),
    HardwareValue(String),
    Op(OpKind, Vec<Symbol>),
    Unresolved(Vec<Symbol>),
    Ambiguous(Vec<Symbol>),
}
pub(super) fn rv32(n: &BigInt) -> u32 {
    (n & BigInt::from(u32::MAX)).to_u32().unwrap()
}
impl Symbol {
    pub fn json(&self) -> Value {
        match self {
            Self::Const(n) => json!(["CONST", n.to_string().parse::<Number>().expect("integer")]),
            Self::State(n) => json!(["STATE", n]),
            Self::Hardware(n) => json!(["HW_STATE", n]),
            Self::Transition(n) => json!(["HW_TRANSITION_STATE", n]),
            Self::GpioSample(b, n) => json!(["GPIO_SAMPLE", b, n]),
            Self::GpioValue(n) => json!(["GPIO_VALUE", n]),
            Self::Livein(n) => json!(["LIVEIN", n]),
            Self::HardwareValue(n) => json!(["HW_VALUE", n]),
            Self::Op(op, args) => {
                json!(["OP", op, args.iter().map(Self::json).collect::<Vec<_>>()])
            }
            Self::Unresolved(args) => json!([
                "UNRESOLVED_VALUE_MUX",
                args.iter().map(Self::json).collect::<Vec<_>>()
            ]),
            Self::Ambiguous(args) => json!([
                "SEMANTIC_NEXT_AMBIG",
                args.iter().map(Self::json).collect::<Vec<_>>()
            ]),
        }
    }
    pub fn repr(&self) -> String {
        tuple_repr(&self.json())
    }
    fn fold(op: OpKind, args: Vec<Self>) -> Self {
        if let [Self::Const(a), Self::Const(b), ..] = args.as_slice()
            && args.iter().all(|v| matches!(v, Self::Const(_)))
        {
            let v = match op {
                OpKind::Add => Some(a + b),
                OpKind::And => Some(a & b),
                OpKind::Or => Some(a | b),
                OpKind::Xor => Some((a ^ b) & BigInt::from(u32::MAX)),
                OpKind::Ult => Some(BigInt::from(u32::from(rv32(a) < rv32(b)))),
                OpKind::Shl => Some(BigInt::from(rv32(a).wrapping_shl(rv32(b)))),
                OpKind::Shr => Some(BigInt::from(rv32(a).wrapping_shr(rv32(b)))),
                _ => None,
            };
            if let Some(n) = v {
                return Self::Const(n);
            }
        }
        Self::Op(op, args)
    }
    pub fn folded(self) -> Self {
        match self {
            Self::Op(op, args) => Self::fold(op, args.into_iter().map(Self::folded).collect()),
            Self::Unresolved(args) => {
                Self::Unresolved(args.into_iter().map(Self::folded).collect())
            }
            Self::Ambiguous(args) => Self::Ambiguous(args.into_iter().map(Self::folded).collect()),
            value => value,
        }
    }
    pub fn physical(e: &Expr) -> Self {
        Self::physical_with_env(e, None)
    }
    pub fn physical_with_env(e: &Expr, env: Option<&Map<String, Self>>) -> Self {
        match e {
            Expr::Const { value } => Self::Const(integer(value)),
            Expr::State { state_family } => env
                .and_then(|m| m.get(state_family))
                .cloned()
                .unwrap_or_else(|| Self::State(state_family.clone())),
            Expr::Gpio { gpio_value } => Self::GpioValue(gpio_value.clone()),
            Expr::Semantic { semantic_value } => Self::HardwareValue(semantic_value.clone()),
            Expr::Op { operation, args } => Self::fold(
                *operation,
                args.iter()
                    .map(|a| Self::physical_with_env(a, env))
                    .collect(),
            ),
        }
    }
}
fn integer(n: &Number) -> BigInt {
    n.to_string().parse().expect("semantic integer")
}

pub(in crate::semantic_ssa) struct Resolver<'a> {
    model: &'a Model,
    physical: Map<Id, &'a str>,
    inherited: Vec<Set<&'a str>>,
    pub promoted: Map<Id, String>,
}
impl<'a> Resolver<'a> {
    pub fn new(model: &'a Model, regs: &Set<String>) -> Self {
        let mut physical = Map::new();
        for (name, &id) in &model.expressions {
            if let Some(f) = stack(name)
                && regs.contains(f)
                && matches!(model.nodes[id], Node::Phi { .. })
            {
                physical.entry(id).or_insert(f);
            }
        }
        let mut inherited: Vec<Set<&str>> = Vec::with_capacity(model.nodes.len());
        for n in &model.nodes {
            let mut names = Set::new();
            match n {
                Node::SemanticState {
                    semantic_state_name,
                } => {
                    names.insert(semantic_state_name.as_str());
                }
                Node::Op { args, .. } => {
                    for &i in args {
                        names.extend(&inherited[i]);
                    }
                }
                Node::Phi { phi_inputs, .. } => {
                    for &(_, i) in phi_inputs {
                        names.extend(&inherited[i]);
                    }
                }
                _ => {}
            }
            inherited.push(names);
        }
        Self {
            model,
            physical,
            inherited,
            promoted: Map::new(),
        }
    }
    // A PHI in the source of a word store is an SSA definition at a
    // particular join. Only the traversed incoming edge selects its value.
    fn selected_value(&self, id: Id, preds: &Map<usize, usize>) -> Option<Symbol> {
        Some(match &self.model.nodes[id] {
            Node::Phi {
                phi_block,
                phi_inputs,
            } => {
                let predecessor = *preds.get(phi_block)?;
                let (_, source) = phi_inputs
                    .iter()
                    .find(|(p, _)| usize::try_from(*p) == Ok(predecessor))?;
                self.selected_value(*source, preds)?
            }
            Node::Op { operation, args } => Symbol::fold(
                *operation,
                args.iter()
                    .map(|id| self.selected_value(*id, preds))
                    .collect::<Option<_>>()?,
            ),
            Node::Const { value } => Symbol::Const(integer(value)),
            Node::Gpio {
                gpio_block,
                gpio_value,
            } => Symbol::GpioSample(*gpio_block, gpio_value.clone()),
            Node::SemanticState {
                semantic_state_name,
            } => Symbol::Hardware(semantic_state_name.clone()),
            // A mutable slot must be tied to the version visible at this
            // definition. Preserve the unresolved expression if it is unknown.
            Node::State { .. } | Node::Livein { .. } => return None,
        })
    }

    pub(super) fn stored_value(&self, source: &Symbol, preds: &Map<usize, usize>) -> Symbol {
        match source {
            Symbol::HardwareValue(name) => self
                .model
                .expressions
                .get(name)
                .and_then(|id| self.selected_value(*id, preds))
                .unwrap_or_else(|| source.clone()),
            Symbol::Op(op, args) => Symbol::fold(
                *op,
                args.iter().map(|a| self.stored_value(a, preds)).collect(),
            ),
            other => other.clone(),
        }
    }

    pub fn value(&mut self, id: Id, preds: &Map<usize, usize>, promote: bool) -> Symbol {
        self.value_with_env(id, preds, promote, None)
    }
    pub fn value_with_env(
        &mut self,
        id: Id,
        preds: &Map<usize, usize>,
        promote: bool,
        env: Option<&Map<String, Symbol>>,
    ) -> Symbol {
        match &self.model.nodes[id] {
            Node::Const { value } => Symbol::Const(integer(value)),
            Node::State { state_family } => env
                .and_then(|m| m.get(state_family))
                .cloned()
                .unwrap_or_else(|| Symbol::State(state_family.clone())),
            Node::SemanticState {
                semantic_state_name,
            } => Symbol::Hardware(semantic_state_name.clone()),
            Node::Livein { livein_name } => Symbol::Livein(livein_name.clone()),
            Node::Gpio {
                gpio_block,
                gpio_value,
            } => Symbol::GpioSample(*gpio_block, gpio_value.clone()),
            Node::Op { operation, args } => Symbol::Op(
                *operation,
                args.iter()
                    .map(|&i| self.value_with_env(i, preds, promote, env))
                    .collect(),
            ),
            Node::Phi {
                phi_block,
                phi_inputs,
            } => {
                if let Some(&p) = preds.get(phi_block)
                    && let Some(&(_, v)) = phi_inputs
                        .iter()
                        .find(|&&(q, _)| usize::try_from(q) == Ok(p))
                {
                    return self.value_with_env(v, preds, promote, env);
                }
                if self.inherited[id].len() == 1 {
                    return Symbol::Hardware((*self.inherited[id].first().unwrap()).into());
                }
                if promote {
                    if let Some(f) = self.physical.get(&id) {
                        return Symbol::State((*f).into());
                    }
                    let i = self.promoted.len();
                    return Symbol::Transition(
                        self.promoted
                            .entry(id)
                            .or_insert_with(|| format!("transition_state_{i}"))
                            .clone(),
                    );
                }
                let vals: Set<_> = phi_inputs
                    .iter()
                    .map(|&(_, i)| self.value_with_env(i, preds, false, env))
                    .collect();
                let mut vals: Vec<_> = vals.into_iter().collect();
                vals.sort_by_cached_key(Symbol::repr);
                Symbol::Unresolved(vals)
            }
        }
    }
    pub fn semantic_outcome(
        &mut self,
        preds: &Map<usize, usize>,
        edges: &Set<(usize, usize)>,
    ) -> Vec<(String, Symbol)> {
        let mut result = Vec::new();
        for (name, d) in self
            .model
            .semantic_state_definitions
            .iter()
            .collect::<Map<_, _>>()
        {
            let selected: Vec<_> = d
                .incoming
                .iter()
                .filter_map(|&(p, id)| {
                    edges
                        .contains(&(usize::try_from(p).ok()?, d.block_id))
                        .then_some(id)
                })
                .collect();
            let value = match selected.as_slice() {
                [] => Symbol::Hardware(name.clone()),
                [id] => self.value(*id, preds, false).folded(),
                _ => {
                    let mut vals: Vec<_> = selected
                        .into_iter()
                        .map(|id| self.value(id, preds, false).folded())
                        .collect();
                    vals.sort_by_cached_key(Symbol::repr);
                    Symbol::Ambiguous(vals)
                }
            };
            result.push((name.clone(), value));
        }
        result
    }
}

// Used only when exposing the provenance of a promoted, otherwise unbound PHI.
pub(in crate::semantic_ssa) fn node_repr(model: &Model, id: Id) -> String {
    use crate::semantic_literal::tuple;
    let mut fields = vec!["None".to_owned(); 11];
    fields[8] = "()".into();
    fields[10] = "()".into();
    let kind = match &model.nodes[id] {
        Node::Const { value } => {
            fields[1] = value.to_string();
            "CONST"
        }
        Node::State { state_family } => {
            fields[2] = quoted_name(state_family);
            "STATE"
        }
        Node::SemanticState {
            semantic_state_name,
        } => {
            fields[3] = quoted_name(semantic_state_name);
            "SEMANTIC_STATE"
        }
        Node::Livein { livein_name } => {
            fields[4] = quoted_name(livein_name);
            "LIVEIN"
        }
        Node::Gpio {
            gpio_block,
            gpio_value,
        } => {
            fields[5] = gpio_block.to_string();
            fields[6] = quoted_name(gpio_value);
            "GPIO"
        }
        Node::Op { operation, args } => {
            fields[7] = quoted_name(operation.name());
            fields[8] = tuple(args.iter().map(|&a| node_repr(model, a)).collect());
            "OP"
        }
        Node::Phi {
            phi_block,
            phi_inputs,
        } => {
            fields[9] = phi_block.to_string();
            fields[10] = tuple(
                phi_inputs
                    .iter()
                    .map(|&(p, i)| format!("({p}, {})", node_repr(model, i)))
                    .collect(),
            );
            "PHI"
        }
    };
    fields[0] = quoted_name(kind);
    let keys = [
        "kind",
        "value",
        "state_family",
        "semantic_state_name",
        "livein_name",
        "gpio_block",
        "gpio_value",
        "operation",
        "args",
        "phi_block",
        "phi_inputs",
    ];
    format!(
        "SemanticExpr({})",
        keys.into_iter()
            .zip(fields)
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
