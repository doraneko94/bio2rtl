//! Exact Quine–McCluskey prime generation and deterministic minimum-cover selection.
use crate::boolean::Expr;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeSet as Set, HashSet};

#[derive(Clone, Deserialize)]
pub struct Table {
    names: Vec<String>,
    ones: Vec<Vec<u8>>,
    #[serde(default)]
    dontcares: Vec<Vec<u8>>,
    candidates: Option<i64>,
}

impl Table {
    pub(crate) fn with_candidates(mut self, limit: i64) -> Self {
        self.candidates = Some(limit);
        self
    }
    pub(crate) fn new(names: Vec<String>, ones: Vec<Vec<u8>>, dontcares: Vec<Vec<u8>>) -> Self {
        Self {
            names,
            ones,
            dontcares,
            candidates: None,
        }
    }
}

// 2 is the wildcard. Its order after both binary digits matches tuple-repr ordering.
type Cube = Vec<u8>;
pub(crate) const STAR: u8 = 2;

pub(crate) fn merge_complements(now: &Set<Cube>) -> (Set<Cube>, Set<Cube>) {
    let mut next = Set::new();
    let mut used = Set::new();
    for cube in now {
        let mut other = cube.clone();
        for i in 0..cube.len() {
            if cube[i] != 0 {
                continue;
            }
            other[i] = 1;
            if now.contains(&other) {
                used.insert(cube.clone());
                used.insert(other.clone());
                other[i] = STAR;
                next.insert(other.clone());
            }
            other[i] = 0;
        }
    }
    (used, next)
}
pub(crate) fn primes(mut now: Set<Cube>) -> Set<Cube> {
    let mut result = Set::new();
    loop {
        let (used, next) = merge_complements(&now);
        result.extend(now.into_iter().filter(|c| !used.contains(c)));
        if next.is_empty() {
            return result;
        }
        now = next;
    }
}

struct Term {
    cube: Cube,
    cover: Set<usize>,
    literals: usize,
}
fn expression(names: &[String], terms: &[Term], cover: impl Iterator<Item = usize>) -> Expr {
    let sum = cover
        .map(|i| {
            let xs = terms[i]
                .cube
                .iter()
                .zip(names)
                .filter_map(|(&b, n)| match b {
                    STAR => None,
                    1 => Some(Expr::Var(n.clone())),
                    _ => Some(Expr::Not(Box::new(Expr::Var(n.clone())))),
                })
                .collect();
            Expr::And(xs)
        })
        .collect();
    Expr::Or(sum).canon()
}

struct Search<'a> {
    terms: &'a [Term],
    available: Vec<usize>,
    target: Set<usize>,
    best: Option<(usize, Vec<usize>)>,
    first_literals: Option<usize>,
    alternatives: Vec<Vec<usize>>,
    max_alternatives: usize,
}
impl Search<'_> {
    fn choose(
        &mut self,
        start: usize,
        left: usize,
        subset: &mut Vec<usize>,
        covered: &Set<usize>,
        lits: usize,
    ) {
        if left == 0 {
            if !self.target.is_subset(covered) {
                return;
            }
            if self.best.as_ref().is_none_or(|(cost, _)| lits < *cost) {
                self.best = Some((lits, subset.clone()));
            }
            // The reference multi-output mapper enumerates covers with the literal
            // count of the first solution, then separately includes the global optimum.
            let first = self.first_literals.get_or_insert(lits);
            if *first == lits && self.alternatives.len() < self.max_alternatives {
                self.alternatives.push(subset.clone());
            }
            return;
        }
        if self.available.len() - start < left {
            return;
        }
        for j in start..=self.available.len() - left {
            let i = self.available[j];
            let mut union = covered.clone();
            union.extend(&self.terms[i].cover);
            if union.len() == covered.len() {
                continue;
            }
            subset.push(i);
            self.choose(
                j + 1,
                left - 1,
                subset,
                &union,
                lits + self.terms[i].literals,
            );
            subset.pop();
        }
    }
}

