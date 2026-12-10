//! Identify branch conditions that share a Boolean predicate, and the state each reads.
use super::{Id, Map, Model, Node, Set};
use indexmap::IndexMap;
use num_bigint::{BigInt, BigUint};
use serde::Serialize;
use serde_json::Number;

#[derive(Default, Clone)]
struct Dependencies {
    physical: Set<String>,
    semantic: Set<String>,
    gpio: Set<usize>,
}
impl Dependencies {
    fn merge(&mut self, other: &Self) {
        self.physical.extend(other.physical.iter().cloned());
        self.semantic.extend(other.semantic.iter().cloned());
        self.gpio.extend(&other.gpio);
    }
    fn class(&self) -> &'static str {
        match (
            !self.physical.is_empty(),
            !self.semantic.is_empty(),
            !self.gpio.is_empty(),
        ) {
            (false, false, true) => "GPIO_ONLY",
            (true, false, false) => "PHYSICAL_ONLY",
            (false, true, false) => "SEMANTIC_ONLY",
            (false, false, false) => "CONSTANT_ONLY",
            _ => "MIXED",
        }
    }
}
#[derive(Serialize)]
pub(super) struct Predicates {
    pub(super) unique_predicates: IndexMap<String, Vec<usize>>,
    pub(super) physical_families: Set<String>,
    pub(super) semantic_states: Set<String>,
    pub(super) gpio_blocks: Set<usize>,
    pub(super) physical_bits: Number,
    pub(super) predicate_classes: Map<&'static str, usize>,
    pub(super) per_family_predicates: Map<String, Set<String>>,
}
struct Operand {
    key: String,
    deps: Dependencies,
}

impl Model {
    pub(super) fn branch_operands(&self) -> Set<Id> {
        self.operand_closure(
            self.branch_conditions
                .values()
                .flat_map(|c| [c.lhs, c.rhs])
                .collect(),
        )
    }
    pub(super) fn operand_closure(&self, mut pending: Vec<Id>) -> Set<Id> {
        let mut needed = Set::new();
        while let Some(i) = pending.pop() {
            if !needed.insert(i) {
                continue;
            }
            match &self.nodes[i] {
                Node::Op { args, .. } => pending.extend(args),
                Node::Phi { phi_inputs, .. } => pending.extend(phi_inputs.iter().map(|&(_, i)| i)),
                _ => {}
            }
        }
        needed
    }
}

pub(super) fn analyze(
    model: &Model,
    widths: &Map<String, Option<Number>>,
) -> Result<Predicates, String> {
    let needed = model.branch_operands();
    let mut operands: Map<Id, Operand> = Map::new();
    for i in needed {
        let mut deps = Dependencies::default();
        let key = match &model.nodes[i] {
            Node::Const { value } => {
                let n: BigInt = value
                    .to_string()
                    .parse()
                    .map_err(|_| "non-integer in branch condition")?;
                format!("C:{}", n & BigInt::from(u32::MAX))
            }
            Node::State { state_family } => {
                deps.physical.insert(state_family.clone());
                format!("S:{state_family}")
            }
            Node::SemanticState {
                semantic_state_name,
            } => {
                deps.semantic.insert(semantic_state_name.clone());
                format!("SS:{semantic_state_name}")
            }
            Node::Gpio { gpio_block, .. } => {
                deps.gpio.insert(*gpio_block);
                format!("G:{gpio_block}")
            }
            Node::Livein { livein_name } => format!("L:{livein_name}"),
            Node::Op { operation, args } => {
                let parts: Vec<_> = args
                    .iter()
                    .map(|id| {
                        deps.merge(&operands[id].deps);
                        operands[id].key.as_str()
                    })
                    .collect();
                format!("{}({})", operation.name(), parts.join(","))
            }
            Node::Phi {
                phi_block,
                phi_inputs,
            } => {
                let parts: Vec<_> = phi_inputs
                    .iter()
                    .map(|(p, id)| {
                        let a = &operands[id];
                        deps.merge(&a.deps);
                        format!("{p}:{}", a.key)
                    })
                    .collect();
                format!("PHI@{phi_block}({})", parts.join(","))
            }
        };
        operands.insert(i, Operand { key, deps });
    }
    let mut unique_predicates: IndexMap<_, Vec<_>> = IndexMap::new();
    let mut all = Dependencies::default();
    let mut predicate_classes = Map::new();
    let mut per_family_predicates: Map<_, Set<_>> = Map::new();
    for (&b, c) in &model.branch_conditions {
        let (a, z) = (&operands[&c.lhs], &operands[&c.rhs]);
        let (lhs, rhs) = if matches!(c.operation, "EQ" | "NE") && z.key < a.key {
            (&z.key, &a.key)
        } else {
            (&a.key, &z.key)
        };
        let key = format!("{}({lhs},{rhs})", c.operation);
        let mut deps = a.deps.clone();
        deps.merge(&z.deps);
        *predicate_classes.entry(deps.class()).or_default() += 1;
        for name in &deps.physical {
            per_family_predicates
                .entry(name.clone())
                .or_default()
                .insert(key.clone());
        }
        all.merge(&deps);
        unique_predicates.entry(key).or_default().push(b);
    }
    let mut bits = BigUint::default();
    for f in &all.physical {
        bits += match widths.get(f).and_then(Option::as_ref) {
            Some(n) => n
                .to_string()
                .parse::<BigUint>()
                .map_err(|_| format!("invalid width for {f}"))?,
            None => 32u8.into(),
        };
    }
    Ok(Predicates {
        unique_predicates,
        physical_families: all.physical,
        semantic_states: all.semantic,
        gpio_blocks: all.gpio,
        physical_bits: bits.to_string().parse().expect("width"),
        predicate_classes,
        per_family_predicates,
    })
}
