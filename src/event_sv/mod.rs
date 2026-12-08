//! Emit SystemVerilog for the event relation using its verified physical storage plan.
mod conditions;
mod expr;
mod physical_source;
mod scheduler;
mod storage;
mod updates;
use crate::event_relation::write_text;
use crate::semantic_json::{array, int, items, name, truthy};
use crate::xschem::read_json;
use clap::Parser;
pub(crate) use conditions::action_groups;
pub(crate) use expr::Renderer;
use expr::id;
pub(crate) use physical_source::{physical_writes, storage_comment};
use serde_json::Value;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::{ffi::OsString, fmt::Write, path::PathBuf};
type Result<T> = std::result::Result<T, String>;

#[derive(Parser)]
struct Options {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    precise_expressions: bool,
    #[arg(long)]
    optimize_prefix_order: bool,
    #[arg(long)]
    bitwise_update_equations: bool,
    #[arg(long)]
    event_semantic_update_equations: bool,
    #[arg(long)]
    bitwise_outcome_lowering: bool,
}
fn generate(ir: &Value, a: &Options) -> Result<String> {
    let plan = &ir["storage_optimization"];
    if !truthy(plan) {
        return Err("Dedicated Event IR has no storage_optimization annotation".into());
    }
    if !truthy(&plan["safe_storage_proof"]) {
        return Err("storage optimization lacks a conservative source-relation proof".into());
    }
    let regs = storage::read(ir)?;
    let render = Renderer {
        widths: regs.iter().map(|r| (r.id, r.width)).collect(),
        precise: a.precise_expressions,
    };
    let physical: Map<_, _> = regs.iter().map(|r| (r.id, r.physical())).collect();
    let cross = a.event_semantic_update_equations;
    let bitwise = a.bitwise_update_equations || cross;
    let source = if cross {
        let meta = &ir["event_semantic_update_relation"];
        if !truthy(meta) {
            return Err(
                "event_semantic_update_equations requested without event_semantic_update_relation"
                    .into(),
            );
        }
        items(&meta["rules"])
    } else {
        array(&ir["update_rules"])?
    };
    let mut rules = Vec::new();
    for r in source {
        if !cross && !truthy(&r["materialize"]) {
            continue;
        }
        let target = name(&r["target"])?;
        if *physical
            .get(target)
            .ok_or_else(|| format!("unknown update target {target}"))?
        {
            rules.push(r);
        }
    }
    let mut sv = String::from(
        "`timescale 1ns/1ps\n\nmodule bio2rtl_generated (\n    input  logic        clk,\n    input  logic        reset,\n    input  logic [31:0] gpio_in,\n    output logic [31:0] gpio_out,\n    output logic [31:0] gpio_oe\n);\n\n// Dedicated event hardware with proof-backed event-boundary storage minimization.\n",
    );
    writeln!(
        sv,
        "// Physical storage plan: {} -> {} bits.\nlogic active_run;",
        int(&plan["preoptimization_storage_upper_bound_bits"])?,
        int(&plan["natural_storage_bits"])?
    )
    .unwrap();
    storage::declarations(&regs, &render, bitwise, &mut sv)?;
    sv.push('\n');
    scheduler::declarations(ir, cross, &mut sv)?;
    scheduler::predicates(ir, &rules, &regs, &render, &mut sv)?;
    let guards = if cross {
        conditions::factored(&rules, &mut sv)?
    } else {
        conditions::prefixes(&rules, a.optimize_prefix_order, &mut sv)?
    };
    sv.push('\n');
    if bitwise {
        let actions = if cross {
            let unique = guards.values().collect::<Set<_>>().len();
            writeln!(sv,"// Cross-event bitwise update-equation backend: {unique} shared detector+guard conditions.").unwrap();
            guards
        } else {
            conditions::actions(&rules, &guards, &mut sv)?
        };
        sv.push('\n');
        updates::bitwise(
            &regs,
            &rules,
            &actions,
            &render,
            a.bitwise_outcome_lowering,
            &mut sv,
        )?;
    } else {
        updates::priority(ir, &regs, &rules, &guards, &render, &mut sv)?;
    }
    sv.push_str("assign gpio_out = r_G_DATA;\nassign gpio_oe  = r_G_DIR;\n\nalways_ff @(posedge clk or posedge reset) begin\n    if (reset) begin\n        active_run <= 1'b0;\n");
    let reset_values: Map<_, _> = array(&ir["startup"]["register_values"])?
        .iter()
        .map(|s| Ok((name(&s["register"])?, int(&s["value"][1])?)))
        .collect::<Result<_>>()?;
    for r in regs.iter().filter(|r| r.physical()) {
        r.reset(
            *reset_values
                .get(r.id)
                .ok_or_else(|| format!("missing reset value for {}", r.id))?,
            &mut sv,
        )?;
    }
    for s in items(&ir["scheduler_owned_sources"]) {
        writeln!(
            sv,
            "        sched_{} <= 1'd{};",
            id(name(&s["id"])?),
            int(&s["initial_value"][1])? & 1
        )
        .unwrap();
    }
    sv.push_str("    end else begin\n");
    scheduler::maintenance(ir, &render, &mut sv)?;
    for r in regs.iter().filter(|r| r.physical()) {
        r.load(bitwise, &mut sv);
    }
    sv.push_str("        end\n    end\nend\n\n");
    for r in &regs {
        if !r.elided() && matches!(r.row["kind"].as_str(), Some("PHYSICAL" | "SEMANTIC")) {
            writeln!(
                sv,
                "wire [{}:0] r_{} = r_{};",
                r.width - 1,
                id(name(&r.row["provenance"])?),
                r.id
            )
            .unwrap();
        }
    }
    for s in items(&ir["scheduler_owned_sources"]) {
        writeln!(
            sv,
            "wire [0:0] r_{} = sched_{};",
            id(name(&s["source"])?),
            id(name(&s["id"])?)
        )
        .unwrap();
    }
    sv.push_str("\nendmodule\n");
    Ok(sv)
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Options::parse_from(args);
    let ir = read_json(&a.ir)?;
    write_text(&a.output, &generate(&ir, &a)?)?;
    Ok(format!("{}\n", a.output.display()))
}
