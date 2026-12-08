//! Find minimum conjunctions that select exactly the requested legal-product states.
use super::{Map, Result, Set, Value, int, ints, items, name, names};
use crate::event_expr::Registers;
use serde_json::json;
pub struct Domain<'a> {
    pub members: Map<i64, Vec<Registers>>,
    controls: Map<Vec<i64>, i64>,
    control_names: Vec<String>,
    pub edges: &'a [Value],
    columns: Map<String, usize>,
    table: &'a Value,
    pub event: &'a str,
    terminal: &'a str,
    terminal_value: i64,
}
impl<'a> Domain<'a> {
    pub fn new(
        q: &Value,
        table: &'a Value,
        legal: &'a Value,
        ctrl: &Value,
        info: &'a Value,
    ) -> Result<Self> {
        let tracked = names(&q["tracked_registers"])?;
        let mut members = Map::new();
        for c in items(&q["classes"]) {
            let mut states = Vec::new();
            for row in items(&c["states"]) {
                states.push(tracked.iter().cloned().zip(ints(row)?).collect());
            }
            members.insert(int(&c["code"])?, states);
        }
        let controls = items(&ctrl["state_rows"])
            .iter()
            .map(|r| Ok((ints(&r["pattern"])?, int(&r["state"])?)))
            .collect::<Result<_>>()?;
        let columns = names(&legal["edge_tuple"])?
            .into_iter()
            .enumerate()
            .map(|(i, c)| (c, i))
            .collect();
        Ok(Self {
            members,
            controls,
            control_names: names(&ctrl["control_registers"])?,
            edges: items(&legal["unique_edges"]),
            columns,
            table,
            event: name(&info["commit_event"])?,
            terminal: name(&info["terminal_count_source"])?,
            terminal_value: int(&info["terminal_value"])?,
        })
    }
    fn control(&self, regs: &Registers) -> Result<Option<i64>> {
        let key = self
            .control_names
            .iter()
            .map(|s| {
                regs.get(s)
                    .copied()
                    .ok_or_else(|| format!("unknown control register {s}"))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(self.controls.get(&key).copied())
    }
    pub fn classes(&self, tids: &Set<String>) -> Result<Set<i64>> {
        let mut direct = Set::new();
        for (k, r) in self.table["rows"]
            .as_object()
            .ok_or("missing direct table rows")?
        {
            if items(&r[self.event]).iter().any(|a| {
                a["transition_id"]
                    .as_str()
                    .is_some_and(|s| tids.contains(s))
            }) {
                direct.insert(k.parse::<i64>().map_err(|e| e.to_string())?);
            }
        }
        let (Some(&ci), Some(&ei)) = (self.columns.get("class"), self.columns.get("event")) else {
            return Ok(direct);
        };
        let ti = self.columns.get(self.terminal);
        let mut legal = Set::new();
        for e in self.edges {
            let c = int(&e[ci])?;
            if direct.contains(&c)
                && e[ei] == self.event
                && match ti {
                    Some(&i) => int(&e[i])? == self.terminal_value,
                    None => true,
                }
            {
                legal.insert(c);
            }
        }
        Ok(legal)
    }
    pub fn metadata(&self, classes: &Set<i64>) -> Result<(Registers, Set<i64>)> {
        let mut values: Map<String, Set<i64>> = Map::new();
        let mut control = Set::new();
        for c in classes {
            for regs in self.members.get(c).into_iter().flatten() {
                for (k, v) in regs {
                    values.entry(k.clone()).or_default().insert(*v);
                }
                if let Some(s) = self.control(regs)? {
                    control.insert(s);
                }
            }
        }
        Ok((
            values
                .into_iter()
                .filter(|(_, v)| v.len() == 1)
                .map(|(k, v)| (k, *v.first().unwrap()))
                .collect(),
            control,
        ))
    }
    pub fn samples(&self) -> Result<Map<Registers, Set<i64>>> {
        let col = |k: &str| {
            self.columns
                .get(k)
                .copied()
                .ok_or_else(|| format!("legal_product lacks requested semantic axis {k}"))
        };
        let (Some(&ci), Some(&ei)) = (self.columns.get("class"), self.columns.get("event")) else {
            return Err("legal_product lacks class/event axes".into());
        };
        let mut result: Map<_, Set<i64>> = Map::new();
        let mut visited = Set::new();
        for e in self.edges.iter().filter(|e| e[ei] == self.event) {
            let c = int(&e[ci])?;
            let raw = &e[col(self.terminal)?];
            let t = int(raw).map_err(|_| {
                format!(
                    "non-scalar semantic axis {}: {}",
                    self.terminal,
                    crate::semantic_literal::repr(raw)
                )
            })?;
            // Only the quotient class and terminal value contribute to the sampled register set.
            if !visited.insert((c, t)) {
                continue;
            }
            for r in self.members.get(&c).into_iter().flatten() {
                let mut v = r.clone();
                v.insert(self.terminal.into(), t);
                if let Some(state) = self.control(&v)? {
                    v.insert("CONTROL_STATE".into(), state);
                }
                result.entry(v).or_default().insert(c);
            }
        }
        Ok(result)
    }
    pub fn synth(
        &self,
        samples: &Map<Registers, Set<i64>>,
        classes: &Set<i64>,
        preferred: &[&str],
    ) -> Result<Value> {
        let mut target = Vec::new();
        let mut off = Vec::new();
        for (r, cs) in samples {
            let eligible = r.get(self.terminal) == Some(&self.terminal_value);
            let mut flags = cs.iter().map(|c| eligible && classes.contains(c));
            let first = flags.next().unwrap_or(false);
            if flags.any(|v| v != first) {
                return Err(format!(
                    "load predicate is not a function of projected semantic state: classes={:?}",
                    cs.iter().collect::<Vec<_>>()
                ));
            }
            if first {
                target.push(r);
            } else {
                off.push(r);
            }
        }
        let first = target
            .first()
            .ok_or("empty target set for load predicate synthesis")?;
        let mut atoms: Vec<_> = first
            .iter()
            .filter(|(k, v)| target.iter().all(|r| r.get(*k) == Some(*v)))
            .collect();
        atoms.sort_by_key(
            |(k, _)| match preferred.iter().position(|x| *x == k.as_str()) {
                Some(i) => (0, i),
                None if k.as_str() == "CONTROL_STATE" => (2, 0),
                _ => (1, 0),
            },
        );
        let mut solutions = 0;
        let mut best = Vec::new();
        for n in 0..=atoms.len() {
            combinations(atoms.len(), n, |ids| {
                if off.iter().all(|r| {
                    ids.iter()
                        .any(|&i| r.get(atoms[i].0).copied().unwrap_or(-0x7fff_ffff) != *atoms[i].1)
                }) {
                    if solutions == 0 {
                        best = ids.to_vec();
                    }
                    solutions += 1;
                }
            });
            if solutions > 0 {
                break;
            }
        }
        if solutions == 0 {
            return Err("no exact conjunction found on legal semantic domain".into());
        }
        let md = best
            .iter()
            .map(|&i| json!({"kind":"EQ_CONST","source":atoms[i].0,"value":atoms[i].1}))
            .collect::<Vec<_>>();
        Ok(
            json!({"kind":"semantic_equality_conjunction","atoms":md,"atom_count":best.len(),"minimum_solution_count":solutions,
            "domain_samples":samples.len(),"target_samples":target.len(),"exact_checks":samples.len(),"status":"PASS"}),
        )
    }
}
fn combinations(count: usize, n: usize, mut f: impl FnMut(&[usize])) {
    let mut selected = (0..n).collect::<Vec<_>>();
    loop {
        f(&selected);
        let Some(pos) = (0..n).rev().find(|&p| selected[p] != count - n + p) else {
            break;
        };
        selected[pos] += 1;
        for i in pos + 1..n {
            selected[i] = selected[i - 1] + 1;
        }
    }
}
