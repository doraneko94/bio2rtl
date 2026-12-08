//! Enumerate connected predicate components, then substitute the proven joint truth table.
use super::super::{Cube, GuardDomain, Map, Result, Set};
use crate::event_expr::{Expression, Registers, product};
use crate::event_relation::quoted_name;
use crate::semantic_json::{array, int, items, name, names, truthy};
use num_bigint::BigUint;
use num_traits::ToPrimitive;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Var {
    Gpio(i64),
    Reg(String),
    Sched(String),
}
impl Var {
    fn json(&self) -> Value {
        match self {
            Self::Gpio(n) => json!(["GPIO", n]),
            Self::Reg(n) => json!(["REG", n]),
            Self::Sched(n) => json!(["SCHED", n]),
        }
    }
    fn sort_key(&self) -> String {
        match self {
            Self::Gpio(i) => format!("('GPIO', {i})"),
            Self::Reg(n) => format!("('REG', {})", quoted_name(n)),
            Self::Sched(n) => format!("('SCHED', {})", quoted_name(n)),
        }
    }
}
fn variables(e: &Value, out: &mut Set<Var>) -> Result<bool> {
    if items(e).is_empty() {
        return Ok(true);
    }
    match e[0].as_str() {
        Some("REG") => {
            out.insert(Var::Reg(name(&e[1])?.into()));
        }
        Some("SCHED_REG") => {
            out.insert(Var::Sched(name(&e[1])?.into()));
        }
        Some("GPIO_INPUT") => return Ok(false),
        Some("BIT_VALUE") if e[1][0] == "GPIO_INPUT" => {
            out.insert(Var::Gpio(int(&e[2])?));
        }
        Some("BIT_VALUE") => return variables(&e[1], out),
        Some("OP")
            if e[1] == "AND"
                && items(&e[2]).len() == 2
                && ((e[2][0][0] == "GPIO_INPUT" && e[2][1][0] == "CONST")
                    || (e[2][1][0] == "GPIO_INPUT" && e[2][0][0] == "CONST")) =>
        {
            let c = if e[2][0][0] == "CONST" {
                &e[2][0][1]
            } else {
                &e[2][1][1]
            };
            let mask = crate::event_dependencies::word(c)?;
            out.extend((0..32).filter(|i| mask & (1 << i) != 0).map(Var::Gpio));
        }
        _ => {
            for x in items(e).iter().skip(1).filter(|x| x.is_array()) {
                if x[0].is_array() {
                    for y in items(x) {
                        if !variables(y, out)? {
                            return Ok(false);
                        }
                    }
                } else if !variables(x, out)? {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}
fn value_domains(ir: &Value) -> Result<Map<Var, Vec<i64>>> {
    let mut out = Map::new();
    for row in items(&ir["storage_optimization"]["register_storage"]) {
        let vals = row
            .get("reachable_values_upper_bound")
            .filter(|v| !v.is_null())
            .or_else(|| row.get("reachable_values").filter(|v| !v.is_null()));
        if let Some(vals) = vals {
            let vs = array(vals)?
                .iter()
                .map(|v| crate::event_dependencies::word(v).map(i64::from))
                .collect::<Result<Set<_>>>()?;
            out.insert(
                Var::Reg(name(&row["register"])?.into()),
                vs.into_iter().collect(),
            );
        }
    }
    for reg in items(&ir["architectural_registers"]) {
        let w = int(&reg["width"])?;
        if (0..=10).contains(&w) {
            out.entry(Var::Reg(name(&reg["id"])?.into()))
                .or_insert_with(|| (0..1 << w).collect());
        }
    }
    for sched in items(&ir["scheduler_owned_sources"]) {
        let id = name(&sched["id"])?;
        let mut values = Set::new();
        if sched["initial_value"][0] == "CONST" {
            values.insert(int(&sched["initial_value"][1])?);
        }
        match sched["maintenance"].as_str() {
            Some("CAPTURE_GPIO_INPUT") => values.extend([0, 1]),
            Some("EVENT_PHASE_AUTOMATON") => {
                for d in items(&ir["scheduler_detectors"])
                    .iter()
                    .filter(|d| d["phase_state"] == id)
                {
                    for k in ["phase_before", "phase_after"] {
                        if let Some(v) = d.get(k) {
                            values.insert(int(v)?);
                        }
                    }
                }
            }
            _ => (),
        }
        if !values.is_empty() {
            out.insert(Var::Sched(id.into()), values.into_iter().collect());
        }
    }
    Ok(out)
}
struct Component {
    pids: Vec<String>,
    vars: Vec<Var>,
    patterns: Option<Set<Vec<(String, bool)>>>,
    count: BigUint,
}
impl Component {
    fn finite(
        pids: Vec<String>,
        vars: Vec<Var>,
        domains: &Map<Var, Vec<i64>>,
        exprs: &Map<String, &Value>,
    ) -> Result<Self> {
        let dimensions: Vec<&[i64]> = vars
            .iter()
            .map(|v| match v {
                Var::Gpio(_) => &[0i64, 1][..],
                _ => domains[v].as_slice(),
            })
            .collect();
        let count = dimensions
            .iter()
            .fold(BigUint::from(1u8), |n, v| n * v.len());
        let patterns = if count <= BigUint::from(250000u32) {
            let mut patterns = Set::new();
            if count != BigUint::default() {
                let tests = pids
                    .iter()
                    .map(|p| Expression::parse(exprs[p]))
                    .collect::<Result<Vec<_>>>()?;
                product(&dimensions, |tuple| {
                    let mut regs = Registers::new();
                    let mut sched = Registers::new();
                    let mut gpio = 0;
                    for (v, &x) in vars.iter().zip(tuple) {
                        match v {
                            Var::Gpio(bit) => {
                                gpio |= (x & 1)
                                    .checked_shl(
                                        (*bit).try_into().map_err(|_| "invalid GPIO input bit")?,
                                    )
                                    .ok_or("invalid GPIO input bit")?;
                            }
                            Var::Reg(r) => {
                                regs.insert(r.clone(), x);
                            }
                            Var::Sched(r) => {
                                sched.insert(r.clone(), x);
                            }
                        }
                    }
                    let sig = pids
                        .iter()
                        .zip(&tests)
                        .map(|(p, e)| Ok((p.clone(), e.eval(&regs, &sched, gpio)? != 0)))
                        .collect::<Result<Vec<_>>>()?;
                    patterns.insert(sig);
                    Ok(())
                })?;
            }
            Some(patterns)
        } else {
            None
        };
        Ok(Self {
            pids,
            vars,
            patterns,
            count,
        })
    }
    fn json(&self) -> Value {
        json!({"predicates":self.pids,"variables":self.vars.iter().map(Var::json).collect::<Vec<_>>(),
        "truth_patterns":self.patterns,"assignment_count":serde_json::from_str::<Value>(&self.count.to_string()).unwrap(),"fallback_independent":self.patterns.is_none()})
    }
}
pub(super) struct Domain {
    aliases: Map<String, String>,
    components: Vec<Component>,
    literal_indices: Map<String, usize>,
    masks: Map<(usize, String, bool), Vec<u64>>,
    memo: RefCell<HashMap<Cube, bool>>,
}
impl Domain {
    pub(super) fn read(ir: &Value) -> Result<Self> {
        let mut aliases = Map::new();
        let mut first = HashMap::new();
        let mut exprs = Map::new();
        for row in items(&ir["predicate_basis"]) {
            let id = name(&row["id"])?;
            let e = &row["expression"];
            let alias = first.entry(e).or_insert(id);
            aliases.insert(id.into(), alias.to_string());
            exprs.entry(alias.to_string()).or_insert(e);
        }
        let domains = value_domains(ir)?;
        let mut pred_vars = Map::new();
        let mut finite = Map::new();
        let mut adj = Map::<Var, Set<Var>>::new();
        for (p, e) in &exprs {
            let mut vs = Set::new();
            let exact = variables(e, &mut vs)?;
            if exact
                && vs
                    .iter()
                    .all(|v| matches!(v, Var::Gpio(_)) || domains.contains_key(v))
            {
                for v in &vs {
                    adj.entry(v.clone()).or_default().extend(vs.iter().cloned());
                }
                finite.insert(p, vs.clone());
            }
            pred_vars.insert(p, exact.then_some(vs));
        }
        let mut starts = adj.keys().collect::<Vec<_>>();
        starts.sort_by_cached_key(|v| v.sort_key());
        let mut seen = Set::new();
        let mut components = Vec::new();
        let mut assigned = Set::new();
        for v in starts {
            if seen.contains(v) {
                continue;
            }
            let mut members = Set::new();
            let mut stack = vec![v];
            while let Some(x) = stack.pop() {
                if seen.insert(x.clone()) {
                    members.insert(x.clone());
                    stack.extend(adj[x].iter());
                }
            }
            let pids: Vec<_> = finite
                .iter()
                .filter(|(_, vs)| vs.is_subset(&members))
                .map(|(p, _)| (*p).clone())
                .collect();
            if !pids.is_empty() {
                assigned.extend(pids.iter().cloned());
                let mut vars: Vec<_> = members.into_iter().collect();
                vars.sort_by_cached_key(Var::sort_key);
                components.push(Component::finite(pids, vars, &domains, &exprs)?);
            }
        }
        let joint = &ir["joint_control_domain"];
        let canon = |p: &str| aliases.get(p).cloned().unwrap_or_else(|| p.into());
        let joint_set: Set<_> = items(&joint["predicate_ids"])
            .iter()
            .map(|v| Ok(canon(name(v)?)))
            .collect::<Result<_>>()?;
        if !joint_set.is_empty() {
            let mut retained = Vec::new();
            let mut removed = Set::new();
            for c in components {
                if c.pids.iter().any(|p| joint_set.contains(p)) {
                    if c.pids.iter().any(|p| !joint_set.contains(p)) {
                        return Err("joint control predicate domain partially overlaps an existing semantic component".into());
                    }
                    removed.extend(c.pids);
                } else {
                    retained.push(c);
                }
            }
            if removed != joint_set {
                return Err(
                    "joint control predicate ids not present in finite semantic components".into(),
                );
            }
            let mut patterns = Set::new();
            for sig in items(&joint["truth_patterns"]) {
                let mut row = Cube::new();
                for lit in items(sig) {
                    let n = canon(name(&lit["basis"])?);
                    let value = truthy(&lit["polarity"]);
                    if joint_set.contains(&n)
                        && row.insert(n.clone(), value).is_some_and(|old| old != value)
                    {
                        return Err(format!("contradictory joint truth pattern for {n}"));
                    }
                }
                if row.len() != joint_set.len() {
                    return Err("joint truth pattern does not cover every joint predicate".into());
                }
                patterns.insert(row.into_iter().collect());
            }
            if patterns.is_empty() {
                return Err("joint control predicate domain has no truth patterns".into());
            }
            let vars = names(&joint["tracked_registers"])?
                .into_iter()
                .map(Var::Reg)
                .collect();
            let count =
                BigUint::try_from(int(&joint["reachable_states"])?).map_err(|e| e.to_string())?;
            retained.push(Component {
                pids: joint_set.into_iter().collect(),
                vars,
                patterns: Some(patterns),
                count,
            });
            components = retained;
        }
        for (p, vs) in pred_vars {
            if !assigned.contains(p) {
                let mut vars: Vec<Var> = vs.clone().unwrap_or_default().into_iter().collect();
                vars.sort_by_cached_key(Var::sort_key);
                let c = if vs.is_some() && vars.is_empty() {
                    Component::finite(vec![p.clone()], vars, &domains, &exprs)?
                } else {
                    Component {
                        pids: vec![p.clone()],
                        vars,
                        patterns: None,
                        count: BigUint::default(),
                    }
                };
                components.push(c);
            }
        }
        let mut masks: Map<_, Vec<u64>> = Map::new();
        let mut literal_indices = Map::new();
        for (ci, c) in components.iter().enumerate() {
            for p in &c.pids {
                literal_indices.insert(p.clone(), ci);
            }
            if let Some(patterns) = &c.patterns {
                for (i, row) in patterns.iter().enumerate() {
                    for (p, pol) in row {
                        masks
                            .entry((ci, p.clone(), *pol))
                            .or_insert_with(|| vec![0; patterns.len().div_ceil(64)])[i / 64] |=
                            1 << (i % 64);
                    }
                }
            }
        }
        Ok(Self {
            aliases,
            components,
            literal_indices,
            masks,
            memo: RefCell::new(HashMap::new()),
        })
    }
    pub(super) fn describe(&self) -> Value {
        json!(
            self.components
                .iter()
                .map(Component::json)
                .collect::<Vec<_>>()
        )
    }
    pub(super) fn statistics(&self) -> (usize, usize, usize, Value) {
        let finite = self
            .components
            .iter()
            .filter(|c| c.patterns.is_some())
            .count();
        let max = self.components.iter().map(|c| &c.count).max();
        (
            self.aliases.values().collect::<Set<_>>().len(),
            finite,
            self.components.len() - finite,
            max.map(|n| {
                if let Some(n) = n.to_u64() {
                    json!(n)
                } else {
                    serde_json::from_str(&n.to_string()).unwrap()
                }
            })
            .unwrap_or(json!(0)),
        )
    }
    pub(super) fn canonical(&self, c: &Cube) -> Option<Cube> {
        let mut out = Cube::new();
        for (k, &v) in c {
            if out
                .insert(self.basis(k).into(), v)
                .is_some_and(|old| old != v)
            {
                return None;
            }
        }
        Some(out)
    }
    fn satisfiable(&self, c: &Cube) -> bool {
        if let Some(&v) = self.memo.borrow().get(c) {
            return v;
        }
        let mut partial: Map<usize, Vec<u64>> = Map::new();
        let ok = c.iter().all(|(k, &v)| {
            let Some(&ci) = self.literal_indices.get(k) else {
                return true;
            };
            if self.components[ci].patterns.is_none() {
                return true;
            }
            let Some(mask) = self.masks.get(&(ci, k.clone(), v)) else {
                return false;
            };
            match partial.entry(ci) {
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(mask.clone());
                    true
                }
                std::collections::btree_map::Entry::Occupied(mut e) => {
                    let mut any = 0;
                    for (x, y) in e.get_mut().iter_mut().zip(mask) {
                        *x &= y;
                        any |= *x;
                    }
                    any != 0
                }
            }
        });
        self.memo.borrow_mut().insert(c.clone(), ok);
        ok
    }
}
impl GuardDomain for Domain {
    fn basis<'a>(&'a self, s: &'a str) -> &'a str {
        self.aliases.get(s).map_or(s, String::as_str)
    }
    fn overlaps(&self, a: &Cube, b: &Cube) -> bool {
        if !super::super::overlaps(a, b) {
            return false;
        }
        let mut c = a.clone();
        c.extend(b.clone());
        self.satisfiable(&c)
    }
    fn subsumes(&self, general: &Cube, specific: &Cube) -> bool {
        if !self.satisfiable(specific) {
            return true;
        }
        general.iter().all(|(k, &p)| {
            if let Some(&v) = specific.get(k) {
                return p == v;
            }
            let mut witness = specific.clone();
            witness.insert(k.clone(), !p);
            !self.satisfiable(&witness)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_joint_components_can_replace_the_cartesian_domain() {
        let mut ir = json!({"architectural_registers":[{"id":"r","width":1}],
          "predicate_basis":[{"id":"zero","expression":["EQ_CONST",["REG","r"],0]},
              {"id":"one","expression":["EQ_CONST",["REG","r"],1]},
              {"id":"duplicate","expression":["EQ_CONST",["REG","r"],0]}]});
        let d = Domain::read(&ir).unwrap();
        let zero = Cube::from([("zero".into(), true)]);
        let one = Cube::from([("one".into(), true)]);
        assert_eq!(
            d.canonical(&Cube::from([("duplicate".into(), true)])),
            Some(zero.clone())
        );
        assert!(!d.overlaps(&zero, &one));
        assert!(d.subsumes(&Cube::from([("one".into(), false)]), &zero));
        ir["joint_control_domain"] = json!({"predicate_ids":["zero"],"reachable_states":1,
          "tracked_registers":["r"],"truth_patterns":[[{"basis":"zero","polarity":true}]]});
        assert!(Domain::read(&ir).is_err());
        ir["joint_control_domain"]["predicate_ids"] = json!(["one", "zero"]);
        assert!(Domain::read(&ir).is_err());
        ir["joint_control_domain"]["truth_patterns"][0]
            .as_array_mut()
            .unwrap()
            .push(json!({"basis":"one","polarity":false}));
        let joint = Domain::read(&ir).unwrap();
        assert!(joint.overlaps(&zero, &Cube::new()));
        assert!(!joint.overlaps(&one, &Cube::new()));
    }
}
