//! SSA construction for registers and promoted BIO stack slots.
use crate::dominance::Dominance;
use crate::lower::{IrBlock, IrOp, OpKind};
use crate::prepare::Prepared;
use regex::{Captures, Regex};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static BRANCH_REGISTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bx(?:[1-9]|[12][0-9]|3[01])\b").unwrap());
static STACK_SLOT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^stack_[A-Za-z0-9_]+_[mp]\d+$").unwrap());

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Namespace {
    #[serde(rename = "REGISTER")]
    Register,
    #[serde(rename = "STACK")]
    State,
}

// Numeric register ordering and lexical slot ordering are both significant for PHIs.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Variable {
    Register(u8),
    State(String),
}

impl Variable {
    fn name(&self) -> String {
        match self {
            Self::Register(n) => format!("x{n}"),
            Self::State(name) => name.clone(),
        }
    }
}

impl Namespace {
    fn variable(self, name: &str) -> Option<Variable> {
        match self {
            Self::Register => {
                let digits = name.strip_prefix('x')?;
                if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                digits
                    .parse::<u8>()
                    .ok()
                    .filter(|n| (1..=31).contains(n))
                    .map(Variable::Register)
            }
            Self::State => STACK_SLOT
                .is_match(name)
                .then(|| Variable::State(name.into())),
        }
    }

