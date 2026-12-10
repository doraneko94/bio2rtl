//! Lower arguments of BIO GPIO writes in instruction order, preserving loop-carried control values.
use super::{Defs, definitions, number};
use crate::{
    bitwidth::stack,
    event_relation::quoted_name,
    lower::{IrBlock, IrOp, OpKind},
};
use serde::Serialize;
use serde_json::Number;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
type Result<T> = std::result::Result<T, String>;
type Id = usize;
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
enum Expr {
    Const { value: Number },
    State { state_family: String },
    Gpio { gpio_value: String },
    ControlState { control_state_name: String },
    Livein { livein_name: String },
    Op { operation: OpKind, args: Vec<Id> },
}
#[derive(Serialize)]
struct Effect {
    block_id: usize,
    kind: OpKind,
    source_value: String,
    expression: Id,
    address: Option<u64>,
}
#[derive(Serialize)]
pub(super) struct Effects {
    nodes: Vec<Expr>,
    effects: Vec<Effect>,
    counts: Map<OpKind, usize>,
}
struct Builder<'a> {
    defs: Defs<'a>,
    regs: &'a Map<String, Number>,
    cache: Map<String, Id>,
    active: Set<String>,
    nodes: Vec<Expr>,
}
impl Builder<'_> {
    fn node(&mut self, n: Expr) -> Id {
        let id = self.nodes.len();
        self.nodes.push(n);
        id
    }
    fn value(&mut self, v: &str) -> Result<Id> {
        let v = v.trim();
        if let Some(n) = if v == "x0" { Some(0.into()) } else { number(v) } {
            return Ok(self.node(Expr::Const { value: n }));
        }
        if let Some(&id) = self.cache.get(v) {
            return Ok(id);
        }
        let expr = if let Some(f) = stack(v).filter(|f| self.regs.contains_key(*f)) {
            Expr::State {
                state_family: f.into(),
            }
        } else if let Some(&op) = self.defs.get(v) {
            if op.kind == OpKind::Assign
                && let Some(arg) = op.args.first()
            {
                let id = self.value(arg)?;
                self.cache.insert(v.into(), id);
                return Ok(id);
            }
            self.operation(v, op)?
        } else if v
            .strip_prefix('x')
            .and_then(|v| v.strip_suffix("_0"))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        {
            Expr::Livein {
                livein_name: v.into(),
            }
        } else {
            return Err(format!("missing control SSA definition: {v}"));
        };
        let id = self.node(expr);
        self.cache.insert(v.into(), id);
        Ok(id)
    }
    fn operation(&mut self, v: &str, op: &IrOp) -> Result<Expr> {
        match op.kind {
            OpKind::Const => {
                let a = op
                    .args
                    .first()
                    .ok_or_else(|| format!("{v}: CONST without args"))?;
                Ok(Expr::Const {
                    value: number(a)
                        .ok_or_else(|| format!("{v}: cannot evaluate CONST {}", quoted_name(a)))?,
                })
            }
            OpKind::GpioRead => Ok(Expr::Gpio {
                gpio_value: v.into(),
            }),
            OpKind::Phi => {
                let state = Expr::ControlState {
                    control_state_name: format!("control_{v}"),
                };
                if self.active.contains(v) {
                    return Ok(state);
                }
                let mut inputs = Vec::new();
                for arg in &op.args {
                    let (p, a) = arg
                        .split_once('=')
                        .ok_or_else(|| format!("{v}: malformed PHI arg {}", quoted_name(arg)))?;
                    let _ = p
                        .trim()
                        .strip_prefix("BB")
                        .unwrap_or(p.trim())
                        .parse::<i64>()
                        .map_err(|e| e.to_string())?;
                    inputs.push(a);
                }
                self.active.insert(v.into());
                for arg in inputs {
                    self.value(arg)?;
                }
                self.active.remove(v);
                Ok(state)
            }
            OpKind::Add
            | OpKind::And
            | OpKind::Or
            | OpKind::Xor
            | OpKind::Ult
            | OpKind::Shl
            | OpKind::Shr => {
                let args: Vec<_> = op
                    .args
                    .iter()
                    .map(|a| self.value(a))
                    .collect::<Result<_>>()?;
                if args.len() != 2 {
                    return Err(format!(
                        "{v}: {} expected 2 operands, got {} from {}",
                        op.kind.name(),
                        args.len(),
                        crate::semantic_literal::repr(&serde_json::json!(op.args))
                    ));
                }
                Ok(Expr::Op {
                    operation: op.kind,
                    args,
                })
            }
            k => Err(format!("{v}: unsupported control operation {}", k.name())),
        }
    }
}
pub(super) fn recover(blocks: &[IrBlock], regs: &Map<String, Number>) -> Result<Effects> {
    let mut builder = Builder {
        defs: definitions(blocks),
        regs,
        cache: Map::new(),
        active: Set::new(),
        nodes: Vec::new(),
    };
    let mut effects = Vec::new();
    let mut counts = Map::from([
        (OpKind::GpioSet, 0),
        (OpKind::GpioClearN, 0),
        (OpKind::GpioDirSet, 0),
        (OpKind::GpioDirClear, 0),
        (OpKind::GpioMask, 0),
    ]);
    for b in blocks {
        for op in &b.ops {
            if op.kind == OpKind::GpioWrite {
                counts.entry(op.kind).or_default();
            }
            let Some(count) = counts.get_mut(&op.kind) else {
                continue;
            };
            let [arg] = op.args.as_slice() else {
                return Err(format!(
                    "BB{} {}: expected exactly 1 operand, got {}",
                    b.id,
                    op.kind.name(),
                    op.args.len()
                ));
            };
            let expression = builder.value(arg)?;
            effects.push(Effect {
                block_id: b.id,
                kind: op.kind,
                source_value: arg.clone(),
                expression,
                address: op.address,
            });
            *count += 1;
        }
    }
    Ok(Effects {
        nodes: builder.nodes,
        effects,
        counts,
    })
}

