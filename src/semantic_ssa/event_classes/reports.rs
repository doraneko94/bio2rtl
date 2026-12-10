use super::{Classes, Report, Result};
use serde_json::json;
use std::{cmp::Reverse, fmt::Write};
fn notes(text: &mut String, lines: &[&str]) {
    writeln!(text, "\nNotes\n{}", "-".repeat(78)).unwrap();
    for n in lines {
        writeln!(text, "- {n}").unwrap();
    }
}
impl Classes<'_> {
    pub(in crate::semantic_ssa) fn finished(&self, kind: &str) -> Result<()> {
        if self.complete {
            Ok(())
        } else {
            Err(format!("{kind} path enumeration truncated"))
        }
    }
    pub(in crate::semantic_ssa) fn vectors(&self) -> Result<Report> {
        self.finished("event vector")?;
        const NOTES: [&str; 3] = [
            "One software polling iteration may satisfy more than one recovered physical event; individual event IDs are therefore not assumed mutually exclusive.",
            "The event vector is the simultaneous set of recovered event predicates true on one CPU path.",
            "A PHI predecessor is removable from hardware identity only when the complete event vector uniquely determines it.",
        ];
        let (mut nonempty, mut choices, mut unique) = (0, 0, 0);
        let mut details = String::new();
        let mut rows = Vec::new();
        let mut vectors: Vec<_> = self.vectors.iter().collect();
        vectors.sort_by_key(|(s, v)| (Reverse(v.paths), *s));
        for (signature, v) in vectors {
            let phi: Vec<_> = v
                .predecessors
                .iter()
                .filter(|(b, _)| self.phi.contains(b))
                .collect();
            let all = phi.iter().all(|(_, p)| p.len() == 1);
            writeln!(
                details,
                "{:4} paths  {}\n  all PHI predecessors unique: {}",
                v.paths,
                signature.join("+"),
                if all { "True" } else { "False" }
            )
            .unwrap();
            let mut preds = serde_json::Map::new();
            for (b, incoming) in phi {
                let key = format!("PHI_BB{b:03}");
                let values: Vec<_> = incoming.iter().collect();
                writeln!(details, "  {key}: {values:?}").unwrap();
                preds.insert(key, json!(values));
                choices += 1;
                unique += usize::from(values.len() == 1);
            }
            nonempty += v.paths;
            rows.push(json!({"events":signature,"paths":v.paths,"phi_predecessors":preds,"all_phi_predecessors_unique":all}));
        }
        let mut text = format!(
            "SIMULTANEOUS HARDWARE EVENT-VECTOR DIAGNOSTIC\n{}\nregion                         : {}\nCPU paths                      : {}\npaths with >=1 event           : {nonempty}\nunique event vectors           : {}\nPHI blocks                     : {}\nvector/PHI choices              : {choices}\nuniquely selected by vector    : {unique}\n\nVectors\n{}\n{details}",
            "=".repeat(78),
            self.region,
            self.paths,
            rows.len(),
            self.phi.len(),
            "-".repeat(78)
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"region":self.region,"cpu_paths":self.paths,"nonempty_event_paths":nonempty,"unique_event_vectors":rows.len(),"vectors":rows,"phi_blocks":self.phi.len(),"vector_phi_choices_total":choices,"vector_phi_choices_unique":unique,"notes":NOTES}),
        ))
    }
    pub(in crate::semantic_ssa) fn partition(&self) -> Result<Report> {
        self.finished("hardware-event partition")?;
        const NOTES: [&str; 3] = [
            "History-latch events and polling-phase edge completions are kept as distinct recovery mechanisms.",
            "PHEVT_FALL/RISE are inferred from wait-level software control, not from a previous-sample register.",
            "An empty event class is a polling iteration that observes no completed hardware event.",
        ];
        let mut classes: Vec<_> = self.classes.iter().collect();
        classes.sort_by_key(|(s, c)| (Reverse(c.paths), *s));
        let empty = self.classes.get(&Vec::new());
        let wait = empty.map_or(0, |c| c.paths);
        let n = classes.len() - usize::from(empty.is_some());
        let events = self.paths - wait;
        let mut text = format!(
            "HARDWARE EVENT PARTITION\n{}\nCPU paths       : {}\nclassified paths: {events}\nwait-only paths : {wait}\nevent classes   : {n}\n\n",
            "=".repeat(78),
            self.paths
        );
        let mut rows = Vec::new();
        for (sig, c) in classes {
            let name = if sig.is_empty() {
                "WAIT_ONLY".into()
            } else {
                sig.join("+")
            };
            writeln!(text, "{name}: {} paths", c.paths).unwrap();
            rows.push(json!({"events":sig,"paths":c.paths,"example":c.first}));
        }
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"cpu_paths":self.paths,"classified_paths":events,"wait_only_paths":wait,"event_classes":n,"rows":rows,"notes":NOTES}),
        ))
    }
    fn changed(&self, text: &mut String) {
        let mut changes: Vec<_> = self.waits.changes.iter().collect();
        changes.sort_by_key(|(_, n)| Reverse(**n));
        for (r, n) in changes {
            writeln!(text, "{r}: {n}").unwrap();
        }
    }
    pub(in crate::semantic_ssa) fn epsilon(&self) -> Result<Report> {
        self.finished("epsilon")?;
        const NOTES: [&str; 2] = [
            "Epsilon transitions are SAMPLE_BB006 paths that consume neither a trusted history-edge event nor a recovered polling-phase edge completion.",
            "Identity epsilon paths are pure waits at the physical-state level; progress epsilon paths are CPU continuation steps that must be composed into an event macro-transition.",
        ];
        let w = &self.waits;
        let p = w.paths - w.holds;
        let mut outcomes: Vec<_> = w.signatures.iter().collect();
        outcomes.sort_by_key(|(_, n)| Reverse(**n));
        let rows: Vec<_> = outcomes
            .into_iter()
            .take(12)
            .map(|(k, n)| json!({"paths":n,"outcome":k}))
            .collect();
        let mut text = format!(
            "EPSILON TRANSITION DIAGNOSTIC\n{}\nepsilon paths            : {}\nunique physical outcomes : {}\nidentity physical paths  : {}\nprogress paths           : {p}\n\nChanged families\n{}\n",
            "=".repeat(78),
            w.paths,
            w.signatures.len(),
            w.holds,
            "-".repeat(78)
        );
        self.changed(&mut text);
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"epsilon_paths":w.paths,"unique_physical_outcomes":w.signatures.len(),"identity_physical_paths":w.holds,"progress_paths":p,"changed_family_counts":w.changes,"outcome_multiplicity":rows,"notes":NOTES}),
        ))
    }
    pub(in crate::semantic_ssa) fn waits(&self) -> Result<Report> {
        self.finished("wait-poll")?;
        const NOTES: [&str; 2] = [
            "A removable wait-only path changes no persistent physical state and performs no GPIO output effect.",
            "Semantic polling-phase bookkeeping is intentionally excluded: it is replaced by the recovered hardware edge event itself.",
        ];
        let w = &self.waits;
        let all = w.removable == w.paths;
        let mut text = format!(
            "WAIT-ONLY POLLING ELIMINATION PROOF\n{}\nwait paths              : {}\nphysical-state HOLD paths: {}\nGPIO-effect-free paths  : {}\nremovable paths         : {}\nall removable           : {}\n\nChanged physical families\n{}\n",
            "=".repeat(78),
            w.paths,
            w.holds,
            w.effect_free,
            w.removable,
            if all { "True" } else { "False" },
            "-".repeat(78)
        );
        self.changed(&mut text);
        writeln!(text, "\nGPIO effect kinds\n{}", "-".repeat(78)).unwrap();
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"wait_paths":w.paths,"physical_hold_paths":w.holds,"gpio_effect_free_paths":w.effect_free,"removable_paths":w.removable,"all_wait_paths_removable":all,"changed_family_counts":w.changes,"gpio_effect_kind_counts":{},"notes":NOTES}),
        ))
    }
}
