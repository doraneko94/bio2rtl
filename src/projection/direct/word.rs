//! Build the Boolean function of each bit of a 32-bit BIO expression.
use super::*;
pub(super) type Word = [Expr; 32];
pub(super) fn constant(n: u32) -> Word {
    std::array::from_fn(|i| Expr::Const((n >> i) & 1 != 0))
}
pub(super) fn scalar(bit: Expr) -> Word {
    let mut word = constant(0);
    word[0] = bit;
    word
}
pub(super) fn not(e: Expr) -> Expr {
    Expr::Not(Box::new(e)).canon()
}
pub(super) fn and(xs: Vec<Expr>) -> Expr {
    Expr::And(xs).canon()
}
pub(super) fn or(xs: Vec<Expr>) -> Expr {
    Expr::Or(xs).canon()
}
pub(super) fn mux(s: Expr, a: Expr, b: Expr) -> Expr {
    Expr::Mux(Box::new(s), Box::new(a), Box::new(b)).canon()
}
fn xor(a: Expr, b: Expr) -> Expr {
    Expr::Xor(Box::new(a), Box::new(b)).canon()
}
fn xnor(a: Expr, b: Expr) -> Expr {
    Expr::Xnor(Box::new(a), Box::new(b)).canon()
}
fn eq(a: &[Expr], b: &[Expr]) -> Expr {
    and(a
        .iter()
        .zip(b)
        .map(|(a, b)| xnor(a.clone(), b.clone()))
        .collect())
}
fn ult(a: &[Expr], b: &[Expr]) -> Expr {
    let mut equal = Expr::Const(true);
    let mut less = Expr::Const(false);
    for (a, b) in a.iter().zip(b).rev() {
        less = or(vec![
            less,
            Expr::And(vec![
                equal.clone(),
                Expr::Not(Box::new(a.clone())),
                b.clone(),
            ]),
        ]);
        equal = and(vec![
            equal,
            Expr::Xnor(Box::new(a.clone()), Box::new(b.clone())),
        ]);
    }
    less
}
pub(super) fn compare(op: &str, a: &Word, b: &Word) -> Result<Word> {
    let v = match op {
        "EQ" | "EQ_CONST" => eq(a, b),
        "NE" => not(eq(a, b)),
        "ULT" => ult(a, b),
        "UGE" => not(ult(a, b)),
        "SLT" | "NOT_SLT" => {
            let equal = xnor(a[31].clone(), b[31].clone());
            let less = or(vec![
                Expr::And(vec![a[31].clone(), Expr::Not(Box::new(b[31].clone()))]),
                Expr::And(vec![equal, ult(&a[..31], &b[..31])]),
            ]);
            if op == "SLT" { less } else { not(less) }
        }
        _ => return Err(format!("unknown comparison {op}")),
    };
    Ok(scalar(v))
}
fn add(a: &Word, b: &Word, mut carry: Expr) -> Word {
    std::array::from_fn(|i| {
        let (x, y) = (a[i].clone(), b[i].clone());
        let sum = xor(xor(x.clone(), y.clone()), carry.clone());
        carry = or(vec![
            Expr::And(vec![x.clone(), y.clone()]),
            Expr::And(vec![x, carry.clone()]),
            Expr::And(vec![y, carry.clone()]),
        ]);
        sum
    })
}
fn shift(a: &Word, amount: &Word, left: bool) -> Word {
    let mut cur = a.clone();
    for (k, select) in amount.iter().take(5).enumerate() {
        let distance = 1usize << k;
        cur = std::array::from_fn(|i| {
            let j = if left {
                i.checked_sub(distance)
            } else {
                i.checked_add(distance)
            };
            let b = j
                .and_then(|n| cur.get(n))
                .cloned()
                .unwrap_or(Expr::Const(false));
            mux(select.clone(), cur[i].clone(), b)
        });
    }
    cur
}
pub(super) fn op(op: &str, args: &[Word]) -> Result<Word> {
    let (first, tail) = args.split_first().ok_or("missing operation operand")?;
    if matches!(op, "SHL" | "SHR") {
        return Ok(shift(
            first,
            tail.first().ok_or("missing shift amount")?,
            op == "SHL",
        ));
    }
    if !matches!(op, "AND" | "OR" | "XOR" | "ADD" | "SUB") {
        return Err(op.into());
    }
    tail.iter().try_fold(first.clone(), |a, b| {
        Ok(match op {
            "ADD" => add(&a, b, Expr::Const(false)),
            "SUB" => add(
                &a,
                &std::array::from_fn(|i| not(b[i].clone())),
                Expr::Const(true),
            ),
            _ => std::array::from_fn(|i| match op {
                "AND" => and(vec![a[i].clone(), b[i].clone()]),
                "OR" => or(vec![a[i].clone(), b[i].clone()]),
                _ => xor(a[i].clone(), b[i].clone()),
            }),
        })
    })
}
