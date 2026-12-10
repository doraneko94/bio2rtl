//! Reuse the same rule, location and sampling analyses for all requested reports and RTL.
use super::{
    Behavior, DefinitionSites, Structure,
    barriers::{Barriers, Fusion},
    proof::{Proof, Retime, liveout::Liveouts},
    schedule::ScheduleReports,
};
use crate::{
    edge_model::{DefinitionWrites, Write, frontend::Outputs, regions::Regions},
    lower::IrBlock,
};

#[derive(Default)]
pub(in crate::edge_model) struct Diagnostics<'a> {
    pub(in crate::edge_model) behavior: Option<Behavior<'a>>,
    barriers: Option<Barriers<'a>>,
    fusion: Option<Fusion<'a>>,
    selective: Option<Proof<'a>>,
    liveout: Option<Liveouts<'a>>,
    retime: Option<Retime<'a>>,
    pub(in crate::edge_model) schedules: ScheduleReports,
}
impl Structure {
    pub(in crate::edge_model) fn assignment_diagnostics<'a>(
        &'a self,
        files: &Outputs,
        writes: &'a [Write],
        definitions: Option<&DefinitionWrites>,
        regions: &'a Regions,
        blocks: &[IrBlock],
        schedule: Option<crate::edge_model::RecoveredEvents>,
    ) -> Result<Diagnostics<'a>, String> {
        let mut reports = Diagnostics::default();
        let need_sites = files.definition_site_report.is_some()
            || files.schedules_requested()
            || files.barriers_requested()
            || files.selective_hoist_report.is_some()
            || files.liveout_hoist_report.is_some();
        let need_enables = files.hardware_enable_report.is_some() && !files.event_local();
        let need_rules = need_sites
            || need_enables
            || files.behavior_report.is_some()
            || files.hardware_object_report.is_some();
        let behavior = need_rules.then(|| self.behavior(writes));
        let sites = if need_sites {
            Some(DefinitionSites::new(
                definitions.ok_or("missing original state definitions")?,
            ))
        } else {
            None
        };
        if let Some(history) = schedule {
            let assignments = behavior
                .as_ref()
                .zip(sites.as_ref())
                .filter(|_| files.schedules_requested());
            reports.schedules = ScheduleReports::recover(
                regions.reachable(),
                history,
                &self.gpio,
                writes,
                assignments,
                files,
            );
        }
        let Some(behavior) = behavior else {
            return Ok(reports);
        };
        if let (Some(path), Some(sites)) = (&files.definition_site_report, &sites) {
            behavior.write_definitions(sites, path)?;
        }
        if let Some(path) = &files.behavior_report {
            behavior.write(path)?;
        }
        if let Some(path) = &files.hardware_object_report {
            behavior.write_objects(self, regions.reach_size(), path)?;
        }
        let regions = regions.reachable();
        if let Some(sites) = sites {
            let hoists = (files.retime_requested()
                || files.selective_hoist_report.is_some()
                || files.liveout_hoist_report.is_some())
            .then(|| behavior.hoists(&sites, writes));
            if let Some(hoists) = &hoists
                && files.liveout_hoist_report.is_some()
            {
                reports.liveout = Some(hoists.liveout(regions));
            }
            if let Some(hoists) = &hoists
                && files.selective_hoist_report.is_some()
            {
                reports.selective = Some(hoists.original_proof(regions));
            }
            if files.barriers_requested() {
                let barriers = behavior.barriers(&sites, regions);
                if files.sample_barrier_fusion_report.is_some() || files.retime_requested() {
                    let fusion = barriers.fusion(regions, writes, blocks);
                    if let Some(hoists) = hoists
                        && files.retime_requested()
                    {
                        reports.retime = Some(hoists.retime(regions, &barriers, &fusion));
                    }
                    reports.fusion = Some(fusion);
                }
                reports.barriers = Some(barriers);
            }
        }
        reports.behavior = need_enables.then_some(behavior);
        Ok(reports)
    }
}
impl Diagnostics<'_> {
    pub(in crate::edge_model) fn assignments<'s>(
        &'s self,
        files: &Outputs,
        definitions: Option<&'s DefinitionWrites>,
    ) -> Result<crate::semantic_ssa::systemverilog::Assignments<'s>, String> {
        use crate::semantic_ssa::systemverilog::Assignments;
        if files.proven() {
            let proof = self.retime.as_ref().ok_or("missing retime proof")?;
            if !proof.proven() {
                return Err("proven-hw hoist proof failed".into());
            }
            return Ok(Assignments::Proven(&proof.plan));
        }
        if files.emit_definitions() {
            return Ok(Assignments::Definitions(
                definitions.ok_or("missing source definitions")?,
            ));
        }
        Ok(Assignments::Edges)
    }
    pub(in crate::edge_model) fn write(&self, files: &Outputs) -> Result<(), String> {
        if let (Some(r), Some(p)) = (&self.schedules.write_guards, &files.write_guard_report) {
            r.write(p)?;
        }
        if let (Some(r), Some(p)) = (&self.retime, &files.barrier_retime_report) {
            r.write(p)?;
        }
        if let (Some(r), Some(p)) = (&self.fusion, &files.sample_barrier_fusion_report) {
            r.write(p)?;
        }
        if let (Some(r), Some(p)) = (&self.barriers, &files.sample_barrier_report) {
            r.write(p)?;
        }
        if let (Some(r), Some(p)) = (&self.liveout, &files.liveout_hoist_report) {
            r.write(p)?;
        }
        if let (Some(r), Some(p)) = (&self.selective, &files.selective_hoist_report) {
            r.write(p)?;
        }
        if let (Some(r), Some(p)) = (&self.schedules.guard, &files.definition_guard_report) {
            r.write(p)?;
        }
        Ok(())
    }
}
