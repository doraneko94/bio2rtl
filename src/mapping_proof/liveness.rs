//! Trace transitive combinational dependencies of public nets, storage and preserved primitives.
use super::{Map, Result, Set, Value, items, json, name};
use crate::boolean::proof::input_names;

fn is_literal(n: &str) -> bool {
    matches!(
        n,
        "0" | "1" | "1'b0" | "1'b1" | "1'h0" | "1'h1" | "1'd0" | "1'd1"
    )
}
struct Roots(Map<String, Set<String>>);
impl Roots {
    fn add(&mut self, net: &Value, reason: &str) {
        if let Some(n) = net.as_str()
            && !is_literal(n)
        {
            self.0.entry(n.into()).or_default().insert(reason.into());
        }
    }
    fn expression(&mut self, e: &Value, reason: &str) {
        let mut vars = Set::new();
        input_names(e, &mut vars);
        for n in vars {
            if !is_literal(&n) {
                self.0.entry(n).or_default().insert(reason.into());
            }
        }
    }
}
pub(crate) fn analyze(contracts: &[Value], graph: &Value) -> Result<Value> {
    let mut comb = Map::new();
    let mut owners: Map<&str, Set<&str>> = Map::new();
    let mut roots = Roots(Map::new());
    for c in contracts {
        let component = c["component_class"].as_str().unwrap_or("");
        if let Some(outputs) = c["combinational_outputs"].as_object() {
            for (k, e) in outputs {
                if comb.insert(k.as_str(), e).is_some_and(|old| old != e) {
                    return Err(format!("global combinational role collision {k}"));
                }
                owners.entry(k).or_default().insert(component);
            }
        }
        for ff in items(&c["dffs"]) {
            roots.add(&ff["clock"], &format!("{component}:dff_clock"));
            roots.add(&ff["reset"], &format!("{component}:dff_reset"));
            roots.expression(&ff["d_expr"], &format!("{component}:dff_d"));
        }
        for p in items(&c["primitives"]) {
            roots.add(&p["input"], &format!("{component}:primitive_input"));
            roots.expression(
                &p["input_expr"],
                &format!("{component}:primitive_input_expr"),
            );
        }
        for l in items(&c["latches"]) {
            for side in ["set", "reset"] {
                for n in items(&l[format!("{side}_inputs")]) {
                    roots.add(n, &format!("{component}:latch_{side}"))
                }
                if let Some(m) = l[format!("{side}_input_exprs")].as_object() {
                    for e in m.values() {
                        roots.expression(e, &format!("{component}:latch_{side}_expr"))
                    }
                }
            }
        }
    }
    let assignments = items(&graph["assignments"])
        .iter()
        .filter_map(|v| Some((v["lhs"].as_str()?, v["rhs"].as_str()?)))
        .collect::<Map<_, _>>();
    for p in items(&graph["ports"])
        .iter()
        .filter(|p| p["direction"] == "output")
    {
        let public = name(&p["name"])?;
        let mut n = public;
        let mut seen = Set::new();
        while let Some(next) = assignments.get(n) {
            if !seen.insert(n) {
                return Err(format!(
                    "assignment cycle while resolving top output {public}"
                ));
            }
            n = next;
        }
        roots.add(&json!(n), &format!("top_output:{public}"));
    }
    let mut live = Set::new();
    let mut stack = roots
        .0
        .keys()
        .filter(|n| comb.contains_key(n.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    while let Some(n) = stack.pop() {
        if live.insert(n.clone()) {
            let mut deps = Set::new();
            input_names(comb[n.as_str()], &mut deps);
            stack.extend(
                deps.into_iter()
                    .filter(|d| comb.contains_key(d.as_str()) && !live.contains(d)),
            );
        }
    }
    let removed = comb
        .keys()
        .filter(|n| !live.contains(**n))
        .copied()
        .collect::<Vec<_>>();
    let pruned = removed
        .iter()
        .map(|&n| (n, &owners[n]))
        .collect::<Map<_, _>>();
    Ok(
        json!({"version":"bio2rtl-semantic-combinational-liveness-v1","status":"PASS","root_nets":roots.0.keys().collect::<Vec<_>>(),"root_reasons":roots.0,
        "live_combinational_outputs":live,"pruned_combinational_outputs":removed,"combinational_output_count_before":comb.len(),"combinational_output_count_after":live.len(),"pruned_owners":pruned}),
    )
}
pub(crate) fn prune(mut c: Value, proof: &Value) -> Result<Value> {
    let live = items(&proof["live_combinational_outputs"])
        .iter()
        .map(name)
        .collect::<Result<Set<_>>>()?;
    let mut removed = Set::new();
    if let Some(outputs) = c["combinational_outputs"].as_object_mut() {
        outputs.retain(|n, _| {
            let keep = live.contains(n.as_str());
            if !keep {
                removed.insert(n.clone());
            }
            keep
        });
    } else {
        c["combinational_outputs"] = json!({});
    }
    let exposed = items(&c["interface_outputs"])
        .iter()
        .map(name)
        .collect::<Result<Vec<_>>>()?;
    c["interface_outputs"] = json!(
        exposed
            .into_iter()
            .filter(|&n| !removed.contains(n))
            .collect::<Vec<_>>()
    );
    c["liveness_pruned_outputs"] = json!(removed);
    Ok(c)
}
