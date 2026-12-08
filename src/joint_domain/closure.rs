use super::{Domains, ENUMERATION_LIMIT, Map, Result, STATE_LIMIT, Set, Sources, Transition};
use crate::event_expr::{Expression, Registers, product};
use crate::semantic_json::{array, int, name};
use serde_json::Value;
use std::collections::HashMap;

pub(crate) struct Closure {
    pub states: Set<Vec<i64>>,
    pub iterations: usize,
    pub checks: usize,
    pub external_updates: usize,
}

struct Outcome<'a> {
    expr: Result<Expression>,
    allowed: &'a [i64],
    internal: Vec<usize>,
    external: Vec<(String, &'a [i64])>,
    external_update: bool,
    widen: bool,
    cache: HashMap<Vec<i64>, Vec<i64>>,
}
impl<'a> Outcome<'a> {
    fn compile(
        value: &Value,
        target: &str,
        tracked: &[String],
        domains: &'a Domains,
    ) -> Result<Self> {
        let refs = Sources::read(value)?;
        let mut internal = Vec::new();
        let mut external = Vec::new();
        let mut widen = refs.external;
        for r in refs.registers {
            if let Ok(i) = tracked.binary_search(&r) {
                internal.push(i);
            } else if let Some(d) = domains.get(&r) {
                external.push((r, d.as_slice()));
            } else {
                widen = true;
            }
        }
        let external_update = widen || !external.is_empty();
        let combinations = external
            .iter()
            .fold(1usize, |n, (_, d)| n.saturating_mul(d.len()));
        Ok(Self {
            expr: Expression::parse(value),
            allowed: &domains[target],
            internal,
            external,
            external_update,
            widen: widen || combinations > ENUMERATION_LIMIT,
            cache: HashMap::new(),
        })
    }

    fn values(&mut self, state: &[i64], regs: &Registers) -> &[i64] {
        let Ok(expr) = &self.expr else {
            return self.allowed;
        };
        if self.widen {
            return self.allowed;
        }
        let key = self.internal.iter().map(|&i| state[i]).collect();
        self.cache.entry(key).or_insert_with(|| {
            let mut env = regs.clone();
            let empty = Registers::new();
            let dimensions: Vec<_> = self.external.iter().map(|(_, d)| *d).collect();
            let mut values = Set::new();
            let evaluated = product(&dimensions, |tuple| {
                for ((r, _), v) in self.external.iter().zip(tuple) {
                    env.insert(r.clone(), *v);
                }
                let value = expr.eval(&env, &empty, 0)?;
                if self.allowed.binary_search(&value).is_ok() {
                    values.insert(value);
                }
                Ok(())
            });
            if evaluated.is_err() || values.is_empty() {
                self.allowed.to_vec()
            } else {
                values.into_iter().collect()
            }
        })
    }
}

struct Rule {
    local_guards: Vec<(usize, bool)>,
    outcomes: Vec<usize>,
}

pub(crate) fn explore(
    ir: &Value,
    transitions: &[Transition],
    tracked: &[String],
    domains: &Domains,
) -> Result<Closure> {
    // A guard with any unknown source places no constraint on this projection.
    let mut guards = Vec::new();
    let mut guard_ids = Map::new();
    for p in array(&ir["predicate_basis"])? {
        let e = &p["expression"];
        let refs = Sources::read(e)?;
        let index = if !refs.external
            && refs
                .registers
                .iter()
                .all(|r| tracked.binary_search(r).is_ok())
        {
            guards.push(Expression::parse(e));
            Some(guards.len() - 1)
        } else {
            None
        };
        guard_ids.insert(name(&p["id"])?, index);
    }
    let mut outcomes = Vec::new();
    let mut ids = HashMap::new();
    let mut rules = Vec::new();
    for tr in transitions {
        let mut local_guards = Vec::new();
        for g in tr.guard {
            let pid = name(&g["basis"])?;
            if let Some(index) = guard_ids
                .get(pid)
                .ok_or_else(|| format!("missing guard predicate {pid}"))?
            {
                local_guards.push((*index, int(&g["polarity"])? != 0));
            }
        }
        let mut updates = Vec::new();
        for r in tracked {
            let e = tr.outcome(r)?;
            let index = match ids.entry((r, e)) {
                std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let index = outcomes.len();
                    outcomes.push(Outcome::compile(e, r, tracked, domains)?);
                    *entry.insert(index)
                }
            };
            updates.push(index);
        }
        rules.push(Rule {
            local_guards,
            outcomes: updates,
        });
    }
    let reset = array(&ir["startup"]["register_values"])?
        .iter()
        .map(|row| Ok((name(&row["register"])?, int(&row["value"][1])?)))
        .collect::<Result<Map<_, _>>>()?;
    let start = tracked
        .iter()
        .map(|r| {
            reset
                .get(r.as_str())
                .copied()
                .ok_or_else(|| format!("missing reset for {r}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut frontier = Set::from([start]);
    let mut result = Closure {
        states: frontier.clone(),
        iterations: 0,
        checks: 0,
        external_updates: 0,
    };
    let all_domains: Vec<_> = tracked.iter().map(|r| domains[r].as_slice()).collect();
    let empty = Registers::new();
    while !frontier.is_empty() {
        result.iterations += 1;
        let mut discovered = Set::new();
        for state in frontier {
            let current = tracked.iter().cloned().zip(state.iter().copied()).collect();
            let mut truth = vec![None; guards.len()];
            let mut successors = Set::new();
            'transition: for rule in &rules {
                for &(i, polarity) in &rule.local_guards {
                    let value = if let Some(value) = truth[i] {
                        value
                    } else {
                        let expr = guards[i].as_ref().map_err(Clone::clone)?;
                        let value = expr.eval(&current, &empty, 0)? != 0;
                        truth[i] = Some(value);
                        value
                    };
                    if value != polarity {
                        continue 'transition;
                    }
                }
                result.checks += 1;
                let mut choices = Vec::new();
                let mut combinations = 1usize;
                for &i in &rule.outcomes {
                    let outcome = &mut outcomes[i];
                    result.external_updates += usize::from(outcome.external_update);
                    let values = outcome.values(&state, &current);
                    combinations = combinations.saturating_mul(values.len());
                    choices.push(values.to_vec());
                }
                let selected: Vec<_>;
                let dimensions = if combinations > ENUMERATION_LIMIT {
                    &all_domains
                } else {
                    selected = choices.iter().map(Vec::as_slice).collect();
                    &selected
                };
                product(dimensions, |s| {
                    successors.insert(s.to_vec());
                    if result.states.len() + successors.len() > STATE_LIMIT {
                        return Err(format!(
                            "joint control closure exceeded {STATE_LIMIT} states"
                        ));
                    }
                    Ok(())
                })?;
            }
            discovered.extend(
                successors
                    .into_iter()
                    .filter(|s| !result.states.contains(s)),
            );
        }
        result.states.extend(discovered.iter().cloned());
        if result.states.len() > STATE_LIMIT {
            return Err(format!(
                "joint control closure exceeded {STATE_LIMIT} states"
            ));
        }
        frontier = discovered;
    }
    Ok(result)
}
