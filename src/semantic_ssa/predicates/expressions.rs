use super::super::{Id, Map, Model, Node, Set};
use crate::{event_relation::quoted_name, semantic_literal::tuple};
#[derive(Default, Clone, Copy)]
pub(super) struct Atoms {
    pub physical: usize,
    pub semantic: usize,
    pub gpio: usize,
    pub resolved: usize,
    pub ambiguous: usize,
}
impl std::ops::AddAssign for Atoms {
    fn add_assign(&mut self, rhs: Self) {
        self.physical += rhs.physical;
        self.semantic += rhs.semantic;
        self.gpio += rhs.gpio;
        self.resolved += rhs.resolved;
        self.ambiguous += rhs.ambiguous;
    }
}
pub(super) struct Key {
    pub text: String,
    pub atoms: Atoms,
}
type Incoming = Map<usize, usize>;
pub(super) fn conditions(
    model: &Model,
    requests: &Map<(usize, bool), usize>,
    incoming: Option<(&Incoming, &str)>,
) -> Map<(usize, bool), Key> {
    let roots = requests
        .keys()
        .map(|(b, _)| b)
        .collect::<Set<_>>()
        .into_iter()
        .flat_map(|b| {
            [
                model.branch_conditions[b].lhs,
                model.branch_conditions[b].rhs,
            ]
        })
        .collect();
    let mut operands: Map<Id, Key> = Map::new();
    for id in model.operand_closure(roots) {
        let mut atoms = Atoms::default();
        let text = match &model.nodes[id] {
            Node::Const { value } => format!("('CONST', {value})"),
            Node::State { state_family } => {
                atoms.physical = 1;
                format!("('STATE', {})", quoted_name(state_family))
            }
            Node::SemanticState {
                semantic_state_name,
            } => {
                atoms.semantic = 1;
                format!(
                    "('{}', {})",
                    if incoming.is_some() {
                        "HW_STATE"
                    } else {
                        "SEM_STATE"
                    },
                    quoted_name(semantic_state_name)
                )
            }
            Node::Gpio {
                gpio_block,
                gpio_value,
            } => {
                atoms.gpio = 1;
                let v = quoted_name(gpio_value);
                if incoming.is_some() {
                    format!("('GPIO_CURRENT', {v})")
                } else {
                    format!("('GPIO', {gpio_block}, {v})")
                }
            }
            Node::Livein { livein_name } => format!("('LIVEIN', {})", quoted_name(livein_name)),
            Node::Op { operation, args } => {
                let keys = args
                    .iter()
                    .map(|a| {
                        let k = &operands[a];
                        atoms += k.atoms;
                        k.text.clone()
                    })
                    .collect();
                format!("('OP', '{}', {})", operation.name(), tuple(keys))
            }
            Node::Phi {
                phi_block,
                phi_inputs,
            } => {
                if let Some((incoming, ambiguous)) = incoming {
                    let selected = incoming
                        .get(phi_block)
                        .and_then(|&p| i64::try_from(p).ok())
                        .and_then(|p| phi_inputs.iter().find(|(a, _)| *a == p));
                    if let Some((_, id)) = selected {
                        let k = &operands[id];
                        atoms = k.atoms;
                        atoms.resolved += 1;
                        k.text.clone()
                    } else {
                        atoms.ambiguous = 1;
                        let choices: Set<_> = phi_inputs
                            .iter()
                            .map(|(_, a)| {
                                let k = &operands[a];
                                atoms += k.atoms;
                                k.text.clone()
                            })
                            .collect();
                        format!("('{ambiguous}', {})", tuple(choices.into_iter().collect()))
                    }
                } else {
                    let choices = phi_inputs
                        .iter()
                        .map(|(p, a)| {
                            let k = &operands[a];
                            atoms += k.atoms;
                            format!("({p}, {})", k.text)
                        })
                        .collect();
                    format!("('PHI', {})", tuple(choices))
                }
            }
        };
        operands.insert(id, Key { text, atoms });
    }
    requests
        .keys()
        .map(|&(b, truth)| {
            let c = &model.branch_conditions[&b];
            let a = &operands[&c.lhs];
            let z = &operands[&c.rhs];
            let operation = if truth {
                c.operation.to_string()
            } else {
                match c.operation {
                    "EQ" => "NE".into(),
                    "NE" => "EQ".into(),
                    "ULT" => "UGE".into(),
                    "UGE" => "ULT".into(),
                    op => format!("NOT_{op}"),
                }
            };
            let mut atoms = a.atoms;
            atoms += z.atoms;
            (
                (b, truth),
                Key {
                    text: format!("('{operation}', {}, {})", a.text, z.text),
                    atoms,
                },
            )
        })
        .collect()
}
