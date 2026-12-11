//! Recover a clocked word's alternative operations from its priority mux tree.
//! The syntax proposes a candidate; ROBDD comparison checks the resulting D bus.
use super::*;
use crate::word_updates::gpio::cuts::Storage;

struct Match<'a> {
    c: &'a Circuits,
    q: usize,
    mask: u32,
    pins: Binding,
    actions: BTreeSet<&'static str>,
    budget: usize,
}

impl Match<'_> {
    fn port(&mut self, role: &str, id: usize) -> Value {
        let key = format!("{role}_{id}");
        self.pins.insert(key.clone(), id);
        key.into()
    }

    /// Look for two Boolean requests in a bounded arithmetic cone. Selection
    /// of the operands is speculative; all four request combinations must
    /// reproduce the original D word, including carry, borrow and wrap.
    fn request_pair(&mut self, s: &mut Sample, id: usize) -> Option<Value> {
        let cone = self.c.needed_from([id], &BTreeMap::new());
        if cone.len() > 48 || !cone.iter().any(|i| self.c.nets[i].op == "sub") {
            return None;
        }
        let endpoints: Vec<_> = cone
            .iter()
            .copied()
            .filter(|i| {
                let n = &self.c.nets[i];
                n.variable_mask == 1
                    && n.fixed_ones == 0
                    && !self.c.needed_from([*i], &BTreeMap::new()).contains(&self.q)
            })
            .take(9)
            .collect();
        if endpoints.len() > 8 {
            return None;
        }
        for &up in &endpoints {
            for &down in &endpoints {
                if up == down || s.bdd.len() > 160_000 {
                    continue;
                }
                let pins = BTreeMap::from([
                    ("up".into(), up),
                    ("down".into(), down),
                    ("q".into(), self.q),
                ]);
                let eq = json!([
                    "select",
                    "up",
                    ["select", "down", "q", ["add", "q", 1]],
                    ["select", "down", ["sub", "q", 1], "q"]
                ]);
                // An interior adder may be wider than the stored word.
                // Match the original operation at its own observation mask.
                if equivalent(s, self.c, id, &pins, &eq) {
                    let u = self.port("up", up);
                    let d = self.port("down", down);
                    self.actions.extend(["increment", "decrement"]);
                    return Some(json!([
                        "select",
                        u,
                        ["select", d, "q", ["add", "q", 1]],
                        ["select", d, ["sub", "q", 1], "q"]
                    ]));
                }
            }
        }
        None
    }

    fn tree(&mut self, s: &mut Sample, id: usize, path: usize) -> Option<Value> {
        self.budget = self.budget.checked_sub(1)?;
        if s.bdd.len() > 160_000 {
            return None;
        }
        if id == self.q {
            return Some(json!("q"));
        }
        let n = &self.c.nets[&id];
        let lit =
            |id: usize| (self.c.nets[&id].op == "literal").then(|| self.c.nets[&id].value.unwrap());
        if n.op == "select" {
            let [guard, yes, no] = n.inputs[..] else {
                return None;
            };
            let cond = s.net_bits[guard].into_iter().fold(0, |v, b| s.bdd.or(v, b));
            let off = s.bdd.not(cond);
            let take = s.bdd.and(path, cond);
            let skip = s.bdd.and(path, off);
            if take == 0 {
                return self.tree(s, no, skip);
            }
            if skip == 0 {
                return self.tree(s, yes, take);
            }
            let pin = self.port("enable", guard);
            return Some(json!([
                "select",
                pin,
                self.tree(s, yes, take)?,
                self.tree(s, no, skip)?
            ]));
        }
        if let Some(v) = lit(id) {
            self.actions.insert(if v == 0 { "clear" } else { "load" });
            return Some(v.into());
        }
        if let [a, b] = n.inputs[..] {
            let k = lit(b);
            let (term, step) = if a == self.q { (a, k) } else { (b, lit(a)) };
            let operation = match (n.op, term == self.q, step.map(|x| x & self.mask)) {
                ("add", true, Some(1)) => Some(("increment", "add")),
                ("add", true, Some(k)) if k == self.mask => Some(("decrement", "sub")),
                ("sub", true, Some(1)) if a == self.q => Some(("decrement", "sub")),
                ("shl", true, Some(1)) if a == self.q => Some(("shift_left", "shl")),
                ("shr", true, Some(1)) if a == self.q => Some(("shift_right", "shr")),
                _ => None,
            };
            if let Some((action, op)) = operation {
                self.actions.insert(action);
                return Some(json!([op, "q", 1]));
            }
            if matches!(n.op, "add" | "sub") {
                if let Some(pair) = self.request_pair(s, id) {
                    return Some(pair);
                }
                let operand = if a == self.q {
                    Some(b)
                } else if n.op == "add" && b == self.q {
                    Some(a)
                } else {
                    None
                };
                if let Some(amount) = operand
                    .filter(|v| !self.c.needed_from([*v], &BTreeMap::new()).contains(&self.q))
                {
                    self.actions.insert(if n.op == "add" {
                        "add_amount"
                    } else {
                        "subtract_amount"
                    });
                    return Some(json!([n.op, "q", self.port("amount", amount)]));
                }
            }
            // Compilers often zero-extend by shifting out/back, or by AND.
            // Only propose stripping these. The final proof must accept it.
            if matches!(n.op, "shr" | "shl" | "and")
                && k.is_some()
                && !matches!(self.c.nets[&a].op, "previous" | "sample" | "literal")
                && self.c.needed_from([a], &BTreeMap::new()).contains(&self.q)
            {
                return self.tree(s, a, path);
            }
        }
        // An independent parallel load is a real boundary. Never make the
        // entire next-state word (or a disguised feedback branch) a load pin.
        if self.c.needed_from([id], &BTreeMap::new()).contains(&self.q) {
            return None;
        }
        self.actions.insert("load");
        Some(self.port("parallel", id))
    }
}

