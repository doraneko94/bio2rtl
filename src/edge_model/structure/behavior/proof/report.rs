use super::{Proof, Retime};
use crate::semantic_ssa::Report;
use serde_json::json;
use std::{fmt::Write, path::Path};

pub(super) fn notes(text: &mut String, rows: &[&str]) {
    writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
    for row in rows {
        writeln!(text, "- {row}").unwrap();
    }
}
pub(super) fn status(pass: bool) -> &'static str {
    if pass { "PASS" } else { "FAIL" }
}
impl Proof<'_> {
    pub(in crate::edge_model) fn write(&self, path: &Path) -> Result<(), String> {
        let mut text = format!(
            "SELECTIVE DEFINITION HOIST EQUIVALENCE\n{}\ntested candidates       : {}\nequivalent candidates   : {}\nremovable edge writes   : {}\njoint equivalence        : {}\njoint paths checked      : {}\njoint mismatches         : {}\n\n",
            "=".repeat(78),
            self.tested_candidates,
            self.equivalent_candidates,
            self.removable_edge_writes,
            status(self.jointly_equivalent),
            self.joint_paths_checked,
            self.joint_mismatches
        );
        for c in &self.candidates {
            writeln!(text,"{}: {}\n  definition      : BB{:03}\n  edge occurrences: {}\n  equivalence     : {} ({}/{} mismatches)\n  removable writes: {}",c.register,c.operation_kind,c.definition_block,c.edge_occurrences,status(c.equivalent),c.mismatches,c.paths_checked,c.removable_edge_writes).unwrap();
            for sample in c.mismatch_samples.iter().take(8) {
                writeln!(text, "    mismatch: {sample}").unwrap();
            }
            text.push('\n');
        }
        notes(&mut text, &self.notes);
        Report::from_parts(text, json!(self)).write(path)
    }
}
impl Retime<'_> {
    pub(in crate::edge_model) fn proven(&self) -> bool {
        self.post_retime_hoist.jointly_equivalent
    }
    pub(in crate::edge_model) fn write(&self, path: &Path) -> Result<(), String> {
        let mut text = format!(
            "PURE-BARRIER RETIME -> OPERATION HOIST DIAGNOSTIC\n{}\nretimed write occurrences: {}\n\n",
            "=".repeat(78),
            self.retimed_count
        );
        for w in &self.retimed_writes {
            writeln!(
                text,
                "{}: {} {:?} -> {:?}",
                w.register, w.operation_kind, w.old_edge, w.new_edges
            )
            .unwrap();
        }
        let h = &self.post_retime_hoist;
        writeln!(text,"\npost-retime hoist candidates : {}\npost-retime equivalent        : {}\npost-retime removable writes  : {}\npost-retime joint equivalence : {}\n",h.tested_candidates,h.equivalent_candidates,h.removable_edge_writes,status(h.jointly_equivalent)).unwrap();
        for c in &h.candidates {
            writeln!(
                text,
                "{}: {} equiv={} occ={} removable={} mismatches={}",
                c.register,
                c.operation_kind,
                if c.equivalent { "True" } else { "False" },
                c.edge_occurrences,
                c.removable_edge_writes,
                c.mismatches
            )
            .unwrap();
        }
        text.push('\n');
        notes(&mut text, &self.notes);
        Report::from_parts(text, json!(self)).write(path)
    }
}
