//! Run the compiler stages in dependency order in a prepared project workspace.
use crate::{fullchip, project, routing, xschem};
use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;

/// Compatibility entry point for callers that supplied an interpreter during the migration.
pub fn compile(root: &Path, _python: &OsStr) -> Result<(), String> {
    compile_workspace(root)
}

pub fn compile_workspace(root: &Path) -> Result<(), String> {
    let root = project::absolute(root)?;
    let config = project::workspace_config(&root)?;
    let (_, cfg) = project::load(&config)?;
    crate::timing::profile(&cfg)?;
    crate::timing::record_instruction_analysis(
        &project::workspace_dis(&root)?,
        &root.join("build"),
        cfg.mode,
    )?;
    if cfg.timing.quantum_sampled {
        return crate::word_updates::gpio::sampled::compile(&root, &cfg).map_err(|e| e.to_string());
    }
    if cfg.timing.acknowledge.is_some() {
        return crate::word_updates::gpio::build::compile(&root, &cfg).map_err(|e| e.to_string());
    }
    if cfg.timing.sample_filter.is_some() || cfg.mode == crate::timing::Mode::CycleEquivalent {
        return crate::timing::cycle::compile(&root, &cfg);
    }
    if cfg.mode == crate::timing::Mode::TimingEquivalent {
        return crate::timing::periodic::compile(&root, &cfg);
    }
    let binary = std::env::current_exe().map_err(|e| e.to_string())?;
    print!("{}", crate::semantic_frontend::run(&root, &binary)?);
    let build = root.join("build");
    {
        let mut proofs = crate::dynamic::ProofSequence::new(&build);
        print!("{}", crate::architecture::generate_in(&build, &mut proofs)?);
        let cert_dir = crate::dynamic::output_dir(&build, None);
        let report = if cert_dir == build.join("generated_certificates") {
            proofs.finish(&cert_dir)?
        } else {
            // An explicitly selected directory can contain different prerequisites.
            drop(proofs);
            crate::dynamic::run(&build, &cert_dir, "oe", true)?
        };
        print!("{report}");
    }
    let inventory = recover_architecture(&root, &config)?;
    let mut report = crate::physical_mapping::compile(
        crate::physical_mapping::Project {
            root: root.clone(),
            config: config.clone(),
            recipe_cache: None,
            neutral_cache: None,
        },
        inventory,
    )?;
    if let Some(fields) = report.as_object_mut() {
        fields.remove("component_summary");
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
    );
    print!("{}", xschem::export(&root)?);
    print!("{}", routing::export(&root)?);
    if cfg.physical_support {
        print!("{}", fullchip::export(&root)?);
    }
    let name = cfg.name;
    let x = build.join("xschem");
    println!("{}", build.join(format!("{name}.structural.v")).display());
    for suffix in ["_core.sch", "_core.sym", "_tb.sym"] {
        println!("{}", x.join(format!("{name}{suffix}")).display());
    }
    let mut support = Value::Null;
    if cfg.physical_support {
        for suffix in ["_fullchip.sch", "_fullchip.sym"] {
            println!("{}", x.join(format!("{name}{suffix}")).display());
        }
        let path = root.join("support_binding.json");
        if path.exists() {
            support = serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        }
    } else {
        println!("FULLCHIP_XSCHEM=N_A_NO_PHYSICAL_SUPPORT");
    }
    println!(
        "CORE_STATUS={}",
        support["semantic_core"]["status"]
            .as_str()
            .unwrap_or("GENERATED")
    );
    if cfg.physical_support {
        println!(
            "FULLCHIP_XSCHEM={}",
            support["fullchip_xschem_status"]
                .as_str()
                .unwrap_or("GENERATED")
        );
        println!(
            "FULLCHIP_VALIDATION={}",
            support["fullchip_validation_status"]
                .as_str()
                .unwrap_or("NOT_YET_ELECTRICALLY_VALIDATED")
        );
    } else {
        println!("N_A_NO_PHYSICAL_SUPPORT\nN_A_NO_PHYSICAL_SUPPORT");
    }
    Ok(())
}

pub(crate) fn recover_architecture(root: &Path, config: &Path) -> Result<Value, String> {
    let build = root.join("build");
    let inventory = crate::architecture::inventory::recover(
        &build.join("semantic/phase40.ir.json"),
        &build.join("generated_certificates"),
        &build.join("architecture_ir_v16_stage3_seedless.json"),
    )?;
    let maturity = crate::architecture::maturation::generate(root, config)?;
    print!(
        "{}",
        crate::architecture::inventory::report(root, config, &inventory, &maturity)?
    );
    Ok(inventory)
}
