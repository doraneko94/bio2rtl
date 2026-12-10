use super::{Fused, Result};
use crate::semantic_ssa::Report;
use serde_json::json;
use std::fmt::Write;
fn yes(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}
fn notes(text: &mut String, notes: &[&str]) {
    writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
    for note in notes {
        writeln!(text, "- {note}").unwrap();
    }
}
impl Fused<'_> {
    pub(crate) fn hardware_report(&self) -> Result<Report> {
        const NOTES: [&str; 5] = [
            "Each transition starts at a recovered canonical physical event, not at GPIO_READ.",
            "Proven transparent input-sample barriers are symbolically fused before the transition outcome is measured.",
            "Persistent-state expressions are composed across the fused barrier by substituting the incoming event result into the following region.",
            "The resulting transition identity contains no reach/edge signal names; CPU path identity is used only during proof enumeration.",
            "A full CFG-free RTL backend still requires residual path predicates to be rewritten as hardware-state/input predicates before outcome selection can be emitted.",
        ];
        let rows = self.hardware.as_ref().map_err(Clone::clone)?;
        let mut details = String::new();
        let mut data = Vec::new();
        let (mut software, mut fused, mut unique) = (0, 0, 0);
        let all = rows.iter().all(|r| r.counts.returns);
        for r in rows {
            let c = &r.counts;
            software += c.software;
            fused += c.fused;
            unique += c.unique;
            let samples = r
                .transparent
                .iter()
                .map(|b| format!("BB{b:03}"))
                .collect::<Vec<_>>()
                .join(", ");
            let ends = c
                .final_samples
                .iter()
                .map(|(b, n)| {
                    format!(
                        "{}={n}",
                        b.map_or_else(|| "NONE".into(), |b| format!("BB{b:03}"))
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(details,"{}\n  software event paths       : {}\n  fused execution paths      : {}\n  unique physical outcomes   : {}\n  path collapse              : {:.2}%\n  transparent samples fused  : {}\n  final samples               : {ends}\n  reaches event wait state   : {}\n",r.event,c.software,c.fused,c.unique,c.collapse(),if samples.is_empty(){"-"}else{&samples},yes(c.returns)).unwrap();
            data.push(json!({"event_id":r.event,"software_event_paths":c.software,"fused_execution_paths":c.fused,"unique_physical_outcomes":c.unique,"path_collapse_pct":c.collapse(),"transparent_samples_crossed":r.transparent,"final_sample_counts":c.final_samples.iter().collect::<Vec<_>>(),"reaches_event_wait_state":c.returns}));
        }
        let mut text = format!(
            "HARDWARE-EVENT MACRO TRANSITION / FUSED SOFTWARE-TIME DIAGNOSTIC\n{}\nsoftware event paths          : {software}\nfused execution paths         : {fused}\nunique physical outcomes      : {unique}\nall return to event wait state: {}\n\n{details}",
            "=".repeat(78),
            yes(all)
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"rows":data,"total_software_event_paths":software,"total_fused_execution_paths":fused,"total_unique_physical_outcomes":unique,"all_transitions_reach_event_wait_state":all,"notes":NOTES}),
        ))
    }
    pub(crate) fn vector_report(&self) -> Result<Report> {
        const NOTES: [&str; 3] = [
            "Transition identity is the complete simultaneous event vector, not an individual event.",
            "Transparent GPIO_READ barriers are fused before outcomes are compared.",
            "Outcome identity contains persistent-state expressions only; CFG path identity is absent.",
        ];
        let rows = self.vectors.as_ref().map_err(Clone::clone)?;
        let mut details = String::new();
        let mut data = Vec::new();
        let (mut software, mut fused, mut unique) = (0, 0, 0);
        let all = rows.iter().all(|r| r.counts.returns);
        for r in rows {
            let c = &r.counts;
            software += c.software;
            fused += c.fused;
            unique += c.unique;
            writeln!(details,"{}\n  software paths : {}\n  fused paths    : {}\n  outcomes       : {}\n  collapse       : {:.2}%\n  returns to wait: {}\n",r.events.join("+"),c.software,c.fused,c.unique,c.collapse(),yes(c.returns)).unwrap();
            let pct = if c.fused == 0 {
                json!(0)
            } else {
                json!(c.collapse())
            };
            data.push(json!({"events":r.events,"software_paths":c.software,"fused_paths":c.fused,"unique_physical_outcomes":c.unique,"collapse_pct":pct,"returns_to_wait":c.returns}));
        }
        let mut text = format!(
            "EVENT-VECTOR HARDWARE TRANSITION COLLAPSE\n{}\nCPU paths              : {software}\nfused paths            : {fused}\nevent vectors           : {}\ntotal vector outcomes   : {unique}\nall return to event wait: {}\n\nVectors\n{}\n{details}",
            "=".repeat(78),
            rows.len(),
            yes(all),
            "-".repeat(78)
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"cpu_paths":software,"fused_paths":fused,"event_vectors":rows.len(),"total_vector_outcomes":unique,"rows":data,"all_return_to_wait":all,"notes":NOTES}),
        ))
    }
}
