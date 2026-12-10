//! Recover concrete storage and the physical realization of each architectural register.
pub(crate) mod comparison;
mod natural;
pub(crate) use natural::{changed_bits, domain};
mod recurrence;
mod transforms;
use super::certificates;
use crate::event_relation::write_json;
use crate::file_hash::sha256;
use crate::semantic_json::{int, ints, items, name, truthy};
use crate::xschem::read_json;
use clap::Parser;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
struct Inventory {
    states: Vec<Value>,
    non_dff: Vec<Value>,
    derived: Vec<Value>,
    transforms: Vec<Value>,
    eliminated: Set<String>,
    selectors: Set<String>,
    excluded_gpio: Set<(String, i64)>,
}
impl Inventory {
    fn applied(&mut self, t: &str, mut meta: Value) {
        meta["transform"] = json!(t);
        meta["status"] = json!("APPLIED");
        self.transforms.push(meta);
    }
    fn skip(&mut self, t: &str, reason: &str) {
        self.transforms
            .push(json!({"transform":t,"status":"SKIPPED","reason":reason}));
    }
    fn add(&mut self, role: &str, bits: i64, mut meta: Value) {
        if bits > 0 {
            meta["role"] = json!(role);
            meta["bits"] = json!(bits);
            self.states.push(meta);
        }
    }
    fn residual(
        &mut self,
        phase: &Value,
        legal: &Value,
        storage: &Map<&str, &Value>,
        arch: &Map<&str, &Value>,
    ) -> Result<()> {
        let mut accounted = self.eliminated.clone();
        for (&reg, &s) in storage {
            let size = int(&s["storage_bits"])?;
            if self.eliminated.contains(reg) || size <= 0 {
                continue;
            }
            let a = arch.get(reg).copied().unwrap_or(&Value::Null);
            if a["kind"] == "GPIO" {
                let bits = s
                    .get("stored_bits")
                    .map(ints)
                    .transpose()?
                    .unwrap_or_default();
                let keep = if bits.is_empty() {
                    (0..size).collect::<Vec<_>>()
                } else {
                    bits.into_iter()
                        .filter(|b| !self.excluded_gpio.contains(&(reg.into(), *b)))
                        .collect()
                };
                accounted.insert(reg.into());
                if keep.is_empty() {
                    continue;
                }
                let role = match a["provenance"].as_str() {
                    Some("gpio_data") => "gpio_data_payload",
                    Some("gpio_direction") => "gpio_direction_payload",
                    _ => "gpio_storage",
                };
                let dom = natural::domain(phase, reg, s, Some(&keep))?;
                if let [bit] = keep.as_slice()
                    && dom["clock_domain"] == "EVENT_ONLY"
                    && dom["active_event_classes"] == json!(["EVENT_FREE"])
                    && let Some(ac) = recurrence::discover(phase, legal, reg, *bit, arch, storage)?
                {
                    let hidden = ac.get("hidden_sources").is_some();
                    for h in items(&ac["hidden_sources"]) {
                        let h = name(h)?;
                        self.eliminated.insert(h.into());
                        accounted.insert(h.into());
                        self.derived.push(json!({"target":h,"formula":format!("quotiented from reachable projection of {reg}[{bit}]"),"proof":"event_free_hidden_state_exact_quotient"}));
                    }
                    self.non_dff.push(json!({"role":format!("{role}_async_latch"),"bits":1,"semantic_source":reg,"semantic_bits":[bit],
                        "implementation_class":"cross_coupled_latch_candidate","proof":if hidden{"phase_ir_event_free_hidden_state_exact_quotient"}else{"phase_ir_detector_free_async_recurrence"},"async_recurrence":ac}));
                    continue;
                }
                self.add(role,keep.len() as i64,json!({"clock_domain":dom["clock_domain"],"semantic_source":reg,"semantic_bits":keep,"proof":"phase_ir_natural_storage","natural_update_domain":dom}));
            } else {
                let role = if self.selectors.contains(reg) {
                    "selector_context"
                } else {
                    "direct_state"
                };
                let dom = natural::domain(phase, reg, s, None)?;
                self.add(role,size,json!({"clock_domain":dom["clock_domain"],"semantic_source":reg,"proof":"phase_ir_natural_storage","natural_update_domain":dom}));
                accounted.insert(reg.into());
            }
        }
        for (r, s) in storage {
            if s["storage_bits"].as_i64().unwrap_or(0) > 0 && !accounted.contains(*r) {
                return Err(format!("unaccounted natural storage candidate {r}"));
            }
        }
        Ok(())
    }
    fn realize(&mut self) -> Result<(i64, i64, Vec<Value>)> {
        let (mut logical, mut physical) = (0, 0);
        let mut audit = Vec::new();
        for s in &mut self.states {
            let bits = int(&s["bits"])?;
            let dom = &s["natural_update_domain"];
            let split = s["proof"] == "phase_ir_natural_storage"
                && dom["clock_domain"] == "MULTI_PHASE_EDGE";
            let n = if split {
                items(&dom["phase_edges"]).len().max(2) as i64
            } else {
                1
            };
            let realized = bits * n;
            logical += bits;
            physical += realized;
            s["logical_state_bits"] = json!(bits);
            s["realization_dff_bits"] = json!(realized);
            s["requires_phase_split_realization"] = json!(split);
            if split {
                s["realization_policy"] = json!(
                    "separate single-edge banks; phase-specific consumer views; no synthetic dual-edge clock"
                );
            }
            audit.push(json!({"role":s["role"],"semantic_source":s["semantic_source"],"logical_bits":bits,"realization_dff_bits":realized,"requires_phase_split":split}));
        }
        Ok((logical, physical, audit))
    }
}
pub(crate) fn recover(phase_path: &Path, certs: &Path, out: &Path) -> Result<Value> {
    let result = model(phase_path, certs)?;
    write_json(out, &result)?;
    Ok(result)
}

