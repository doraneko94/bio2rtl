//! Minimize update enables against every different outcome, including HOLD rows.
pub(crate) mod semantic;
mod verify;
use crate::event_relation::{write_json, write_text};
use crate::semantic_json::{array, items, name, truthy};
use crate::semantic_literal::repr;
use crate::xschem::read_json;
use clap::Parser;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::ffi::OsString;
use std::fmt::Write;
use std::path::PathBuf;
type Result<T> = std::result::Result<T, String>;
type Cube = Map<String, bool>;
fn cube(rule: &Value) -> Result<Cube> {
    let mut c = Cube::new();
    for lit in items(&rule["enable"]) {
        let key = name(&lit["basis"])?;
        let v = truthy(&lit["polarity"]);
        if c.insert(key.into(), v).is_some_and(|old| old != v) {
            return Err(format!(
                "contradictory enable cube in {}: {key}",
                rule["rule_id"]
            ));
        }
    }
    Ok(c)
}
fn overlaps(a: &Cube, b: &Cube) -> bool {
    a.iter()
        .all(|(k, v)| b.get(k).is_none_or(|other| v == other))
}
fn subsumes(a: &Cube, b: &Cube) -> bool {
    a.iter().all(|(k, v)| b.get(k) == Some(v))
}
trait GuardDomain {
    fn basis<'a>(&'a self, key: &'a str) -> &'a str {
        key
    }
    fn overlaps(&self, a: &Cube, b: &Cube) -> bool;
    fn subsumes(&self, general: &Cube, specific: &Cube) -> bool;
}
struct BooleanDomain;
impl GuardDomain for BooleanDomain {
    fn overlaps(&self, a: &Cube, b: &Cube) -> bool {
        overlaps(a, b)
    }
    fn subsumes(&self, a: &Cube, b: &Cube) -> bool {
        subsumes(a, b)
    }
}
struct Rule<'a> {
    row: &'a Value,
    guard: Cube,
}
fn groups(
    rules: &[Value],
    materialized_only: bool,
) -> Result<IndexMap<(&str, &str), Vec<Rule<'_>>>> {
    let mut groups: IndexMap<_, Vec<_>> = IndexMap::new();
    for r in rules {
        if materialized_only && !truthy(&r["materialize"]) {
            continue;
        }
        groups
            .entry((name(&r["event_class"])?, name(&r["target"])?))
            .or_default()
            .push(Rule {
                row: r,
                guard: cube(r)?,
            });
    }
    Ok(groups)
}
fn frequencies(rules: &[&Rule]) -> Map<String, usize> {
    let mut map = Map::new();
    for r in rules {
        for k in r.guard.keys() {
            *map.entry(k.clone()).or_default() += 1;
        }
    }
    map
}
fn candidates(rules: &[&Rule], off: &[&Rule], domain: &impl GuardDomain) -> Result<Set<Cube>> {
    let good = frequencies(rules);
    let bad = frequencies(off);
    let mut candidates = Set::new();
    for r in rules {
        if off.iter().any(|o| domain.overlaps(&r.guard, &o.guard)) {
            candidates.insert(r.guard.clone());
            continue;
        }
        let mut insertion = Vec::new();
        for l in items(&r.row["enable"]) {
            let k = domain.basis(name(&l["basis"])?).to_owned();
            if !insertion.contains(&k) {
                insertion.push(k);
            }
        }
        let sorted: Vec<_> = r.guard.keys().cloned().collect();
        let mut bad_first = sorted.clone();
        bad_first.sort_by_key(|k| bad.get(k).copied().unwrap_or(0));
        let mut good_first = sorted.clone();
        good_first.sort_by_key(|k| Reverse(good.get(k).copied().unwrap_or(0)));
        let reverse = sorted.iter().rev().cloned().collect();
        for order in [insertion, sorted, reverse, bad_first, good_first] {
            let mut c = r.guard.clone();
            // For a fixed order, dropping more literals cannot make a rejected drop safe.
            for k in order {
                let v = c.remove(&k).unwrap();
                if off.iter().any(|b| domain.overlaps(&c, &b.guard)) {
                    c.insert(k, v);
                }
            }
            candidates.insert(c);
        }
    }
    Ok(candidates)
}
fn cover(candidates: Set<Cube>, src: &[&Rule], domain: &impl GuardDomain) -> Result<Vec<Cube>> {
    let mut candidates: Vec<_> = candidates.into_iter().collect();
    candidates.sort_by_key(|c| c.len());
    let mut primes = Vec::new();
    for c in candidates {
        if !primes.iter().any(|p| domain.subsumes(p, &c)) {
            primes.retain(|p| !domain.subsumes(&c, p));
            primes.push(c);
        }
    }
    let sets: Vec<Set<usize>> = primes
        .iter()
        .map(|c| {
            (0..src.len())
                .filter(|&i| domain.subsumes(c, &src[i].guard))
                .collect()
        })
        .collect();
    let mut uncovered: Set<usize> = (0..src.len()).collect();
    let mut chosen = Vec::new();
    while !uncovered.is_empty() {
        let (_, idx) = (0..primes.len())
            .filter_map(|i| {
                let n = sets[i].intersection(&uncovered).count();
                (n > 0).then(|| {
                    (
                        (
                            n,
                            Reverse(primes[i].len()),
                            primes[i].iter().rev().collect::<Vec<_>>(),
                        ),
                        i,
                    )
                })
            })
            .max()
            .ok_or("guard candidate set does not cover all same-outcome source cubes")?;
        chosen.push(idx);
        uncovered.retain(|j| !sets[idx].contains(j));
    }
    for i in (0..chosen.len()).rev() {
        if (0..src.len()).all(|k| {
            chosen
                .iter()
                .enumerate()
                .any(|(j, &c)| i != j && sets[c].contains(&k))
        }) {
            chosen.remove(i);
        }
    }
    Ok(chosen.into_iter().map(|i| primes[i].clone()).collect())
}
fn minimized_rules(
    grouping: &IndexMap<(&str, &str), Vec<Rule<'_>>>,
    domain: &impl GuardDomain,
    prefix: char,
) -> Result<Vec<Value>> {
    let mut output = Vec::new();
    for ((_, target), rules) in grouping {
        let mut by_outcome: Map<String, Vec<&Rule>> = Map::new();
        for r in rules {
            by_outcome
                .entry(r.row["outcome"].to_string())
                .or_default()
                .push(r);
        }
        for good in by_outcome.values() {
            let example = good[0].row;
            let outcome = &example["outcome"];
            if outcome == &json!(["REG", target]) {
                continue;
            }
            let bad = rules
                .iter()
                .filter(|r| r.row["outcome"] != *outcome)
                .collect::<Vec<_>>();
            for c in cover(candidates(good, &bad, domain)?, good, domain)? {
                let mut tids = Set::new();
                for r in good.iter().filter(|r| domain.subsumes(&c, &r.guard)) {
                    for id in items(&r.row["source_transition_ids"]) {
                        tids.insert(name(id)?);
                    }
                }
                let mut row = example.clone();
                row["enable"] = json!(
                    c.iter()
                        .map(|(k, v)| json!({"basis":k,"polarity":v}))
                        .collect::<Vec<_>>()
                );
                row["materialize"] = json!(true);
                row["source_transition_ids"] = json!(tids);
                output.push(row);
            }
        }
    }
    output.sort_by_cached_key(|r| {
        (
            r["event_class"].as_str().unwrap().to_owned(),
            r["target"].as_str().unwrap().to_owned(),
            repr(&r["outcome"]),
            repr(&r["enable"]),
        )
    });
    for (i, row) in output.iter_mut().enumerate() {
        row["rule_id"] = json!(format!("{prefix}{i:04}"));
    }
    let minimized = groups(&output, false)?;
    for ((event, target), rules) in &minimized {
        for (i, a) in rules.iter().enumerate() {
            for b in &rules[i + 1..] {
                if a.row["outcome"] != b.row["outcome"] && domain.overlaps(&a.guard, &b.guard) {
                    return Err(format!(
                        "guard minimization created cross-outcome overlaps: {event}/{target} {} {}",
                        a.row["rule_id"], b.row["rule_id"]
                    ));
                }
            }
        }
    }
    Ok(output)
}
#[derive(Parser)]
struct Minimize {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
pub(crate) fn minimize(args: &[OsString]) -> Result<String> {
    let a = Minimize::parse_from(args);
    let mut ir: Value = read_json(&a.ir)?;
    let src = array(&ir["update_rules"])?;
    if src.is_empty() {
        return Err("Dedicated Event IR has no update_rules".into());
    }
    let grouping = groups(src, false)?;
    let output = minimized_rules(&grouping, &BooleanDomain, 'M')?;
    let mut coverage = Map::new();
    let mut used = Set::new();
    for r in &output {
        coverage.insert(name(&r["rule_id"])?, &r["source_transition_ids"]);
        for x in items(&r["enable"]) {
            used.insert(name(&x["basis"])?);
        }
    }
    let pair_count = groups(&output, false)?.len();
    let materialized: Vec<_> = src.iter().filter(|r| truthy(&r["materialize"])).collect();
    let literal_count = |r: &&Value| items(&r["enable"]).len();
    let stats = [
        ("source_rules", src.len()),
        ("source_materialized_rules", materialized.len()),
        (
            "source_enable_literals",
            materialized.iter().map(literal_count).sum(),
        ),
        ("minimized_rules", output.len()),
        (
            "minimized_enable_literals",
            output.iter().map(|r| items(&r["enable"]).len()).sum(),
        ),
        (
            "source_event_target_pairs",
            grouping
                .values()
                .filter(|rows| rows.iter().any(|r| truthy(&r.row["materialize"])))
                .count(),
        ),
        ("minimized_event_target_pairs", pair_count),
        ("predicate_basis_total", items(&ir["predicate_basis"]).len()),
        ("predicate_basis_used", used.len()),
        (
            "max_source_cube_literals",
            materialized.iter().map(literal_count).max().unwrap_or(0),
        ),
        (
            "max_minimized_cube_literals",
            output
                .iter()
                .map(|r| items(&r["enable"]).len())
                .max()
                .unwrap_or(0),
        ),
        ("cross_outcome_overlap_pairs", 0),
    ];
    ir["version"] = json!(format!(
        "{}+guardmin-v1",
        ir["version"].as_str().unwrap_or("dedicated-event-ir")
    ));
    ir["update_rules"] = json!(output);
    ir["guard_minimization"] = json!({"version":1,"proof_model":"BOOLEAN_CUBE_ON_FEASIBILITY_PROVEN_SOURCE_RELATION","source_relation_preserved":true,"hold_rows_used_as_offset":true,
        "outside_source_relation":"DONT_CARE","cross_outcome_global_disjointness_required":true,"stats":stats.into_iter().collect::<Map<_,_>>(),
        "rule_source_transition_coverage":coverage,"notes":["Guard literals are removed only when the generalized cube cannot overlap any source transition with a different next-state outcome.",
        "HOLD source rows are retained as the OFF-set during proof even though they are not emitted as update rules.",
        "Different minimized outcomes are globally Boolean-disjoint, so RTL behavior does not depend on rule priority in the don't-care region.",
        "The optimization uses only event class, predicate-basis literals, target identity, and next-state expression equality.",
        "No protocol name, source stack-state name, basic-block number, GPIO bit number, or transition identity is used to decide a rewrite."]});
    ir.as_object_mut().unwrap().entry("notes").or_insert(json!([])).as_array_mut().ok_or("invalid IR notes")?.push(json!("Feasibility-proven update guards were minimized as Boolean cubes against different-outcome source rows; transition identity is retained only as provenance."));
    write_json(&a.output, &ir)?;
    let mut log = String::new();
    for (k, v) in stats {
        writeln!(log, "{k}={v}").unwrap();
    }
    writeln!(log, "{}", a.output.display()).unwrap();
    Ok(log)
}
pub(crate) use verify::verify;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hold_rows_prevent_generalizing_across_an_input_bit() {
        let source = json!({"enable":[{"basis":"sample","polarity":true},{"basis":"phase","polarity":false}]});
        let same = json!({"enable":[{"basis":"sample","polarity":true},{"basis":"phase","polarity":true}]});
        let hold = json!({"enable":[{"basis":"sample","polarity":false}]});
        let rule = |r| -> Result<_> {
            Ok(Rule {
                row: r,
                guard: cube(r)?,
            })
        };
        let a = rule(&source).unwrap();
        let b = rule(&same).unwrap();
        let h = rule(&hold).unwrap();
        let selected = cover(
            candidates(&[&a, &b], &[&h], &BooleanDomain).unwrap(),
            &[&a, &b],
            &BooleanDomain,
        )
        .unwrap();
        assert_eq!(selected, [Map::from([("sample".into(), true)])]);
        assert!(!overlaps(&selected[0], &h.guard));
    }
}
