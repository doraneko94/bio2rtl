//! Classify register update expressions and share their structural nodes across edges.
pub(super) mod behavior;
use super::{Expr, Write};
use crate::lower::OpKind;
use indexmap::IndexMap;
use num_bigint::BigUint;
use serde::Serialize;
use serde_json::Number;
use std::collections::{BTreeMap as Map, BTreeSet as Set, HashMap};

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Kind {
    UpCounter,
    DownCounter,
    ShiftLeftInsert,
    LoadConst,
    StateCopy,
    GenericExpr,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::UpCounter => "UP_COUNTER",
            Self::DownCounter => "DOWN_COUNTER",
            Self::ShiftLeftInsert => "SHIFT_LEFT_INSERT",
            Self::LoadConst => "LOAD_CONST",
            Self::StateCopy => "STATE_COPY",
            Self::GenericExpr => "GENERIC_EXPR",
        }
    }
}

const KINDS: [Kind; 6] = [
    Kind::UpCounter,
    Kind::DownCounter,
    Kind::ShiftLeftInsert,
    Kind::LoadConst,
    Kind::StateCopy,
    Kind::GenericExpr,
];
#[derive(Serialize)]
struct Pattern {
    kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    shift_amount: Option<Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    insert_operand: Option<usize>,
}
fn classify(family: &str, expr: &Expr) -> Pattern {
    let mut shift_amount = None;
    let mut insert_operand = None;
    let kind = match expr {
        Expr::Const { .. } => Kind::LoadConst,
        Expr::State { .. } => Kind::StateCopy,
        Expr::Op {
            operation: OpKind::Add,
            args,
        } => {
            let step = if let [a, b] = args.as_slice() {
                [(a, b), (b, a)]
                    .into_iter()
                    .find_map(|(lhs, rhs)| match (lhs, rhs) {
                        (Expr::State { state_family }, Expr::Const { value })
                            if state_family == family =>
                        {
                            value.as_i64()
                        }
                        _ => None,
                    })
            } else {
                None
            };
            match step {
                Some(1) => Kind::UpCounter,
                Some(-1) => Kind::DownCounter,
                _ => Kind::GenericExpr,
            }
        }
        Expr::Op {
            operation: OpKind::Or,
            args,
        } if args.len() == 2 => {
            if let Some((i, Expr::Op { args: shift, .. })) =
                args.iter().enumerate().find(|(_, v)| {
                    matches!(
                        v,
                        Expr::Op {
                            operation: OpKind::Shl,
                            ..
                        }
                    )
                })
                && let [Expr::State { state_family }, Expr::Const { value }] = shift.as_slice()
                && state_family == family
            {
                shift_amount = Some(value.clone());
                insert_operand = Some(1 - i);
                Kind::ShiftLeftInsert
            } else {
                Kind::GenericExpr
            }
        }
        _ => Kind::GenericExpr,
    };
    Pattern {
        kind,
        shift_amount,
        insert_operand,
    }
}
#[derive(Serialize)]
struct Register {
    name: String,
    width: Number,
    hardware_kind: &'static str,
}
fn register_kind(kinds: Option<&Set<Kind>>) -> (&'static str, &'static str) {
    let Some(kinds) = kinds else {
        return ("REGISTER", "REGISTER");
    };
    if kinds.contains(&Kind::ShiftLeftInsert) {
        return ("SHIFT_REGISTER", "SHIFT_REGISTER");
    }
    match (
        kinds.contains(&Kind::UpCounter),
        kinds.contains(&Kind::DownCounter),
    ) {
        (true, false) => ("UP_COUNTER", "COUNTER_UP"),
        (false, true) => ("DOWN_COUNTER", "COUNTER_DOWN"),
        _ => ("REGISTER", "REGISTER"),
    }
}
#[derive(Default, Serialize)]
struct Node {
    id: String,
    kind: String,
    width: Option<Number>,
    family: Option<String>,
    value: Option<Number>,
    inputs: Vec<String>,
}
#[derive(Serialize)]
struct NodeWrite {
    source_block: usize,
    target_block: usize,
    state_node: String,
    expression_node: String,
}
#[derive(Default, Serialize)]
struct Netlist {
    nodes: IndexMap<String, Node>,
    state_nodes: Map<String, String>,
    writes: Vec<NodeWrite>,
    primitive_counts: Map<String, usize>,
}
impl Netlist {
    fn add(&mut self, node: Node) {
        *self.primitive_counts.entry(node.kind.clone()).or_default() += 1;
        self.nodes.insert(node.id.clone(), node);
    }
    fn expression<'a>(
        &mut self,
        e: &'a Expr,
        cache: &mut HashMap<&'a Expr, String>,
    ) -> Result<String, String> {
        if let Expr::State { state_family } = e {
            return self
                .state_nodes
                .get(state_family)
                .cloned()
                .ok_or_else(|| format!("Unknown state family {state_family}"));
        }
        if let Some(id) = cache.get(e) {
            return Ok(id.clone());
        }
        let mut node = Node::default();
        let (prefix, kind) = match e {
            Expr::State { .. } => unreachable!(),
            Expr::Const { value } => {
                node.value = Some(value.clone());
                ("const".into(), "CONST".into())
            }
            Expr::Gpio { gpio_value } => {
                node.family = Some(gpio_value.clone());
                ("gpio".into(), "GPIO_INPUT".into())
            }
            Expr::Semantic { semantic_value } => {
                node.family = Some(semantic_value.clone());
                ("semantic".into(), "SEMANTIC_INPUT".into())
            }
            Expr::Op { operation, args } => {
                node.inputs = args
                    .iter()
                    .map(|a| self.expression(a, cache))
                    .collect::<Result<_, _>>()?;
                let name = operation.name();
                (name.to_ascii_lowercase(), name.into())
            }
        };
        let id = format!("{prefix}_{}", cache.len());
        node.id = id.clone();
        node.kind = kind;
        self.add(node);
        cache.insert(e, id.clone());
        Ok(id)
    }
}
#[derive(Serialize)]
struct EdgeWrites {
    source_block: usize,
    target_block: usize,
    patterns: Vec<usize>,
}
#[derive(Serialize)]
pub(super) struct Structure {
    gpio: super::gpio::Effects,
    patterns: Vec<Pattern>,
    pattern_counts: Map<Kind, usize>,
    registers: Map<String, Register>,
    edge_writes: Vec<EdgeWrites>,
    total_register_bits: Number,
    netlist: Netlist,
}
pub(super) fn recover(
    blocks: &[crate::lower::IrBlock],
    writes: &[Write],
    widths: &Map<String, Number>,
) -> Result<Structure, String> {
    let mut patterns = Vec::new();
    let mut families: Map<&str, Set<Kind>> = Map::new();
    let mut pattern_counts: Map<_, _> = KINDS.into_iter().map(|k| (k, 0)).collect();
    let mut edges: IndexMap<_, Vec<usize>> = IndexMap::new();
    let mut expressions = Vec::new();
    for w in writes {
        let Some(expr) = &w.expression else { continue };
        let p = classify(&w.family, expr);
        *pattern_counts.get_mut(&p.kind).unwrap() += 1;
        families.entry(&w.family).or_default().insert(p.kind);
        edges
            .entry((w.source_block, w.target_block))
            .or_default()
            .push(patterns.len());
        expressions.push((&w.family, expr));
        patterns.push(p);
    }
    let mut netlist = Netlist::default();
    let mut registers = Map::new();
    let mut bits = BigUint::default();
    for (family, width) in widths {
        bits += width
            .to_string()
            .parse::<BigUint>()
            .map_err(|_| format!("invalid width for {family}"))?;
        let (hardware_kind, primitive) = register_kind(families.get(family.as_str()));
        registers.insert(
            family.clone(),
            Register {
                name: family.clone(),
                width: width.clone(),
                hardware_kind,
            },
        );
        let id = format!("state_{}", netlist.state_nodes.len());
        netlist.state_nodes.insert(family.clone(), id.clone());
        netlist.add(Node {
            id,
            kind: primitive.into(),
            width: Some(width.clone()),
            family: Some(family.clone()),
            ..Node::default()
        });
    }
    let mut cache = HashMap::new();
    for (&(source_block, target_block), updates) in edges.iter().collect::<Map<_, _>>() {
        for &i in updates {
            let (reg, expr) = expressions[i];
            let expression_node = netlist.expression(expr, &mut cache)?;
            let state_node = netlist
                .state_nodes
                .get(reg)
                .ok_or_else(|| format!("Unknown state family {reg}"))?
                .clone();
            netlist.writes.push(NodeWrite {
                source_block,
                target_block,
                state_node,
                expression_node,
            });
        }
    }
    let edge_writes = edges
        .into_iter()
        .map(|((source_block, target_block), patterns)| EdgeWrites {
            source_block,
            target_block,
            patterns,
        })
        .collect();
    Ok(Structure {
        gpio: super::gpio::recover(blocks, widths)?,
        patterns,
        pattern_counts,
        registers,
        edge_writes,
        total_register_bits: bits.to_string().parse().expect("integer width"),
        netlist,
    })
}