fn model(phase_path: &Path, certs: &Path) -> Result<Value> {
    let (phase, phase_sha256) = crate::file_hash::read_json_hashed(phase_path)?;
    let path = phase_path.with_file_name("legal_product.json");
    let legal = if path.exists() {
        read_json(&path)?
    } else {
        json!({})
    };
    let catalog = certificates::discover(certs)?;
    let storage = items(&phase["storage_optimization"]["register_storage"])
        .iter()
        .map(|r| Ok((name(&r["register"])?, r)))
        .collect::<Result<Map<_, _>>>()?;
    let arch = items(&phase["architectural_registers"])
        .iter()
        .map(|r| Ok((name(&r["id"])?, r)))
        .collect::<Result<Map<_, _>>>()?;
    let latches = natural::latch_candidates(&phase, &storage, &arch)?;
    let mut inventory = Inventory::default();
    inventory.transform(&catalog, &storage, &latches)?;
    inventory.residual(&phase, &legal, &storage, &arch)?;
    let (logical, physical, realization) = inventory.realize()?;
    let mut counters = Vec::new();
    let mut shifts = Vec::new();
    for (&r, s) in &storage {
        if s["storage_bits"].as_i64().unwrap_or(0) > 0 {
            if s["recurrence_classes"]["COUNT"].as_i64().unwrap_or(0) > 0 {
                counters.push(r);
            }
            if s["storage_kind"] == "DIRECT"
                && s["recurrence_classes"]["SHIFT"].as_i64().unwrap_or(0) > 0
            {
                shifts.push(r);
            }
        }
    }
    Ok(
        json!({"version":"bio2rtl-dhir-v18-generic-optional-passes-v2","status":"PASS","recovery_mode":"generic optional proof-backed transforms over natural phase-IR storage",
        "input_phase_ir_sha256":phase_sha256,"certificate_audit":catalog.audit,"logical_state_bits":logical,"physical_dff_bits":physical,
        "semantic_storage_bits_legacy":logical,"physical_state":inventory.states,"non_dff_state":inventory.non_dff,"derived_state":inventory.derived,
        "physical_realization_audit":realization,"transform_audit":inventory.transforms,"discovery_audit":{"phase_ir_natural_storage_bits":phase["storage_optimization"]["natural_storage_bits"],
            "count_recurrence_candidates":counters,"shift_recurrence_candidates":shifts,"event_latch_candidates":latches,"v10_seed_read":false},
        "physical_realization_note":"Only proof-backed transformations are applied; non-applicable structures remain natural storage."}),
    )
}

