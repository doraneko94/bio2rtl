//! Build shared conjunctions from predicate cubes without changing the rule relation.
use super::expr::{ONE, detector, event};
use super::{Map, Result, Set, items, name, truthy};
use serde_json::Value;
use std::cmp::Reverse;
use std::fmt::Write;
type Literals = Vec<(String, bool)>;
type Atom = Set<(String, bool)>;
pub(super) type Conditions = Map<String, String>;
fn literals(r: &Value) -> Result<Literals> {
    items(&r["enable"])
        .iter()
        .map(|x| Ok((name(&x["basis"])?.into(), truthy(&x["polarity"]))))
        .collect()
}
fn ordered(
    rules: &Map<String, Literals>,
    order: &[String],
) -> (Set<Literals>, Map<String, Literals>) {
    let rank: Map<_, _> = order.iter().enumerate().map(|(i, x)| (x, i)).collect();
    let mut all = Set::new();
    let mut full = rules.clone();
    for ls in full.values_mut() {
        ls.sort_by(|a, b| (rank.get(&a.0), a).cmp(&(rank.get(&b.0), b)));
        for end in 1..=ls.len() {
            all.insert(ls[..end].to_vec());
        }
    }
    (all, full)
}
pub fn prefixes(rules: &[&Value], optimize: bool, sv: &mut String) -> Result<Conditions> {
    let mut rows = Map::new();
    let mut freq = Map::new();
    for r in rules {
        let ls = literals(r)?;
        for (p, _) in &ls {
            *freq.entry(p.clone()).or_insert(0usize) += 1;
        }
        rows.insert(name(&r["rule_id"])?.to_owned(), ls);
    }
    let mut order: Vec<_> = freq.keys().cloned().collect();
    order.sort_by_key(|k| Reverse(freq[k]));
    if optimize {
        let mut count = ordered(&rows, &order).0.len();
        loop {
            let mut best = None;
            for i in 0..order.len() {
                for j in i + 1..order.len() {
                    let mut trial = order.clone();
                    trial.swap(i, j);
                    let score = ordered(&rows, &trial).0.len();
                    if score < count {
                        best = Some(trial);
                        count = score;
                    }
                }
            }
            match best {
                Some(next) => order = next,
                None => break,
            }
        }
    }
    let (all, rows) = ordered(&rows, &order);
    let mut nodes: Vec<_> = all.into_iter().collect();
    nodes.sort_by_key(Vec::len);
    let mut names = Map::from([(Vec::new(), ONE.to_string())]);
    for (i, node) in nodes.into_iter().enumerate() {
        let n = format!("en_E{i:03}");
        let (basis, pol) = node.last().unwrap();
        let parent = &names[&node[..node.len() - 1]];
        let sign = if *pol { "" } else { "~" };
        writeln!(
            sv,
            "logic {n};\nassign {n} = {parent} & {sign}pred_{basis};"
        )
        .unwrap();
        names.insert(node, n);
    }
    Ok(rows
        .into_iter()
        .map(|(k, ls)| (k, names[&ls].clone()))
        .collect())
}
pub(crate) struct Action<'a> {
    pub name: String,
    pub event: &'a str,
    pub members: Vec<&'a str>,
}
pub(crate) fn action_groups<'a>(rules: &[&'a Value]) -> Result<Vec<Action<'a>>> {
    let mut groups = Map::<_, Vec<&str>>::new();
    for r in rules {
        groups
            .entry((name(&r["event_class"])?, literals(r)?))
            .or_default()
            .push(name(&r["rule_id"])?);
    }
    Ok(groups
        .into_iter()
        .enumerate()
        .map(|(i, ((event, _), members))| Action {
            name: format!("act_A{i:03}"),
            event,
            members,
        })
        .collect())
}
pub fn actions(rules: &[&Value], conditions: &Conditions, sv: &mut String) -> Result<Conditions> {
    let groups = action_groups(rules)?;
    let mut actions = Map::new();
    writeln!(
        sv,
        "// Bitwise update-equation backend: {} shared event+guard actions.",
        groups.len()
    )
    .unwrap();
    for Action {
        name: action,
        event: e,
        members,
    } in groups
    {
        let cond = &conditions[members[0]];
        let e = event(e);
        let rhs = if cond == ONE {
            e
        } else {
            format!("({e} & {cond})")
        };
        writeln!(sv, "logic {action};\nassign {action} = {rhs};").unwrap();
        for r in members {
            actions.insert(r.into(), action.clone());
        }
    }
    Ok(actions)
}
fn leaf(a: &Atom, nodes: &Map<Atom, String>) -> Result<String> {
    if a.is_empty() {
        return Ok(ONE.into());
    }
    if a.len() > 1 {
        return nodes
            .get(a)
            .cloned()
            .ok_or("missing factored condition".into());
    }
    let (p, pol) = a.first().unwrap();
    let raw = if let Some(n) = p.strip_prefix("P:") {
        format!("pred_{n}")
    } else if let Some(n) = p.strip_prefix("D:") {
        detector(n)
    } else {
        return Err(format!("invalid event condition {p}"));
    };
    Ok(if *pol { raw } else { format!("~({raw})") })
}
pub fn factored(rules: &[&Value], sv: &mut String) -> Result<Conditions> {
    let mut full = Map::new();
    for r in rules {
        let mut a = Atom::new();
        for (field, kind, key) in [
            ("enable", "P", "basis"),
            ("detector_enable", "D", "detector"),
        ] {
            for lit in items(&r[field]) {
                a.insert((
                    format!("{kind}:{}", name(&lit[key])?),
                    truthy(&lit["polarity"]),
                ));
            }
        }
        full.insert(name(&r["rule_id"])?.to_owned(), a);
    }
    let distinct: Set<_> = full.values().collect();
    let mut exprs: Vec<Set<Atom>> = distinct
        .into_iter()
        .map(|a| a.iter().map(|lit| Set::from([lit.clone()])).collect())
        .collect();
    let mut nodes = Map::new();
    loop {
        let mut freq = Map::new();
        for e in &exprs {
            let mut entries: Vec<_> = e.iter().collect();
            entries.sort_by_key(|a| a.len());
            for (i, &a) in entries.iter().enumerate() {
                for &b in &entries[i + 1..] {
                    if a.is_disjoint(b) {
                        *freq.entry((a, b)).or_insert(0usize) += 1;
                    }
                }
            }
        }
        let Some((&(ref_a, ref_b), _)) = freq
            .iter()
            .max_by_key(|((a, b), count)| (**count, a.len() + b.len(), *a, *b))
        else {
            break;
        };
        let (a, b) = (ref_a.clone(), ref_b.clone());
        let union: Atom = a.union(&b).cloned().collect();
        if !nodes.contains_key(&union) {
            let n = format!("fc_F{:03}", nodes.len());
            writeln!(
                sv,
                "logic {n};\nassign {n} = {} & {};",
                leaf(&a, &nodes)?,
                leaf(&b, &nodes)?
            )
            .unwrap();
            nodes.insert(union.clone(), n);
        }
        for e in &mut exprs {
            if e.contains(&a) && e.contains(&b) {
                e.remove(&a);
                e.remove(&b);
                e.insert(union.clone());
            }
        }
    }
    full.into_iter()
        .map(|(k, a)| Ok((k, leaf(&a, &nodes)?)))
        .collect()
}
