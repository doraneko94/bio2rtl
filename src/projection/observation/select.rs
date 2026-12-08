//! Factor symbolic payload leaves with overlapping don't-cares across selector cofactors.
use super::{Expr, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap as Map;

pub(super) struct Bit {
    pub name: String,
    pub q: String,
    pub qb: String,
}
impl Bit {
    fn mux(&self, low: Expr, high: Expr) -> Expr {
        let q = Expr::Var(self.q.clone());
        let qb = Expr::Var(self.qb.clone());
        match (&low, &high) {
            _ if low == high => low,
            (_, Expr::Const(false)) => Expr::And(vec![qb, low]),
            (Expr::Const(false), _) => Expr::And(vec![q, high]),
            (_, Expr::Const(true)) => Expr::Or(vec![q, low]),
            (Expr::Const(true), _) => Expr::Or(vec![qb, high]),
            _ => Expr::Mux(Box::new(q), Box::new(low), Box::new(high)),
        }
        .canon()
    }
}
pub(super) fn synth(values: &[Option<Expr>], bits: &[&Bit]) -> Result<Expr> {
    let mut defined = values.iter().flatten();
    let Some(first) = defined.next() else {
        return Ok(Expr::Const(false));
    };
    if defined.all(|v| v == first) {
        return Ok(first.clone());
    }
    let Some((bit, low_bits)) = bits.split_first() else {
        return Err("incompatible cared observation leaves".into());
    };
    let (low, high) = values.split_at(values.len() / 2);
    if low
        .iter()
        .zip(high)
        .all(|(a, b)| a.is_none() || b.is_none() || a == b)
    {
        let merged = low
            .iter()
            .zip(high)
            .map(|(a, b)| a.as_ref().or(b.as_ref()).cloned())
            .collect::<Vec<_>>();
        return synth(&merged, low_bits);
    }
    Ok(bit.mux(synth(low, low_bits)?, synth(high, low_bits)?))
}
fn next_permutation(v: &mut [usize]) -> bool {
    let Some(i) = (0..v.len().saturating_sub(1)).rfind(|&i| v[i] < v[i + 1]) else {
        return false;
    };
    let j = (i + 1..v.len()).rfind(|&j| v[i] < v[j]).unwrap();
    v.swap(i, j);
    v[i + 1..].reverse();
    true
}
pub(super) fn best_order(
    bits: &[Bit],
    values: &[Option<Expr>],
    compare: i64,
    area: &Map<String, f64>,
) -> Result<(Expr, Value)> {
    let complements = bits
        .iter()
        .flat_map(|b| [(b.q.clone(), b.qb.clone()), (b.qb.clone(), b.q.clone())])
        .collect();
    let mut order = (0..bits.len()).collect::<Vec<_>>();
    let mut checked = 0;
    let mut best = None;
    loop {
        let variables = order.iter().map(|&i| &bits[i]).collect::<Vec<_>>();
        let permuted = (0..values.len())
            .map(|v| {
                let key = order
                    .iter()
                    .rev()
                    .enumerate()
                    .fold(0usize, |a, (i, &j)| a | ((v >> i) & 1) << j);
                values[key].clone()
            })
            .collect::<Vec<_>>();
        let e = synth(&permuted, &variables)?;
        let e = if compare == 1 {
            e
        } else {
            Expr::Not(Box::new(e)).canon()
        };
        let (cells, cost) = if area.is_empty() {
            (e.repr().chars().count(), 0.)
        } else {
            crate::cell_mapper::expression_cost(&e, &complements, area)?
        };
        let key = (
            cells,
            cost,
            variables
                .iter()
                .map(|b| b.name.as_str())
                .collect::<Vec<_>>(),
        );
        if best.as_ref().is_none_or(|(want, _)| &key < want) {
            best = Some((key, e));
        }
        checked += 1;
        if bits.len() > 7 || !next_permutation(&mut order) {
            break;
        }
    }
    let ((count, area, names), expr) = best.unwrap();
    Ok((
        expr,
        json!({"orders_checked":checked,"selected_order":names,"mapped_cell_cost":count,"mapped_area_cost_um2":area}),
    ))
}
