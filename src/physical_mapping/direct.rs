//! Publish direct Phase40 cells, connectivity checks and their composition evidence.
use super::*;
use crate::{cell_mapper, physical::is_net, semantic_json::name, xschem::write_file};
fn driver_audit(c: &Circuit) -> Value {
    let mut drivers: Map<&str, Vec<(&str, &str)>> = Map::new();
    let mut uses = Vec::new();
    for cell in &c.cells {
        for (pin, net) in &cell.ports {
            if matches!(pin.as_str(), "Y" | "Q" | "QB") {
                drivers.entry(net).or_default().push((&cell.name, pin));
            } else if is_net(net) {
                uses.push((cell.name.as_str(), pin.as_str(), net.as_str()));
            }
        }
    }
    for a in &c.assignments {
        drivers.entry(&a.lhs).or_default().push(("assign", "lhs"));
        uses.push(("assign", "rhs", &a.rhs));
    }
    let ports = |direction: &str| {
        c.ports
            .iter()
            .filter(|p| p.direction == direction)
            .map(|p| p.name.as_str())
            .collect::<Set<_>>()
    };
    let inputs = ports("input");
    let multiple = drivers
        .iter()
        .filter(|(n, v)| v.len() > 1 && !matches!(**n, "1'b0" | "1'b1"))
        .collect::<Map<_, _>>();
    let missing = uses
        .into_iter()
        .filter(|(_, _, n)| {
            !matches!(*n, "1'b0" | "1'b1") && !inputs.contains(n) && !drivers.contains_key(n)
        })
        .map(|(c, p, n)| json!({"consumer":c,"pin":p,"net":n}))
        .collect::<Vec<_>>();
    let outputs = ports("output")
        .into_iter()
        .filter(|n| !drivers.contains_key(n))
        .collect::<Vec<_>>();
    json!({"multiple_drivers":multiple,"undriven_internal_inputs":missing,"undriven_top_outputs":outputs,"status":if multiple.is_empty() && missing.is_empty() && outputs.is_empty(){"PASS"}else{"FAIL"}})
}
pub(super) fn compile(root: &Path, config: &Path, arch: &Value) -> Result<Value> {
    let (_, cfg) = crate::project::load(config)?;
    let module = cfg
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let output = format!("{module}.structural.v");
    compile_named(root, config, arch, &module, Path::new(&output))
}

pub(crate) fn compile_named(
    root: &Path,
    config: &Path,
    arch: &Value,
    module: &str,
    output: &Path,
) -> Result<Value> {
    let b = root.join("build");
    let tech = root.join("technology");
    let inputs = crate::projection::direct_circuit(root, config, arch)?;
    let prim: Value = read_json(&tech.join("neutral_primitive_recipes_v1.json"))?;
    let library: Value = read_json(&tech.join("tr1um_cell_area.json"))?;
    let area: Area =
        serde_json::from_value(library["cell_area_um2"].clone()).map_err(|e| e.to_string())?;
    let mut composition = inputs.composition;
    let mut cells = Vec::new();
    for (contract, lib, prefix) in [
        (&inputs.events, Some(&prim), "nc_evt"),
        (&composition["storage_contract"], None, "nc_st"),
        (&composition["latch_contract"], Some(&prim), "nc_lt"),
    ] {
        if !contract.is_null() {
            cells.extend(cell_mapper::map_cells(
                contract,
                name(&contract["component_class"])?,
                prefix,
                lib,
            )?);
        }
    }
    let circuit = Circuit {
        version: "bio2rtl-physical-dhir-v1".into(),
        module: module.to_owned(),
        timescale: Some("`timescale 1ns/1ps".into()),
        cells,
        ports: serde_json::from_value(inputs.ports.clone()).map_err(|e| e.to_string())?,
        assignments: serde_json::from_value(inputs.assignments.clone())
            .map_err(|e| e.to_string())?,
    };
    let mode = "phase40-direct-no-architecture-certificate-conservative";
    let ir = json!({"version":circuit.version,"module":module,"timescale":circuit.timescale,"technology":"TR-1um","ports":inputs.ports,"cells":circuit.cells,"assignments":inputs.assignments,
    "source_architecture_dhir_version":arch["version"],"mapping_mode":mode,"trusted_sv_read_by_mapper":false,"free_running_clock_created":false,"synthetic_polling_phase_created":false});
    let stage10 = "stage10_no_cert_physical_dhir.json";
    let standard = "physical_dhir_v18_stage7.json";
    write_json(&b.join(stage10), &ir)?;
    write_json(&b.join(standard), &ir)?;
    let sv = b.join(output);
    write_file(&sv, &circuit.verilog()?)?;
    let output = sv
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("missing structural output filename")?;
    let audit = driver_audit(&circuit);
    composition["driver_audit"] = audit.clone();
    composition["status"] = audit["status"].clone();
    let file = "stage10_no_cert_composition_proof.json";
    write_json(&b.join(file), &composition)?;
    let h = audit::histogram(&circuit.cells);
    let area_sum = audit::histogram_area(&h, &area)?;
    let summary = audit::summary(&circuit.cells, &inputs.assignments, Some(&area))?;
    let dffr = h.get("DFFR").copied().unwrap_or(0);
    let report = json!({"version":"bio2rtl-generic-no-cert-phase40-fallback-v2","status":audit["status"],"mapping_mode":mode,"total_cells":circuit.cells.len(),"dffr":dffr,"area_um2":area_sum,"histogram":h,
    "structural_sv":output,"physical_dhir":stage10,"logical_state_bits":items(&composition["state_layout"]).len(),"physical_state_dff_bits":dffr,"non_dff_latches":items(&composition["latch_contract"]["latches"]).len(),
    "composition_proof":file,"driver_audit":audit,"component_summary":summary,"trusted_sv_read_by_mapper":false,"free_running_clock_created":false,"synthetic_polling_phase_created":false});
    write_json(&b.join("stage10_no_cert_full_structural.json"), &report)?;
    let model = "PHASE40_DIRECT_CONSTRUCTION+NO_CERT_COMPOSITION";
    let selected = "SELECTED_PHYSICAL_MAP_PROOF.json";
    write_json(
        &b.join(selected),
        &json!({"version":"bio2rtl-selected-physical-map-proof-v2","status":audit["status"],"proof_model":model,"truth_checks":0,"counterexamples":[],"composition_proof":file,"free_running_clock_created":false,"synthetic_polling_phase_created":false}),
    )?;
    let stage7 = json!({"version":"bio2rtl-stage9-declarative-mapper-v2","status":audit["status"],"recipe_cache_misses":0,"generic_fallback_components":[],"component_selections":[],
    "components":summary.as_object().map_or(0,|m|m.len()),"total_cells":circuit.cells.len(),"dffr":dffr,"area_um2":area_sum,"physical_dhir":standard,"structural_sv":output,"trusted_sv_read_by_mapper":false,"mapping_mode":mode,
    "global_semantic_mapping":{"admissible":false,"selected":false,"reason":"optional architecture proof absent; conservative Phase40 direct fallback"},
    "selected_physical_mapping_proof":{"status":audit["status"],"truth_checks":0,"proof_file":selected,"proof_model":model},"component_summary":summary,"recipe_interface_rejections":[],"free_running_clock_created":false,"synthetic_polling_phase_created":false});
    write_json(&b.join("stage7_declarative_mapper_report.json"), &stage7)?;
    if audit["status"] != "PASS" {
        return Err(crate::semantic_literal::repr(&report));
    }
    Ok(stage7)
}
