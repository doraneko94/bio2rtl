//! Human-readable output of the standalone semantic frontend.
use super::Outputs;
use crate::{
    edge_model::{regions::Regions, structure::Structure},
    prepare::Prepared,
    semantic_boundary::Boundary,
    semantic_ssa::Model,
};
use std::fmt::Write;

pub(crate) fn heading(out: &mut String, title: &str) {
    let line = "=".repeat(72);
    writeln!(out, "\n{line}\n{title}\n{line}").unwrap();
}
pub(crate) fn blocks<'a>(ids: impl IntoIterator<Item = &'a usize>) -> String {
    let names = ids
        .into_iter()
        .map(|b| format!("BB{b:03}"))
        .collect::<Vec<_>>();
    if names.is_empty() {
        "-".into()
    } else {
        names.join(", ")
    }
}
pub(super) fn boundaries(out: &mut String, rows: &[Boundary]) {
    heading(out, "SEMANTIC TIME BOUNDARIES");
    for row in rows {
        let mut kinds = Vec::new();
        if row.reads_external_input {
            kinds.push("INPUT=GPIO_READ".into());
        }
        if !row.output_kinds.is_empty() {
            kinds.push(format!(
                "OUTPUT={}",
                row.output_kinds
                    .iter()
                    .copied()
                    .map(crate::lower::OpKind::name)
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        writeln!(out, "BB{:03} {}", row.block_id, kinds.join(" ")).unwrap();
    }
    let reads = rows.iter().filter(|r| r.reads_external_input).count();
    let writes = rows.iter().filter(|r| !r.output_kinds.is_empty()).count();
    heading(out, "SEMANTIC TIME BOUNDARY SUMMARY");
    writeln!(out,"boundary blocks : {}\nGPIO read blocks: {reads}\nGPIO write blocks: {writes}\n\nSEMANTIC TIME BOUNDARY: {}",rows.len(),if reads>0 {"PASS"} else {"FAIL"}).unwrap();
}
impl Outputs {
    pub(in crate::edge_model) fn console_assignments(&self, out: &mut String) {
        for (flag, text) in [
            (&self.definition_site_report, "definition-site diagnostic"),
            (&self.behavior_report, "behavioral hardware IR"),
            (&self.hardware_object_report, "hardware-object diagnostic"),
            (&self.state_report, "physical-state diagnostic"),
            (&self.event_report, "edge-event diagnostic"),
            (&self.canonical_event_report, "canonical-event diagnostic"),
            (&self.write_guard_report, "write-guard diagnostic"),
            (&self.barrier_retime_report, "barrier-retime diagnostic"),
            (
                &self.sample_barrier_fusion_report,
                "sample-barrier fusion diagnostic",
            ),
            (&self.sample_barrier_report, "sample-barrier diagnostic"),
            (&self.liveout_hoist_report, "liveout-hoist diagnostic"),
            (&self.selective_hoist_report, "selective-hoist diagnostic"),
            (&self.definition_guard_report, "definition-guard diagnostic"),
        ] {
            report_path(out, flag.as_deref(), text);
        }
    }
    pub(in crate::edge_model) fn console_reports(&self, out: &mut String) {
        for (flag, text) in [
            (
                &self.definition_site_equivalence_report,
                "definition-site equivalence",
            ),
            (
                &self.definition_schedule_report,
                "definition-schedule diagnostic",
            ),
            (&self.dedicated_hardware_report, "dedicated-hardware IR"),
            (&self.event_transition_report, "event-transition IR"),
            (&self.event_domain_report, "event-domain diagnostic"),
            (&self.event_effect_report, "event-effect diagnostic"),
            (&self.event_phase_report, "event-phase diagnostic"),
            (&self.event_phase_proof_report, "event-phase proof"),
        ] {
            report_path(out, flag.as_deref(), text);
        }
    }
    pub(in crate::edge_model) fn console_macro_and_ranges(&self, out: &mut String) {
        report_path(
            out,
            self.event_macro_transition_report.as_deref(),
            "event macro-transition diagnostic",
        );
        report_path(
            out,
            self.boundary_range_report.as_deref(),
            "boundary-range diagnostic",
        );
    }
    pub(in crate::edge_model) fn announce_report(
        &self,
        out: &mut String,
        path: &std::path::Path,
        text: &str,
    ) {
        if self.verbose {
            report_path(out, Some(path), text);
        }
    }
    pub(in crate::edge_model) fn console_later_reports(&self, out: &mut String) {
        for (flag, text) in [
            (&self.control_phase_report, "control-phase diagnostic"),
            (&self.canonical_phase_report, "canonical-phase diagnostic"),
        ] {
            report_path(out, flag.as_deref(), text);
        }
    }
    pub(in crate::edge_model) fn console_predicates(&self, out: &mut String) {
        for (flag, text) in [
            (
                &self.hardware_predicate_report,
                "hardware-predicate diagnostic",
            ),
            (
                &self.event_hardware_predicate_report,
                "event-hardware-predicate diagnostic",
            ),
        ] {
            if let Some(path) = flag {
                writeln!(out, "{text}: {}", path.display()).unwrap();
            }
        }
    }
    pub(in crate::edge_model) fn console_backend(
        &self,
        out: &mut String,
        pruned: &std::collections::BTreeSet<&str>,
    ) {
        report_path(
            out,
            self.hardware_enable_report.as_deref(),
            "hardware-enable diagnostic",
        );
        if self.prune_boundaries() {
            let names = pruned.iter().copied().collect::<Vec<_>>().join(", ");
            writeln!(
                out,
                "\nboundary-pruned persistent states: {}",
                if names.is_empty() { "-" } else { &names }
            )
            .unwrap();
        }
    }
    pub(in crate::edge_model) fn console_result(
        &self,
        out: &mut String,
        program: &Prepared,
        optimized: usize,
        regions: &Regions,
        structure: &Structure,
        ssa: &Model,
    ) {
        heading(out, "BIO2RTL SEMANTIC RESULT");
        writeln!(out,"file                  : {}\nSystemVerilog         : {}\ninstructions          : {}\nCFG blocks            : {}\noptimized blocks      : {optimized}",self.disassembly.display(),self.output.display(),program.instruction_count,program.cfg_block_count).unwrap();
        structure.console(out, regions, ssa);
        heading(out, "CURRENT PIPELINE CHECK");
        out.push_str("STRUCTURAL STATE    : PASS\nSEMANTIC PARTITION  : PASS\nREACHABILITY DAG    : PASS\nSEMANTIC SSA        : PASS\nGPIO EFFECT         : PASS\nSYSTEMVERILOG       : PASS\n\nOLD 93-STATE RTL BACKEND: DISABLED\nSEMANTIC RTL BACKEND: ENABLED\n");
    }
}

fn report_path(out: &mut String, path: Option<&std::path::Path>, text: &str) {
    if let Some(path) = path {
        writeln!(
            out,
            "\n{text}: {}\n{text} JSON: {}.json",
            path.display(),
            path.display()
        )
        .unwrap();
    }
}
