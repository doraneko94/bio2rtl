//! Recover the identity of repeated residual branch conditions across assignment sites.
mod event;
mod expressions;
mod vector;
pub(crate) use vector::GuardSite;
#[cfg(test)]
mod tests;
use super::{Map, Model, Report, Set};
use serde_json::json;
use std::{cmp::Reverse, fmt::Write};

pub(crate) type Uses<'a> = Map<&'a str, usize>;
impl Model {
    pub(crate) fn hardware_predicates(&self, uses: &Uses) -> Report {
        const NOTES: [&str; 3] = [
            "Predicate identity is derived from semantic expression structure, not basic-block identity.",
            "BB numbers remain only in GPIO sample provenance and PHI predecessor provenance; they are not predicate identities.",
            "This is a diagnostic frontier: PHI/semantic-state atoms still need hardware-state recovery before CFG-free RTL lowering.",
        ];
        let mut requests = Map::new();
        let mut missing = 0;
        for (&literal, &count) in uses {
            let (_, payload) = literal.split_once(':').unwrap_or(("", literal));
            let b = payload
                .get(2..5)
                .and_then(|s| s.trim().parse::<usize>().ok());
            if let Some(b) = b.filter(|b| self.branch_conditions.contains_key(b)) {
                let truth = if literal.contains(":NOT_EQ(") {
                    false
                } else if literal.contains(":EQ(") {
                    true
                } else if literal.contains(":NOT_NE(") {
                    false
                } else if literal.contains(":NE(") {
                    true
                } else {
                    !literal.contains(":NOT_")
                };
                *requests.entry((b, truth)).or_default() += count;
            } else {
                missing += count;
            }
        }
        let mut keys = Map::new();
        for (b, k) in expressions::conditions(self, &requests, None) {
            let entry = keys.entry(k.text).or_insert((0, k.atoms));
            entry.0 += requests[&b];
        }
        let mut atoms = expressions::Atoms::default();
        let mut rows = Vec::new();
        let mut detail = String::new();
        let mut keys: Vec<_> = keys.into_iter().collect();
        keys.sort_by(|(a, (n, _)), (b, (m, _))| (Reverse(n), a).cmp(&(Reverse(m), b)));
        for (key, (count, stats)) in keys {
            atoms += stats;
            writeln!(detail, "{count:3}x {key}").unwrap();
            rows.push(json!({"uses":count,"predicate":key}));
        }
        let total: usize = uses.values().sum();
        let mut text = format!(
            "HARDWARE PREDICATE NORMALIZATION\n{}\nresidual literal uses       : {total}\nunique hardware predicates : {}\nunresolved BB literals      : {missing}\nphysical-state atoms        : {}\nsemantic-state atoms        : {}\nGPIO atoms                  : {}\n\nPredicates\n{}\n{detail}",
            "=".repeat(78),
            rows.len(),
            atoms.physical,
            atoms.semantic,
            atoms.gpio,
            "-".repeat(78)
        );
        notes(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"residual_literal_uses":total,"unique_hardware_predicates":rows.len(),"bb_named_literals":missing,"semantic_state_atoms":atoms.semantic,"physical_state_atoms":atoms.physical,"gpio_atoms":atoms.gpio,"predicates":rows,"notes":NOTES}),
        )
    }
}
fn notes(text: &mut String, entries: &[&str]) {
    writeln!(text, "\nNotes\n{}", "-".repeat(78)).unwrap();
    for n in entries {
        writeln!(text, "- {n}").unwrap();
    }
}