pub fn minimize(t: Table) -> Result<Value, String> {
    let n = t.names.len();
    if t.ones
        .iter()
        .chain(&t.dontcares)
        .any(|r| r.len() != n || r.iter().any(|&v| v > 1))
    {
        return Err("truth table rows must contain one binary digit per variable".into());
    }
    let ones: Set<_> = t.ones.into_iter().collect();
    let constant = if ones.is_empty() {
        Some(false)
    } else if n < usize::BITS as usize && ones.len() == 1usize << n {
        Some(true)
    } else {
        None
    };
    if let Some(v) = constant {
        let e = Expr::Const(v).json();
        return Ok(if t.candidates.is_some() {
            Value::Array(vec![e])
        } else {
            e
        });
    }
    let cubes = primes(ones.iter().cloned().chain(t.dontcares).collect());
    let terms: Vec<_> = cubes
        .into_iter()
        .filter_map(|cube| {
            let cover: Set<_> = ones
                .iter()
                .enumerate()
                .filter(|(_, row)| cube.iter().zip(*row).all(|(a, b)| *a == STAR || a == b))
                .map(|(i, _)| i)
                .collect();
            if cover.is_empty() {
                return None;
            }
            let literals = cube.iter().filter(|&&v| v != STAR).count();
            Some(Term {
                cube,
                cover,
                literals,
            })
        })
        .collect();
    let mut target: Set<_> = (0..ones.len()).collect();
    let mut essential = Vec::new();
    for m in 0..ones.len() {
        if !target.contains(&m) {
            continue;
        }
        let mut choices = terms
            .iter()
            .enumerate()
            .filter(|(_, p)| p.cover.contains(&m));
        let (i, term) = choices.next().ok_or("truth-table cover failure")?;
        if choices.next().is_none() {
            essential.push(i);
            target.retain(|x| !term.cover.contains(x));
        }
    }
    let available: Vec<_> = terms
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (!t.cover.is_disjoint(&target)).then_some(i))
        .collect();
    // Duplicate variable names can canonicalize distinct covers to the same expression.
    let distinct = t.names.iter().collect::<HashSet<_>>().len() == n;
    let limit = t.candidates.map_or(0, |k| k.max(1) as usize);
    let mut search = Search {
        terms: &terms,
        available,
        target,
        best: None,
        first_literals: None,
        alternatives: Vec::new(),
        max_alternatives: if distinct || limit == 0 {
            limit
        } else {
            usize::MAX
        },
    };
    for k in usize::from(!search.target.is_empty())..=search.available.len() {
        search.choose(0, k, &mut Vec::new(), &Set::new(), 0);
        if search.best.is_some() {
            break;
        }
    }
    let (_, best) = search.best.ok_or("truth-table cover failure")?;
    let expr =
        |rest: &Vec<usize>| expression(&t.names, &terms, essential.iter().chain(rest).copied());
    let primary = expr(&best);
    if t.candidates.is_none() {
        return Ok(primary.json());
    }
    let mut result = Vec::new();
    for extra in search.alternatives {
        let e = expr(&extra);
        if !result.contains(&e) {
            result.push(e);
        }
        if result.len() >= limit {
            break;
        }
    }
    if !result.contains(&primary) {
        if result.len() >= limit {
            result.pop();
        }
        result.push(primary);
    }
    result.sort_by_cached_key(Expr::repr);
    Ok(Value::Array(result.iter().map(Expr::json).collect()))
}

#[cfg(test)]
mod release_tests {
    use super::*;
    #[test]
    fn release_regression_logic_truth_minimum_cover() {
        let mut ones = (1u8..7)
            .map(|v| (0..3).rev().map(|i| (v >> i) & 1).collect::<Vec<_>>())
            .collect::<Vec<_>>();
        let expected = Expr::parse(&serde_json::json!([
            "OR",
            [
                ["AND", [["NOT", ["VAR", "a"]], ["VAR", "b"]]],
                ["AND", [["NOT", ["VAR", "b"]], ["VAR", "c"]]],
                ["AND", [["NOT", ["VAR", "c"]], ["VAR", "a"]]]
            ]
        ]))
        .unwrap()
        .canon()
        .json();
        let names = ["a", "b", "c"].map(str::to_owned).to_vec();
        for _ in 0..2 {
            assert_eq!(
                minimize(Table::new(names.clone(), ones.clone(), Vec::new())).unwrap(),
                expected
            );
            ones.reverse();
        }
        println!("CANONICAL_MINIMUM_COVER: PASS");
    }
}
