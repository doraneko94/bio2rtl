//! Normalize a guard only for event combinations that can reach its assignment.
use super::{
    Map, Model, Report, Set,
    event::{Literal, decode},
    expressions, notes,
};
use crate::{
    event_relation::quoted_name,
    semantic_literal::tuple,
    semantic_ssa::{Result, event_classes::Classes},
};
use serde_json::json;
use std::{cmp::Reverse, fmt::Write};

pub(crate) struct GuardSite {
    pub(crate) register: String,
    pub(crate) expression: String,
    pub(crate) block: usize,
    pub(crate) events: Vec<String>,
    pub(crate) literals: Vec<String>,
}
impl Classes<'_> {
    pub(in crate::semantic_ssa) fn predicates(
        &self,
        model: &Model,
        sites: &[GuardSite],
    ) -> Result<Report> {
        self.finished("event-vector predicate")?;
        const NOTES: [&str; 3] = [
            "Predicates are conditioned on the complete simultaneous hardware-event vector, not on one event in isolation.",
            "This resolves event-local PHIs whose predecessor depends on another event occurring in the same polling iteration.",
            "No CFG edge/reach identity is part of a normalized predicate.",
        ];
        let mut rows = Vec::new();
        let mut covered = 0;
        let mut uses = 0;
        for (sig, group) in &self.vectors {
            let mut sites_seen = Set::new();
            let mut literals = Map::new();
            for site in sites {
                if group.blocks.contains(&site.block)
                    && site
                        .events
                        .iter()
                        .all(|n| sig.binary_search(&n.as_str()).is_ok())
                {
                    sites_seen.insert((&site.register, &site.expression, site.block));
                    for text in &site.literals {
                        *literals.entry(text.as_str()).or_insert(0) += 1;
                    }
                }
            }
            covered += sites_seen.len();
            let mut requests = Map::new();
            let mut counts: Map<_, usize> = Map::new();
            for (literal, n) in literals {
                uses += n;
                match decode(model, literal, "UNRESOLVED_TEXT") {
                    Literal::Key(k) => *counts.entry(k).or_default() += n,
                    Literal::Branch(b, truth) => *requests.entry((b, truth)).or_default() += n,
                }
            }
            let incoming = group
                .predecessors
                .iter()
                .filter(|(_, choices)| choices.len() == 1)
                .map(|(&b, choices)| (b, *choices.first().unwrap()))
                .collect();
            for (condition, key) in
                expressions::conditions(model, &requests, Some((&incoming, "UNRESOLVED_VALUE_MUX")))
            {
                *counts.entry(key.text).or_default() += requests[&condition];
            }
            let spelling = tuple(sig.iter().map(|s| quoted_name(s)).collect());
            for (key, n) in counts {
                let order = format!("({spelling}, {key})");
                rows.push((n, order, sig, key));
            }
        }
        rows.sort_by(|(a, x, ..), (b, y, ..)| (Reverse(*a), x).cmp(&(Reverse(*b), y)));
        let (mut bb, mut phi, mut sem) = (0, 0, 0);
        let mut details = String::new();
        let mut data = Vec::new();
        for (n, _, sig, key) in rows {
            bb += usize::from(key.contains("BB"));
            phi += usize::from(key.contains("UNRESOLVED_VALUE_MUX") || key.contains("PHI"));
            sem += usize::from(key.contains("HW_STATE"));
            writeln!(details, "{n:3}x {} {key}", sig.join("+")).unwrap();
            data.push(json!({"uses":n,"event_vector":sig,"predicate":key}));
        }
        let groups = self.vectors.len();
        let unique = data.len();
        let mut text = format!(
            "EVENT-VECTOR CONDITIONED HARDWARE PREDICATES\n{}\nevent vectors                  : {groups}\ncovered definition/vector sites: {covered}\npredicate uses                 : {uses}\nunique predicates              : {unique}\npredicates with BB identity    : {bb}\npredicates with PHI identity   : {phi}\npredicates with HW sem state   : {sem}\n\nPredicates\n{}\n{details}",
            "=".repeat(78),
            "-".repeat(78)
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"event_vectors":groups,"covered_definition_sites":covered,"predicate_uses":uses,"unique_predicates":unique,"predicates_with_bb_identity":bb,"predicates_with_phi_identity":phi,"predicates_with_semantic_state":sem,"rows":data,"notes":NOTES}),
        ))
    }
}