impl Structure {
    pub(super) fn pattern_names(&self) -> impl Iterator<Item = String> + '_ {
        self.patterns.iter().map(|p| p.kind.name().to_owned())
    }
    pub(super) fn total_bits(&self) -> &Number {
        &self.total_register_bits
    }
    pub(super) fn width(&self, family: &str) -> Option<&Number> {
        self.registers.get(family).map(|reg| &reg.width)
    }
    pub(super) fn gpio_fanout(&self) -> Map<String, Map<String, usize>> {
        self.gpio.state_fanout()
    }
}

impl Structure {
    pub(super) fn validate(&self, effective: usize) -> Result<(), String> {
        let n = &self.netlist;
        if self.patterns.len() != effective
            || self
                .edge_writes
                .iter()
                .map(|e| e.patterns.len())
                .sum::<usize>()
                != effective
            || n.writes.len() != effective
        {
            return Err("recovered register structure lost edge writes".into());
        }
        if n.state_nodes.len() != self.registers.len()
            || n.nodes
                .values()
                .flat_map(|node| &node.inputs)
                .any(|id| !n.nodes.contains_key(id))
            || n.writes.iter().any(|w| {
                !n.nodes.contains_key(&w.state_node) || !n.nodes.contains_key(&w.expression_node)
            })
        {
            return Err("invalid structural state or expression connection".into());
        }
        Ok(())
    }
    pub(super) fn transition_actions(&self) -> Map<usize, Vec<(String, String)>> {
        self.gpio.transition_actions()
    }
}