    fn definition(self, op: &IrOp) -> Option<Variable> {
        use OpKind::*;
        match (self, op.kind) {
            (Self::State, StateWrite)
            | (
                Self::Register,
                Const | Assign | Add | And | Or | Xor | Ult | Shl | Shr | GpioRead,
            ) => self.variable(op.dst.as_deref()?),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum DefinitionKind {
    StateDef,
    StatePhi,
    #[serde(untagged)]
    Op(OpKind),
}

#[derive(Debug, Serialize)]
pub struct Definition {
    pub name: String,
    pub base: String,
    pub block_id: usize,
    pub address: Option<u64>,
    kind: DefinitionKind,
}

impl Definition {
    pub(crate) fn is_state_write(&self) -> bool {
        matches!(self.kind, DefinitionKind::StateDef)
    }
}

#[derive(Default)]
struct Versions {
    counts: BTreeMap<String, usize>,
    definitions: BTreeMap<String, Definition>,
}

impl Versions {
    fn define(
        &mut self,
        var: &Variable,
        block_id: usize,
        address: Option<u64>,
        kind: DefinitionKind,
    ) -> String {
        let base = var.name();
        let count = self.counts.entry(base.clone()).or_default();
        *count += 1;
        let name = format!("{base}_{count}");
        self.definitions.insert(
            name.clone(),
            Definition {
                name: name.clone(),
                base,
                block_id,
                address,
                kind,
            },
        );
        name
    }
}

#[derive(Default)]
struct Phi {
    destination: Option<String>,
    incoming: BTreeMap<usize, String>,
}

fn place_phis(
    blocks: &[IrBlock],
    graph: &Dominance,
    ns: Namespace,
) -> Vec<BTreeMap<Variable, Phi>> {
    let mut sites: BTreeMap<Variable, BTreeSet<usize>> = BTreeMap::new();
    for (index, b) in blocks.iter().enumerate() {
        for var in b.ops.iter().filter_map(|op| ns.definition(op)) {
            sites.entry(var).or_default().insert(index);
        }
    }
    let mut phis: Vec<_> = blocks.iter().map(|_| BTreeMap::new()).collect();
    for (var, defs) in sites {
        let mut work: Vec<_> = defs.iter().copied().collect();
        while let Some(i) = work.pop() {
            for &join in &graph.frontier[i] {
                if let std::collections::btree_map::Entry::Vacant(slot) =
                    phis[join].entry(var.clone())
                {
                    slot.insert(Phi::default());
                    if !defs.contains(&join) {
                        work.push(join);
                    }
                }
            }
        }
    }
    phis
}

type Scope = BTreeMap<Variable, String>;

fn current(scope: &Scope, var: &Variable) -> String {
    scope
        .get(var)
        .cloned()
        .unwrap_or_else(|| format!("{}_0", var.name()))
}

fn rename(
    blocks: &mut [IrBlock],
    graph: &Dominance,
    ns: Namespace,
) -> Result<(Versions, usize), String> {
    let mut versions = Versions::default();
    let mut phis = place_phis(blocks, graph, ns);
    // Each child inherits precisely the definitions visible at its immediate dominator.
    // The explicit worklist also handles long dominator chains without recursion.
    let mut work = vec![(graph.entry, Scope::new())];
    while let Some((i, mut scope)) = work.pop() {
        let block = &mut blocks[i];
        for (var, phi) in &mut phis[i] {
            let kind = if ns == Namespace::State {
                DefinitionKind::StatePhi
            } else {
                DefinitionKind::Op(OpKind::Phi)
            };
            let name = versions.define(var, block.id, None, kind);
            scope.insert(var.clone(), name.clone());
            phi.destination = Some(name);
        }
        for op in &mut block.ops {
            for arg in &mut op.args {
                if let Some(var) = ns.variable(arg) {
                    *arg = current(&scope, &var);
                }
            }
            if ns == Namespace::Register && op.kind == OpKind::Branch {
                op.comment = BRANCH_REGISTER
                    .replace_all(&op.comment, |m: &Captures| {
                        current(
                            &scope,
                            &Variable::Register(
                                m[0][1..].parse().expect("regex matched a register"),
                            ),
                        )
                    })
                    .into_owned();
            }
            if let Some(var) = ns.definition(op) {
                let kind = if ns == Namespace::State {
                    op.kind = OpKind::Assign;
                    DefinitionKind::StateDef
                } else {
                    DefinitionKind::Op(op.kind)
                };
                let name = versions.define(&var, block.id, op.address, kind);
                scope.insert(var, name.clone());
                op.dst = Some(name);
            }
        }
        for &succ in &graph.successors[i] {
            for (var, phi) in &mut phis[succ] {
                phi.incoming.insert(block.id, current(&scope, var));
            }
        }
        if let Some((&first, rest)) = graph.children[i].split_first() {
            work.extend(rest.iter().rev().map(|&child| (child, scope.clone())));
            work.push((first, scope));
        }
    }
    let count = phis.iter().map(BTreeMap::len).sum();
    for (block, vars) in blocks.iter_mut().zip(phis) {
        let mut ops = Vec::with_capacity(vars.len() + block.ops.len());
        for (var, phi) in vars {
            let base = var.name();
            let comment = if ns == Namespace::State {
                format!("state={base}")
            } else {
                format!("base={base}")
            };
            ops.push(IrOp {
                kind: OpKind::Phi,
                dst: Some(phi.destination.ok_or("unrenamed PHI")?),
                target: None,
                address: None,
                comment,
                args: phi
                    .incoming
                    .into_iter()
                    .map(|(id, value)| format!("BB{id}={value}"))
                    .collect(),
            });
        }
        ops.append(&mut block.ops);
        block.ops = ops;
        for op in &block.ops {
            if op.dst.as_deref().is_some_and(|s| ns.variable(s).is_some())
                || op.args.iter().any(|arg| ns.variable(arg).is_some())
                || (ns == Namespace::Register
                    && op.kind == OpKind::Branch
                    && BRANCH_REGISTER.is_match(&op.comment))
                || (ns == Namespace::State && op.kind == OpKind::StateWrite)
            {
                return Err(format!("unrenamed {:?} in BB{}", op.kind, block.id));
            }
        }
    }
    Ok((versions, count))
}

#[derive(Debug, Serialize)]
pub struct SsaProgram {
    #[serde(flatten)]
    pub program: Prepared,
    pub entry_block_id: usize,
    pub phi_count: usize,
    pub versions: BTreeMap<String, usize>,
    pub definitions: BTreeMap<String, Definition>,
    pub immediate_dominators: BTreeMap<usize, Option<usize>>,
    pub dominance_frontiers: BTreeMap<usize, Vec<usize>>,
}

pub fn convert(mut program: Prepared, through: Namespace) -> Result<SsaProgram, String> {
    let graph = Dominance::compute(&program.blocks)?;
    let (mut versions, mut phi_count) = rename(&mut program.blocks, &graph, Namespace::Register)?;
    if through == Namespace::State {
        (versions, phi_count) = rename(&mut program.blocks, &graph, Namespace::State)?;
    }
    let blocks = &program.blocks;
    let entry_block_id = blocks[graph.entry].id;
    let immediate_dominators = blocks
        .iter()
        .zip(graph.parent)
        .map(|(b, parent)| (b.id, parent.map(|p| blocks[p].id)))
        .collect();
    let dominance_frontiers = blocks
        .iter()
        .zip(graph.frontier)
        .map(|(b, joins)| {
            let mut ids: Vec<_> = joins.into_iter().map(|i| blocks[i].id).collect();
            ids.sort_unstable();
            (b.id, ids)
        })
        .collect();
    Ok(SsaProgram {
        program,
        entry_block_id,
        phi_count,
        definitions: versions.definitions,
        versions: versions.counts,
        immediate_dominators,
        dominance_frontiers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_conversion_rejects_a_write_to_an_unrecognized_slot() {
        let dis = crate::disassembly::parse_listing("0: 1111  j 0").unwrap();
        let mut program = crate::prepare::prepare(&dis).unwrap();
        program.blocks[0].ops.insert(
            0,
            IrOp {
                kind: OpKind::StateWrite,
                address: Some(0),
                dst: Some("invalid_slot".into()),
                args: vec!["1".into()],
                target: None,
                comment: String::new(),
            },
        );
        let error = convert(program, Namespace::State).unwrap_err();
        assert_eq!(error, "unrenamed StateWrite in BB0");
    }
}
