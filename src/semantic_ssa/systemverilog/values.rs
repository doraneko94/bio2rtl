//! Walk both SSA and lowered register expressions with the same RV32 operators.
use super::{
    Graph, Id, Map, Model, Node, OpKind, Result, edge, identifier, register, sample, semantic,
};
use crate::edge_model::Expr;
use num_bigint::{BigInt, BigUint};
use num_traits::ToPrimitive;
use serde_json::Number;

pub(super) type Widths = Map<String, BigUint>;
#[derive(Clone, Copy)]
pub(super) enum Term<'a> {
    Ssa(Id),
    Register(&'a Expr),
}
pub(super) enum View<'a> {
    Constant(u32),
    State(&'a str),
    Semantic(&'a str),
    Gpio(usize),
    Livein(&'a str),
    Op(OpKind, Vec<Term<'a>>),
    Phi(usize, Vec<(i64, Term<'a>)>),
}
fn word(n: &Number) -> Result<u32> {
    let v: BigInt = n
        .to_string()
        .parse()
        .map_err(|_| "non-integer semantic constant")?;
    Ok((v & BigInt::from(u32::MAX)).to_u32().unwrap())
}
impl<'a> Term<'a> {
    pub fn view(self, m: &'a Model) -> Result<View<'a>> {
        Ok(match self {
            Self::Ssa(id) => match &m.nodes[id] {
                Node::Const { value } => View::Constant(word(value)?),
                Node::State { state_family } => View::State(state_family),
                Node::SemanticState {
                    semantic_state_name,
                } => View::Semantic(semantic_state_name),
                Node::Gpio { gpio_block, .. } => View::Gpio(*gpio_block),
                Node::Livein { livein_name } => View::Livein(livein_name),
                Node::Op { operation, args } => {
                    View::Op(*operation, args.iter().copied().map(Self::Ssa).collect())
                }
                Node::Phi {
                    phi_block,
                    phi_inputs,
                } => View::Phi(
                    *phi_block,
                    phi_inputs.iter().map(|&(p, i)| (p, Self::Ssa(i))).collect(),
                ),
            },
            Self::Register(e) => match e {
                Expr::Const { value } => View::Constant(word(value)?),
                Expr::State { state_family } => View::State(state_family),
                Expr::Op { operation, args } => {
                    View::Op(*operation, args.iter().map(Self::Register).collect())
                }
                Expr::Gpio { gpio_value } => {
                    let block = m
                        .expressions
                        .get(gpio_value)
                        .and_then(|&i| match m.nodes[i] {
                            Node::Gpio { gpio_block, .. } => Some(gpio_block),
                            _ => None,
                        });
                    View::Gpio(block.ok_or_else(|| {
                        format!("cannot resolve structural GPIO sample {gpio_value}")
                    })?)
                }
                Expr::Semantic { semantic_value } => {
                    let id = *m.expressions.get(semantic_value).ok_or_else(|| {
                        format!("missing semantic SSA expression {semantic_value}")
                    })?;
                    return Self::Ssa(id).view(m);
                }
            },
        })
    }
    pub fn constant(self, m: &'a Model) -> Result<Option<u32>> {
        Ok(match self {
            Self::Register(Expr::Const { value }) => Some(word(value)?),
            Self::Ssa(i) => match &m.nodes[i] {
                Node::Const { value } => Some(word(value)?),
                _ => None,
            },
            _ => None,
        })
    }
}
pub(super) fn render(
    term: Term<'_>,
    model: &Model,
    widths: &Widths,
    graph: &Graph<'_>,
) -> Result<String> {
    Ok(match term.view(model)? {
        View::Constant(v) => format!("32'h{v:08X}"),
        View::State(n) => {
            let width = widths
                .get(n)
                .ok_or_else(|| format!("missing state width for {n}"))?;
            let reg = register(n);
            if let Some(w) = width.to_u32().filter(|&w| w < 32) {
                format!("{{{{{}{{1'b0}}}}, {reg}}}", 32 - w)
            } else {
                reg
            }
        }
        View::Semantic(n) => semantic(n),
        View::Gpio(b) => sample(b),
        View::Livein(n) => {
            if !model.liveins.contains(n) {
                return Err("invalid LIVEIN".into());
            }
            format!("livein_{}", identifier(n))
        }
        View::Op(op, args) => {
            let [a, b] = args.as_slice() else {
                return Err("expression requires 2 operands".into());
            };
            let operator = match op {
                OpKind::Add => "+",
                OpKind::And => "&",
                OpKind::Or => "|",
                OpKind::Xor => "^",
                OpKind::Ult => "<",
                OpKind::Shl => "<<",
                OpKind::Shr => ">>",
                _ => return Err("unsupported expression operation".into()),
            };
            let lhs = render(*a, model, widths, graph)?;
            let mut rhs = render(*b, model, widths, graph)?;
            if matches!(op, OpKind::Shl | OpKind::Shr) && b.constant(model)?.is_none_or(|k| k >= 32)
            {
                rhs = format!("({rhs} & 32'd31)");
            }
            format!("({lhs} {operator} {rhs})")
        }
        View::Phi(b, inputs) => {
            let mut text = "32'd0".into();
            for (pred, val) in inputs.iter().rev() {
                if let Ok(p) = usize::try_from(*pred)
                    && graph.pairs.contains(&(p, b))
                {
                    text = format!(
                        "({} ? {} : {text})",
                        edge(&graph.token, p, b),
                        render(*val, model, widths, graph)?
                    );
                }
            }
            text
        }
    })
}
pub(super) fn condition(
    model: &Model,
    source: usize,
    widths: &Widths,
    graph: &Graph<'_>,
) -> Result<String> {
    let c = model
        .branch_conditions
        .get(&source)
        .ok_or_else(|| format!("missing condition BB{source:03}"))?;
    let a = render(Term::Ssa(c.lhs), model, widths, graph)?;
    let b = render(Term::Ssa(c.rhs), model, widths, graph)?;
    Ok(match c.operation {
        "EQ" => format!("({a} == {b})"),
        "NE" => format!("({a} != {b})"),
        "ULT" => format!("($unsigned({a}) < $unsigned({b}))"),
        "UGE" => format!("($unsigned({a}) >= $unsigned({b}))"),
        "NOT_SLT" => format!("($signed({a}) >= $signed({b}))"),
        "SLT" => format!("($signed({a}) < $signed({b}))"),
        op => return Err(format!("unsupported condition {op}")),
    })
}