impl Structure {
    pub(super) fn console(
        &self,
        out: &mut String,
        regions: &super::regions::Regions,
        ssa: &crate::semantic_ssa::Model,
    ) {
        use super::frontend::console::heading;
        use std::fmt::Write;
        writeln!(out,"persistent states     : {}\npersistent state bits : {}\nstructural nodes      : {}\nGPIO sample states    : {}\nsemantic regions      : {}\nGPIO effects          : {}\nsemantic PHI values   : {}\nsemantic live-ins     : {}",self.registers.len(),self.total_register_bits,self.netlist.nodes.len(),regions.samples().len(),regions.reachable().len(),self.gpio.count(),ssa.phi_count(),ssa.livein_count()).unwrap();
        heading(out, "INFERRED HARDWARE PRIMITIVES");
        for (name, n) in &self.netlist.primitive_counts {
            writeln!(out, "{name:20}: {n}").unwrap();
        }
        heading(out, "INFERRED STATE STRUCTURE");
        for (name, id) in &self.netlist.state_nodes {
            let node = &self.netlist.nodes[id];
            let width = node
                .width
                .as_ref()
                .map_or_else(|| "?".into(), ToString::to_string);
            writeln!(out, "{name:32} {width:>2} bit {}", node.kind).unwrap();
        }
        heading(out, "GPIO EFFECT RESULT");
        self.gpio.console(out);
    }
}
