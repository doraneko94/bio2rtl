//! Check node drivers and summarize component boundaries in a physical mapping.
use super::{Area, Map, Result, Set, Value, json};
use crate::{
    physical::Cell,
    semantic_json::{items, name},
};
use indexmap::IndexMap;

fn output(pin: &str) -> bool {
    matches!(pin, "Y" | "Q" | "QB")
}
pub(super) fn ports(graph: &Value, direction: &str) -> Result<Vec<String>> {
    let mut names = items(&graph["ports"])
        .iter()
        .filter(|p| p["direction"] == direction)
        .map(|p| name(&p["name"]).map(str::to_owned))
        .collect::<Result<Vec<_>>>()?;
    names.sort();
    Ok(names)
}
pub(super) fn connectivity(
    cells: &[Cell],
    external: &[String],
    required: &[String],
    assignments: &Value,
) -> Result<Value> {
    type Connection<'a> = (&'a str, &'a str, &'a str);
    let mut drivers: Map<&str, Vec<Connection>> = Map::new();
    let mut uses: Map<&str, Vec<Connection>> = Map::new();
    for c in cells {
        for (pin, net) in &c.ports {
            let map = if output(pin) { &mut drivers } else { &mut uses };
            map.entry(net).or_default().push((&c.name, pin, &c.kind));
        }
    }
    let ext = external.iter().map(String::as_str).collect::<Set<_>>();
    let literal = |n: &str| matches!(n, "1'b0" | "1'b1");
    let mut undriven = Vec::new();
    for (&n, users) in &uses {
        if !literal(n) && !ext.contains(n) && !drivers.contains_key(n) {
            undriven.push(json!({"net":n,"users":&users[..16.min(users.len())]}));
        }
    }
    let multi = drivers
        .iter()
        .filter(|(_, xs)| xs.len() > 1)
        .map(|(n, xs)| json!({"net":n,"drivers":xs}))
        .collect::<Vec<_>>();
    let aliases = items(assignments)
        .iter()
        .map(|r| Ok((name(&r["lhs"])?, name(&r["rhs"])?)))
        .collect::<Result<Map<_, _>>>()?;
    let mut resolved = Set::new();
    let mut missing = Vec::new();
    for public in required {
        let n = aliases.get(public.as_str()).copied().unwrap_or(public);
        if literal(n) {
            continue;
        }
        resolved.insert(n);
        if !drivers.contains_key(n) && !ext.contains(n) {
            missing.push(json!({"output":public,"resolved_net":n}));
        }
    }
    let mut dangling = Vec::new();
    for (&n, pins) in &drivers {
        if resolved.contains(n) || uses.contains_key(n) {
            continue;
        }
        let ys = pins
            .iter()
            .filter(|(_, p, _)| *p == "Y")
            .collect::<Vec<_>>();
        if !ys.is_empty() {
            dangling.push(json!({"net":n,"drivers":ys}));
        }
    }
    let pass = undriven.is_empty() && multi.is_empty() && missing.is_empty() && dangling.is_empty();
    Ok(
        json!({"status":if pass{"PASS"}else{"FAIL"},"undriven":undriven,"multi_driver":multi,"missing_outputs":missing,
        "dangling_comb_outputs":dangling,"external_inputs":ext,"produced_net_count":drivers.len(),"consumed_net_count":uses.len()}),
    )
}
pub(super) fn histogram(cells: &[Cell]) -> IndexMap<&str, usize> {
    let mut hist = IndexMap::new();
    for c in cells {
        *hist.entry(c.kind.as_str()).or_default() += 1;
    }
    hist
}
pub(super) fn histogram_area(hist: &IndexMap<&str, usize>, area: &Area) -> Result<f64> {
    let mut v = 0.;
    for (kind, &n) in hist {
        v += area
            .get(*kind)
            .ok_or_else(|| format!("missing area for {kind}"))?
            * n as f64;
    }
    Ok(v)
}
pub(crate) fn summary(cells: &[Cell], assignments: &Value, area: Option<&Area>) -> Result<Value> {
    let mut users: Map<&str, Set<&str>> = Map::new();
    let mut driven = Map::new();
    let mut groups: Map<&str, Vec<&Cell>> = Map::new();
    for c in cells {
        let group = c.component.as_deref().unwrap_or("unclassified");
        groups.entry(group).or_default().push(c);
        for (pin, net) in c.ports.iter().filter(|(_, n)| crate::physical::is_net(n)) {
            if output(pin) {
                driven.insert(net.as_str(), group);
            } else {
                users.entry(net).or_default().insert(group);
            }
        }
    }
    for a in items(assignments) {
        users.entry(name(&a["rhs"])?).or_default().insert("__top__");
    }
    let mut result = json!({});
    for (g, cells) in groups {
        let mut inputs = Set::new();
        let mut counts = IndexMap::new();
        for c in &cells {
            *counts.entry(c.kind.as_str()).or_default() += 1;
            for (pin, n) in &c.ports {
                if !output(pin) && crate::physical::is_net(n) && driven.get(n.as_str()) != Some(&g)
                {
                    inputs.insert(n);
                }
            }
        }
        let outputs = driven
            .iter()
            .filter(|(n, owner)| {
                **owner == g && users.get(*n).is_some_and(|xs| xs.iter().any(|&x| x != g))
            })
            .map(|(n, _)| n)
            .collect::<Vec<_>>();
        result[g] = json!({"cell_count":cells.len(),"cell_histogram":counts,"interface_inputs":inputs,"interface_outputs":outputs});
        if let Some(area) = area {
            result[g]["area_um2"] = json!(histogram_area(&counts, area)?);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod release_tests {
    use super::*;
    use crate::mapping_proof::liveness;
    #[test]
    fn release_regression_logic_pass_manager_dead_cone() {
        let contract = json!({"component_class":"test_component","interface_inputs":["tick"],"interface_outputs":["live_evt","dead_evt"],"combinational_outputs":{"live_evt":["VAR","tick"],"dead_evt":["NOT",["VAR","tick"]]},"dffs":[],"primitives":[],"latches":[]});
        let graph = json!({"ports":[{"name":"tick","direction":"input"},{"name":"out","direction":"output"}],"assignments":[{"lhs":"out","rhs":"live_evt"}]});
        let live = liveness::analyze(std::slice::from_ref(&contract), &graph).unwrap();
        assert_eq!(live["live_combinational_outputs"], json!(["live_evt"]));
        assert_eq!(live["pruned_combinational_outputs"], json!(["dead_evt"]));
        let pruned = liveness::prune(contract, &live).unwrap();
        assert_eq!(
            pruned["combinational_outputs"],
            json!({"live_evt":["VAR","tick"]})
        );
        let cell: Cell = serde_json::from_value(
            json!({"name":"u_dead","type":"INV_X1","ports":{"A":"tick","Y":"dead_net"}}),
        )
        .unwrap();
        let audit = connectivity(&[cell], &["tick".into()], &[], &json!([])).unwrap();
        assert_eq!(audit["status"], "FAIL");
        assert!(
            !audit["dangling_comb_outputs"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        println!("SEMANTIC_DEAD_CONE_REGRESSION_TEST: PASS");
    }
}
