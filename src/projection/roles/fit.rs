//! Find the smallest predicate subset that determines an output on all reachable rows.
//! Both values of every unspecified predicate participate in the conflict check.
use super::super::{Result, predicates};
use crate::boolean::{Expr, proof::Domain};
use serde_json::{Value, json};
use std::collections::BTreeMap as Map;

pub(super) type Observations = Map<(Vec<Option<bool>>, bool), usize>;
pub(super) type Table = Map<Vec<u8>, bool>;

pub(super) use crate::combinations::combinations;

fn completions(
    partial: &[Option<bool>],
    key: &mut Vec<u8>,
    insert: &mut impl FnMut(&[u8]) -> bool,
) -> bool {
    let Some((first, rest)) = partial.split_first() else {
        return insert(key);
    };
    for &bit in match first {
        Some(false) => &[0][..],
        Some(true) => &[1][..],
        None => &[0, 1][..],
    } {
        key.push(bit);
        let ok = completions(rest, key, insert);
        key.pop();
        if !ok {
            return false;
        }
    }
    true
}
pub(super) struct Fit {
    pub indexes: Vec<usize>,
    pub table: Table,
    pub expanded: usize,
}
fn consistent(sub: &[usize], rows: &Observations) -> Option<Fit> {
    let mut table = Table::new();
    let mut expanded = 0;
    for ((values, want), count) in rows {
        let partial = sub.iter().map(|&i| values[i]).collect::<Vec<_>>();
        if !completions(&partial, &mut Vec::with_capacity(sub.len()), &mut |key| {
            expanded += count;
            if let Some(prev) = table.get(key) {
                return prev == want;
            }
            table.insert(key.to_vec(), *want);
            true
        }) {
            return None;
        }
    }
    Some(Fit {
        indexes: sub.to_vec(),
        table,
        expanded,
    })
}
pub(super) fn fit(names: &[String], rows: &Observations, max_features: usize) -> Option<Fit> {
    let sorted = names.is_sorted();
    for size in 0..=max_features.min(names.len()) {
        let mut best: Option<Fit> = None;
        let first = combinations(names.len(), size, |sub| {
            if let Some(prev) = &best
                && sub
                    .iter()
                    .map(|&i| &names[i])
                    .ge(prev.indexes.iter().map(|&i| &names[i]))
            {
                return None;
            }
            if let Some(z) = consistent(sub, rows) {
                if sorted {
                    return Some(z);
                }
                best = Some(z);
            }
            None
        });
        if let Some(found) = first.or(best) {
            return Some(found);
        }
    }
    None
}
pub(super) fn minimize(names: &[String], table: &Table) -> Result<(Value, usize)> {
    let ones = table
        .iter()
        .filter_map(|(k, v)| v.then_some(k.clone()))
        .collect();
    let dontcares = predicates::states(names.len())?
        .filter(|v| !table.contains_key(v))
        .collect::<Vec<_>>();
    let count = dontcares.len();
    Ok((
        predicates::minimize(names.to_vec(), ones, dontcares)?,
        count,
    ))
}
pub(super) fn validate(names: &[String], expr: &Value, table: &Table) -> Result<Vec<Value>> {
    let actual = Domain::new(names, names.len() as i64)?.table(&Expr::parse(expr)?)?;
    let mut bad = Vec::new();
    for (k, want) in table {
        let index = k.iter().rev().fold(0u64, |a, &b| (a << 1) | u64::from(b));
        let got = actual.bit(index);
        if got != *want {
            bad.push(json!({"key":k,"want":u8::from(*want),"got":u8::from(got)}));
        }
        if bad.len() == 16 {
            break;
        }
    }
    Ok(bad)
}
pub(super) fn substitute(e: &Value, repl: &Map<String, Value>) -> Value {
    match e.as_array() {
        Some(a) if a.first().is_some_and(|x| x == "VAR") => repl
            .get(e[1].as_str().unwrap_or(""))
            .cloned()
            .unwrap_or_else(|| e.clone()),
        Some(a) => Value::Array(a.iter().map(|x| substitute(x, repl)).collect()),
        None => e.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknowns_must_agree_and_each_original_edge_is_counted() {
        let names = vec!["u".into(), "x".into(), "a".into()];
        let rows = Observations::from([
            ((vec![None, Some(false), Some(false)], false), 3),
            ((vec![None, Some(true), Some(true)], true), 2),
        ]);
        assert!(fit(&names, &rows, 0).is_none());
        let result = fit(&names, &rows, 1).unwrap();
        assert_eq!(result.indexes, [2]);
        let expanded = consistent(&[0, 2], &rows).unwrap();
        assert_eq!(expanded.expanded, 10);
        assert_eq!(expanded.table.len(), 4);
    }
}
