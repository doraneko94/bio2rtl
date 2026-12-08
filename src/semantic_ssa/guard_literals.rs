//! Describe both outcomes of a branch using the same GPIO and state tests as event recovery.
use super::{Id, Map, Model, Node, polling::Test};

impl Model {
    pub(crate) fn guard_literals(&self) -> Map<usize, [String; 2]> {
        const PHYSICAL: u8 = 1;
        const SEMANTIC: u8 = 2;
        const GPIO: u8 = 4;
        const LIVEIN: u8 = 8;
        let mut operands: Map<Id, (u8, String)> = Map::new();
        for id in self.branch_operands() {
            let row = match &self.nodes[id] {
                Node::Const { value } => (0, value.to_string()),
                Node::State { state_family } => (PHYSICAL, format!("STATE({state_family})")),
                Node::SemanticState {
                    semantic_state_name,
                } => (SEMANTIC, format!("SEM({semantic_state_name})")),
                Node::Gpio { gpio_block, .. } => (GPIO, format!("GPIO@BB{gpio_block:03}")),
                Node::Livein { livein_name } => (LIVEIN, format!("LIVEIN({livein_name})")),
                Node::Op { operation, args } => {
                    let deps = args.iter().fold(0, |d, a| d | operands[a].0);
                    let terms = args
                        .iter()
                        .map(|a| operands[a].1.as_str())
                        .collect::<Vec<_>>()
                        .join(",");
                    (deps, format!("{}({terms})", operation.name()))
                }
                Node::Phi {
                    phi_block,
                    phi_inputs,
                } => (
                    phi_inputs.iter().fold(0, |d, (_, i)| d | operands[i].0),
                    format!("PHI@{phi_block}"),
                ),
            };
            operands.insert(id, row);
        }
        self.branch_conditions
            .iter()
            .map(|(&b, c)| {
                let atom = self.phase_test(c);
                let outcomes = [false, true].map(|truth| {
                    if let Some((atom, level)) = &atom {
                        let level = usize::from(*level == truth);
                        return match atom {
                            Test::Gpio(block, bit) => {
                                format!("GPIO_LEVEL:GPIO@BB{block:03}[{bit}]={level}")
                            }
                            Test::Physical(f) => {
                                format!("PHYSICAL_STATE:STATE({f})={level}")
                            }
                            Test::State(f) => format!("SEMANTIC_STATE:STATE({f})={level}"),
                        };
                    }
                    let (left, right) = (&operands[&c.lhs], &operands[&c.rhs]);
                    let category = match left.0 | right.0 {
                        PHYSICAL => "PHYSICAL_STATE",
                        SEMANTIC => "SEMANTIC_STATE",
                        GPIO => "GPIO_LEVEL",
                        _ => "OTHER",
                    };
                    let neg = if truth { "" } else { "NOT_" };
                    format!(
                        "{category}:BB{b:03}:{neg}{}({},{})",
                        c.operation, left.1, right.1
                    )
                });
                (b, outcomes)
            })
            .collect()
    }
}
