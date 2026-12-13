//! Native stages of the BIO compiler.
mod abstract_storage;
pub mod architecture;
mod behavioral_quotient;
pub mod benchmark;
mod bio_sim_examples;
mod bit_liveness;
pub mod bitwidth;
pub mod boolean;
mod build_cli;
pub mod cell_mapper;
pub mod cfg;
pub mod cli;
mod combinations;
pub mod compiler;
mod component_graph;
mod correlated_state;
mod counter_ownership;
mod deploy;
mod derived_state;
mod direct_table;
pub mod disassembly;
mod dominance;
pub mod dynamic;
pub mod edge_model;
pub mod event_dependencies;
mod event_expr;
mod event_relation;
mod event_sim;
mod event_sv;
mod example_signals;
mod expression_minimization;
pub mod file_hash;
mod final_state;
mod framed_events;
pub mod fullchip;
mod guard_minimization;
mod history;
mod host_image;
mod integer;
pub mod interface;
mod joint_domain;
mod legal_product;
mod local_models;
pub mod logic_service;
pub mod loop_bound;
pub mod lower;
mod mapping_proof;
pub mod materialization;
pub mod observable;
mod observation_specialization;
mod phase_elision;
pub mod physical;
mod physical_mapping;
pub mod prepare;
mod production;
pub mod project;
mod project_cli;
mod projection;
mod recipe_keys;
pub mod register_updates;
pub mod routing;
mod scheduler_recovery;
mod semantic_boundary;
mod semantic_frontend;
mod semantic_json;
mod semantic_literal;
mod semantic_ssa;
mod spec;
/// Regenerate the offline HTML and SVG next to an existing bio2spec JSON report.
pub fn redraw_spec_report(
    path: &std::path::Path,
    input_label: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    spec::redraw(path, input_label)
}
pub mod ssa;
pub mod ssa_opt;
pub mod state_recovery;
mod storage_plan;
mod structural_sv;
pub mod timing;
pub mod truth_minimize;
pub mod verify_export;
pub mod width_infer;
mod word_updates;
pub mod xschem;
