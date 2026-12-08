//! Generate components in manifest order so later proofs can refer to earlier output nets.
use super::*;
use crate::{component_graph, event_relation::write_json, interface};
use std::fs;

fn prune(contracts: &mut Map<String, Value>, required: &Set<String>) -> Result<Vec<String>> {
    let mut removed = Vec::new();
    loop {
        let mut dead = None;
        for (name, c) in contracts.iter() {
            if ["dffs", "latches", "primitives"]
                .iter()
                .any(|k| truthy(&c[*k]))
            {
                continue;
            }
            let mut outputs = strings(&c["interface_outputs"])?
                .into_iter()
                .collect::<Set<_>>();
            if let Some(nodes) = c["combinational_outputs"].as_object() {
                outputs.extend(nodes.keys().cloned());
            }
            if !outputs.is_disjoint(required) {
                continue;
            }
            if contracts
                .iter()
                .filter(|(k, _)| *k != name)
                .any(|(_, other)| {
                    items(&other["interface_inputs"])
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|n| outputs.contains(n))
                })
            {
                continue;
            }
            dead = Some(name.clone());
            break;
        }
        let Some(dead) = dead else {
            break;
        };
        contracts.remove(&dead);
        removed.push(dead);
    }
    Ok(removed)
}
impl Context<'_> {
    pub(in crate::projection) fn generate_contracts(&self, plan: &Value) -> Result<Value> {
        let build = self.root.join("build");
        let dir = build.join("semantic_neutral_contracts");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut manifest = self.manifest(true)?;
        let manifest_path = build.join("semantic_component_manifest.json");
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        let mut contracts = Map::new();
        for item in items(&manifest["components"]) {
            let comp = name(&item["component_class"])?;
            let generator = name(&item["generator"])?;
            let op = serde_json::from_value(
                json!({"generator":generator,"component":comp,"control_encoding_plan":plan}),
            )
            .map_err(|_| format!("no neutral contract generator registered for {generator:?}"))?;
            let mut c = self.lower_component(op)?;
            if c["component_class"] != comp {
                return Err(format!(
                    "component manifest/generator mismatch {comp:?} != {}",
                    c["component_class"]
                ));
            }
            c["manifest_generator"] = json!(generator);
            let claims = [
                "claims_physical_roles",
                "claims_proofs",
                "claims_non_dff_roles",
            ]
            .into_iter()
            .map(|key| (key, item.get(key).cloned().unwrap_or_else(|| json!([]))))
            .collect::<Map<_, _>>();
            c["manifest_claims"] = json!(claims);
            write_json(&dir.join(format!("{comp}.json")), &c)?;
            contracts.insert(comp.to_owned(), c);
        }
        let core =
            interface::resolve_with_config(self.root, self.config, interface::Mode::Core, false)?;
        let (_, mut required) = component_graph::boundary(&core)?;
        if let Some(aliases) = core["core_aliases"].as_object() {
            for net in aliases.values() {
                required.insert(name(net)?.into());
            }
        }
        let pruned = prune(&mut contracts, &required)?;
        if !pruned.is_empty() {
            for c in &pruned {
                fs::remove_file(dir.join(format!("{c}.json"))).map_err(|e| e.to_string())?;
            }
            manifest["components"]
                .as_array_mut()
                .ok_or("invalid component manifest")?
                .retain(|v| {
                    v["component_class"]
                        .as_str()
                        .is_some_and(|n| contracts.contains_key(n))
                });
            manifest["dead_stateless_components_pruned"] = json!(pruned);
            write_json(&manifest_path, &manifest)?;
        }
        let report = json!({"version":"bio2rtl-semantic-neutral-contract-generation-v2","status":manifest["status"],"components":contracts.keys().collect::<Vec<_>>(),"component_count":contracts.len(),
        "fixed_component_count_required":false,"dead_stateless_components_pruned":pruned,"manifest_status":manifest["status"]});
        write_json(
            &build.join("stage9b_semantic_contract_report.json"),
            &report,
        )?;
        Ok(report)
    }
}