impl Effects {
    pub(super) fn count(&self) -> usize {
        self.effects.len()
    }
    pub(super) fn console(&self, out: &mut String) {
        use std::fmt::Write;
        let counts = self
            .counts
            .iter()
            .map(|(kind, n)| (kind.name(), n))
            .collect::<Map<_, _>>();
        for (name, n) in counts {
            writeln!(out, "{name:18}: {n}").unwrap();
        }
        writeln!(
            out,
            "blocks affected   : {}",
            self.effects
                .iter()
                .map(|e| e.block_id)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        )
        .unwrap();
    }

    fn expression_state_reads(&self) -> Vec<Set<&str>> {
        let mut deps: Vec<Set<&str>> = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let mut set = Set::new();
            match n {
                Expr::State { state_family } => {
                    set.insert(state_family.as_str());
                }
                Expr::Op { args, .. } => {
                    for &id in args {
                        set.extend(&deps[id])
                    }
                }
                _ => {}
            }
            deps.push(set);
        }
        deps
    }

    pub(super) fn effect_state_reads(&self) -> Vec<(usize, OpKind, Set<&str>)> {
        let deps = self.expression_state_reads();
        self.effects
            .iter()
            .map(|e| (e.block_id, e.kind, deps[e.expression].clone()))
            .collect()
    }

    pub(super) fn state_fanout(&self) -> Map<String, Map<String, usize>> {
        let deps = self.expression_state_reads();
        let mut fanout: Map<_, Map<_, _>> = Map::new();
        for e in &self.effects {
            for &f in &deps[e.expression] {
                *fanout
                    .entry(f.to_owned())
                    .or_default()
                    .entry(e.kind.name().into())
                    .or_default() += 1;
            }
        }
        fanout
    }
}

impl Effects {
    pub(super) fn transition_actions(&self) -> Map<usize, Vec<(String, String)>> {
        // The expression's textual identity is present in the published transition
        // certificates. Format each unique referenced expression just once.
        let mut actions: Map<_, Vec<_>> = Map::new();
        let mut rendered: Map<Id, String> = Map::new();
        for e in &self.effects {
            let expr = rendered
                .entry(e.expression)
                .or_insert_with(|| self.expression_text(e.expression));
            actions
                .entry(e.block_id)
                .or_default()
                .push((e.kind.name().into(), expr.clone()));
        }
        actions
    }
    fn expression_text(&self, id: Id) -> String {
        let none = "None".to_string();
        let (mut value, mut family, mut state, mut gpio, mut operation, mut livein) = (
            none.clone(),
            none.clone(),
            none.clone(),
            none.clone(),
            none.clone(),
            none,
        );
        let mut args = "()".to_string();
        let kind = match &self.nodes[id] {
            Expr::Const { value: n } => {
                value = n.to_string();
                "CONST"
            }
            Expr::State { state_family: n } => {
                family = quoted_name(n);
                "STATE"
            }
            Expr::ControlState {
                control_state_name: n,
            } => {
                state = quoted_name(n);
                "CONTROL_STATE"
            }
            Expr::Gpio { gpio_value: n } => {
                gpio = quoted_name(n);
                "GPIO"
            }
            Expr::Livein { livein_name: n } => {
                livein = quoted_name(n);
                "LIVEIN"
            }
            Expr::Op {
                operation: op,
                args: children,
            } => {
                operation = quoted_name(op.name());
                let children = children
                    .iter()
                    .map(|&i| self.expression_text(i))
                    .collect::<Vec<_>>();
                args = format!(
                    "({}{})",
                    children.join(", "),
                    if children.len() == 1 { "," } else { "" }
                );
                "OP"
            }
        };
        format!(
            "ControlExpr(kind='{kind}', value={value}, state_family={family}, control_state_name={state}, gpio_value={gpio}, operation={operation}, args={args}, phi_inputs=(), livein_name={livein})"
        )
    }
}
