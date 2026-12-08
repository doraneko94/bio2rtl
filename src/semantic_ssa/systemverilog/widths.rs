//! Track the input bits each stored value can observe.
use super::values::{Term, View, Widths};
use super::{Map, Model, OpKind, Result, Set, Write};
use num_traits::ToPrimitive;

fn all_gpio(term: Term<'_>, model: &Model, pins: &mut Map<usize, u32>) -> Result<()> {
    match term.view(model)? {
        View::Gpio(b) => {
            pins.insert(b, u32::MAX);
        }
        View::Op(_, args) => {
            for a in args {
                all_gpio(a, model, pins)?
            }
        }
        View::Phi(_, args) => {
            for (_, a) in args {
                all_gpio(a, model, pins)?
            }
        }
        _ => {}
    }
    Ok(())
}
fn demand(term: Term<'_>, mask: u32, model: &Model, pins: &mut Map<usize, u32>) -> Result<()> {
    if mask == 0 {
        return Ok(());
    }
    match term.view(model)? {
        View::Gpio(b) => *pins.entry(b).or_default() |= mask,
        View::Phi(_, args) => {
            for (_, v) in args {
                demand(v, mask, model, pins)?
            }
        }
        View::Op(op, args) => {
            let [a, b] = args.as_slice() else {
                return all_gpio(term, model, pins);
            };
            let (am, bm) = match op {
                OpKind::And => (
                    mask & b.constant(model)?.unwrap_or(u32::MAX),
                    mask & a.constant(model)?.unwrap_or(u32::MAX),
                ),
                OpKind::Xor => (mask, mask),
                OpKind::Or => (
                    mask & !b.constant(model)?.unwrap_or(0),
                    mask & !a.constant(model)?.unwrap_or(0),
                ),
                OpKind::Shl | OpKind::Shr => {
                    let Some(shift) = b.constant(model)? else {
                        return all_gpio(term, model, pins);
                    };
                    (
                        if op == OpKind::Shl {
                            mask >> (shift & 31)
                        } else {
                            mask << (shift & 31)
                        },
                        0,
                    )
                }
                OpKind::Add => {
                    let m = u32::MAX >> mask.leading_zeros();
                    (m, m)
                }
                _ => return all_gpio(term, model, pins),
            };
            demand(*a, am, model, pins)?;
            demand(*b, bm, model, pins)?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn sampled(model: &Model, writes: &[Write], widths: &Widths) -> Result<Map<usize, u32>> {
    let mut pins: Map<_, _> = model.gpio_sample_blocks.iter().map(|&b| (b, 0)).collect();
    let mut ids = Set::new();
    for c in model.branch_conditions.values() {
        ids.extend([c.lhs, c.rhs])
    }
    ids.extend(model.gpio_arguments.iter().map(|&(_, _, i)| i));
    for d in model.semantic_state_definitions.values() {
        ids.extend(d.incoming.iter().map(|&(_, i)| i))
    }
    for id in ids {
        demand(Term::Ssa(id), u32::MAX, model, &mut pins)?
    }
    for w in writes {
        if let Some(e) = &w.expression {
            let bits = widths
                .get(&w.family)
                .and_then(ToPrimitive::to_u32)
                .unwrap_or(32)
                .clamp(1, 32);
            demand(Term::Register(e), u32::MAX >> (32 - bits), model, &mut pins)?;
        }
    }
    for mask in pins.values_mut() {
        if *mask == 0 {
            *mask = u32::MAX
        }
    }
    Ok(pins)
}
fn value_width(
    term: Term<'_>,
    model: &Model,
    widths: &Widths,
    semantic: &Map<String, u32>,
) -> Result<u32> {
    Ok(match term.view(model)? {
        View::Constant(v) => (32 - v.leading_zeros()).max(1),
        View::State(n) => widths
            .get(n)
            .and_then(ToPrimitive::to_u32)
            .unwrap_or(32)
            .clamp(1, 32),
        View::Semantic(n) => semantic.get(n).copied().unwrap_or(32),
        View::Phi(_, args) => {
            let mut bits = 1;
            for (_, v) in args {
                bits = bits.max(value_width(v, model, widths, semantic)?)
            }
            bits
        }
        _ => 32,
    })
}
pub(super) fn semantic(model: &Model, widths: &Widths) -> Result<Map<String, u32>> {
    let mut result: Map<_, _> = model
        .semantic_states
        .iter()
        .map(|n| (n.clone(), 1))
        .collect();
    for _ in 0..result.len() + 2 {
        let mut changed = false;
        for n in &model.semantic_states {
            let mut width = 1;
            if let Some(d) = model.semantic_state_definitions.get(n) {
                for &(_, id) in &d.incoming {
                    width = width.max(value_width(Term::Ssa(id), model, widths, &result)?)
                }
            } else {
                width = 32
            }
            if result[n] < width {
                result.insert(n.clone(), width);
                changed = true
            }
        }
        if !changed {
            return Ok(result);
        }
    }
    Err("semantic-state width inference did not converge".into())
}