pub(super) fn recognize(s: &mut Sample, c: &Circuits, r: &Storage) -> Option<Value> {
    let mask = r.variable_mask;
    if mask < 3 || mask & mask.wrapping_add(1) != 0 {
        return None;
    }
    let (&q, _) = c
        .nets
        .iter()
        .find(|(_, n)| n.op == "previous" && n.value == Some(r.word as u32))?;
    let mut m = Match {
        c,
        q,
        mask,
        pins: BTreeMap::from([("q".into(), q)]),
        actions: BTreeSet::new(),
        budget: 48,
    };
    let mut eq = m.tree(s, r.d, 1)?;
    let kind = if m.actions.contains("add_amount") || m.actions.contains("subtract_amount") {
        "accumulator"
    } else if m.actions.contains("shift_left") || m.actions.contains("shift_right") {
        if !m.actions.contains("load")
            || m.actions
                .iter()
                .any(|a| matches!(*a, "increment" | "decrement"))
        {
            return None;
        }
        "parallel_load_shift_register"
    } else if m.actions.contains("increment") && m.actions.contains("decrement") {
        "up_down_counter"
    } else if m.actions.contains("increment") || m.actions.contains("decrement") {
        "guarded_counter"
    } else if m.actions.len() == 1 && m.actions.contains("load") {
        let sources: BTreeSet<_> = m
            .pins
            .iter()
            .filter(|(k, _)| k.starts_with("parallel_"))
            .map(|(_, v)| *v)
            .collect();
        if sources.len() != 1 {
            return None;
        }
        let x = *sources.first()?;
        let cone = c.needed_from([r.d], &BTreeMap::new());
        let mut found = None;
        for &cmp in &cone {
            let n = &c.nets[&cmp];
            if n.op != "ltu" || !(n.inputs == [q, x] || n.inputs == [x, q]) {
                continue;
            }
            let is_max = n.inputs == [q, x];
            for &en in cone
                .iter()
                .filter(|id| {
                    let gate = &c.nets[id];
                    gate.variable_mask == 1
                        && gate.fixed_ones == 0
                        && !c.needed_from([**id], &BTreeMap::new()).contains(&q)
                })
                .take(32)
            {
                let pins =
                    BTreeMap::from([("q".into(), q), ("x".into(), x), ("enable".into(), en)]);
                let cmp = if is_max {
                    json!(["ltu", "q", "x"])
                } else {
                    json!(["ltu", "x", "q"])
                };
                let next = json!(["select", "enable", ["select", cmp, "x", "q"], "q"]);
                if equivalent(s, c, r.d, &pins, &next) {
                    m.pins = pins;
                    eq = next;
                    found = Some(if is_max {
                        "enabled_max_hold"
                    } else {
                        "enabled_min_hold"
                    });
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        found?
    } else {
        return None;
    };
    if !equivalent(s, c, r.d, &m.pins, &eq) {
        return None;
    }
    let params = json!({"cell":kind,"state_word":r.word,"initial":r.initial,"actions":m.actions,
        "equation":eq,"bindings":m.pins,"proof":"Priority-ordered word transfer compared on all retained bits by ROBDD; conditions are bound nets sampled together."});
    Some(super::super::groups::group(
        c,
        r.d,
        kind,
        &m.pins.values().copied().collect::<Vec<_>>(),
        mask.count_ones(),
        params,
    ))
}