fn bindings(
    v: &Value,
    authority: &Map<&str, String>,
    path: &mut Vec<String>,
    count: &mut usize,
) -> Result<()> {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                path.push(k.clone());
                if let (Some(expected), Some(s)) = (authority.get(k.as_str()), v.as_str())
                    && s.len() == 64
                {
                    if expected != s {
                        return Err(format!(
                            "certificate semantic binding mismatch at {}: declared {s}, generated {expected}",
                            path.join("/")
                        ));
                    }
                    *count += 1;
                }
                bindings(v, authority, path, count)?;
                path.pop();
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                path.push(i.to_string());
                bindings(v, authority, path, count)?;
                path.pop();
            }
        }
        _ => (),
    }
    Ok(())
}
pub(crate) fn report(root: &Path, config: &Path, ir: &Value, post: &Value) -> Result<String> {
    let build = root.join("build");
    let sem = build.join("semantic");
    let hash = |p: &Path| sha256(p).map_err(|e| e.to_string());
    let phase = hash(&sem.join("phase40.ir.json"))?;
    let quotient = hash(&sem.join("behavioral_quotient.json"))?;
    let authority = Map::from([
        (
            "relation_sha256",
            hash(&sem.join("corrected_relation.json"))?,
        ),
        ("ir_sha256", phase.clone()),
        ("phase40_ir_sha256", phase.clone()),
        ("quotient_sha256", quotient.clone()),
        ("behavioral_quotient_sha256", quotient),
        (
            "direct_table_sha256",
            hash(&sem.join("directfsm_table.json"))?,
        ),
        (
            "legal_product_sha256",
            hash(&sem.join("legal_product.json"))?,
        ),
    ]);
    let mut count = 0;
    for entry in fs::read_dir(build.join("generated_certificates")).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.extension().is_some_and(|s| s == "json") {
            bindings(
                &read_json(&p)?,
                &authority,
                &mut vec![p.file_name().unwrap().to_string_lossy().into_owned()],
                &mut count,
            )?;
        }
    }
    let bits = items(&ir["non_dff_state"])
        .iter()
        .map(|r| int(&r["bits"]))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .sum::<i64>();
    let r = json!({"status":"PASS","stage":"v17-stage5-seedless-architecture-recovery","physical_dff_bits":ir["physical_dff_bits"],
        "physical_state_entries":items(&ir["physical_state"]).len(),"non_dff_state_bits":bits,"v10_seed_read":ir["discovery_audit"]["v10_seed_read"],
        "trusted_architecture_manifest_read":false,"pre_generated_architecture_certificates_read":false,
        "input_dis_sha256":hash(&crate::project::workspace_dis(root)?)?,"toml_sha256":hash(config)?,"phase_ir_sha256":phase,
        "certificate_binding_checks":count,"certificate_binding_failures":0,"post_architecture_maturation_status":post["status"],"post_architecture_maturation_report":"post_architecture_maturation_report.json"});
    write_json(&build.join("report.json"), &r)?;
    Ok(serde_json::to_string_pretty(&r).map_err(|e| e.to_string())? + "\n")
}
#[derive(Parser)]
struct Args {
    #[arg(long)]
    phase: PathBuf,
    #[arg(long)]
    certificates: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    recover(&a.phase, &a.certificates, &a.output)?;
    Ok(format!("{}\n", a.output.display()))
}
