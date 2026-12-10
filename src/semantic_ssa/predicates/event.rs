use super::{Map, Model, Report, Reverse, Set, Uses, Write, expressions, notes};
use crate::{
    edge_model::regions::ReachRegion, event_relation::quoted_name,
    semantic_ssa::events::CanonicalEvent,
};
use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;

static STATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"STATE\(([^)]+)\)=([01])$").unwrap());
static GPIO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"GPIO@BB\d+\[(\d+)\]=([01])$").unwrap());
static BRANCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"BB(\d{3})").unwrap());

fn direct(text: &str) -> Option<String> {
    if let Some(c) = STATE.captures(text) {
        return Some(format!(
            "('EQ', ('STATE', {}), ('CONST', {}))",
            quoted_name(&c[1]),
            &c[2]
        ));
    }
    let c = GPIO.captures(text)?;
    let bit = c[1].parse::<num_bigint::BigUint>().ok()?;
    Some(format!("('EQ', ('GPIO_BIT', {bit}), ('CONST', {}))", &c[2]))
}

pub(super) enum Literal {
    Key(String),
    Branch(usize, bool),
}
pub(super) fn decode(model: &Model, literal: &str, missing_branch: &str) -> Literal {
    let text = literal.split_once(':').map_or(literal, |(_, s)| s);
    if let Some(k) = direct(text) {
        return Literal::Key(k);
    }
    let tag = if let Some(c) = BRANCH.captures(text) {
        let block = c[1].parse().unwrap();
        if model.branch_conditions.contains_key(&block) {
            return Literal::Branch(block, !text.contains(":NOT_"));
        }
        missing_branch
    } else {
        "UNRESOLVED_TEXT"
    };
    Literal::Key(format!("('{tag}', {})", quoted_name(text)))
}
fn predecessors<'a>(
    events: &'a [CanonicalEvent],
    regions: &[ReachRegion],
    needed: &Set<&str>,
) -> Map<&'a str, Map<usize, usize>> {
    let mut result = Map::new();
    for region in regions {
        let local: Vec<_> = events
            .iter()
            .filter(|e| e.region == region.name && needed.contains(e.event_id.as_str()))
            .collect();
        if local.is_empty() {
            continue;
        }
        let mut index: Map<_, Vec<_>> = Map::new();
        for edge in &region.edges {
            for e in &local {
                if e.detector_blocks.contains(&edge.source)
                    && e.success_targets.contains(&edge.target)
                {
                    index
                        .entry((edge.source, edge.target))
                        .or_default()
                        .push(e.event_id.as_str());
                }
            }
        }
        let mut choices: Map<_, Map<usize, Option<usize>>> = Map::new();
        let complete = region.visit_paths(200_000, |_, edges| {
            let active: Set<_> = edges
                .iter()
                .filter_map(|e| index.get(&(e.source, e.target)))
                .flatten()
                .copied()
                .collect();
            for id in active {
                let selected = choices.entry(id).or_default();
                for e in edges {
                    selected
                        .entry(e.target)
                        .and_modify(|p| {
                            if *p != Some(e.source) {
                                *p = None
                            }
                        })
                        .or_insert(Some(e.source));
                }
            }
        });
        if complete {
            for (id, which) in choices {
                result.insert(
                    id,
                    which
                        .into_iter()
                        .filter_map(|(b, p)| Some((b, p?)))
                        .collect(),
                );
            }
        }
    }
    result
}
impl Model {
    pub(crate) fn event_hardware_predicates(
        &self,
        uses: &Map<&str, Uses>,
        events: &[CanonicalEvent],
        regions: &[ReachRegion],
    ) -> Report {
        const NOTES: [&str; 5] = [
            "Predicate identity is conditioned on a recovered physical event, not on a CFG edge.",
            "GPIO_READ block provenance is erased; steady-state GPIO observations become current external input predicates.",
            "A PHI is replaced by one incoming value only when every CPU path for that event proves the same predecessor.",
            "CFG predecessor numbers are never retained in EVENT_PHI fallback identities.",
            "HW_STATE denotes a recovered persistent semantic value that still requires hardware-state interpretation before RTL lowering.",
        ];
        let mut counts: Map<_, usize> = Map::new();
        let mut pending: Map<_, Map<_, usize>> = Map::new();
        let mut raw = Set::new();
        let mut total = 0;
        for (&id, spellings) in uses {
            for (&literal, &n) in spellings {
                raw.insert(literal);
                total += n;
                match decode(self, literal, "UNRESOLVED_BRANCH") {
                    Literal::Key(value) => *counts.entry((id, value)).or_default() += n,
                    Literal::Branch(b, t) => {
                        *pending.entry(id).or_default().entry((b, t)).or_default() += n
                    }
                }
            }
        }
        let preds = predecessors(events, regions, &pending.keys().copied().collect());
        let empty = Map::new();
        let (mut resolved, mut unresolved) = (0, 0);
        for (id, requests) in pending {
            for (cond, k) in expressions::conditions(
                self,
                &requests,
                Some((preds.get(id).unwrap_or(&empty), "EVENT_PHI")),
            ) {
                let n = requests[&cond];
                resolved += n * k.atoms.resolved;
                unresolved += n * k.atoms.ambiguous;
                *counts.entry((id, k.text)).or_default() += n;
            }
        }
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts
            .sort_by_cached_key(|((e, k), n)| (Reverse(*n), format!("({}, {k})", quoted_name(e))));
        let (mut bb, mut phi, mut sem) = (0usize, 0usize, 0usize);
        let mut rows = Vec::new();
        let mut details = String::new();
        for ((e, k), n) in counts {
            bb += usize::from(k.contains("BB"));
            phi += usize::from(k.contains("PHI"));
            sem += usize::from(k.contains("HW_STATE"));
            writeln!(details, "{n:3}x {e} {k}").unwrap();
            rows.push(json!({"uses":n,"event":e,"predicate":k}));
        }
        let mut text = format!(
            "EVENT-CONDITIONED HARDWARE PREDICATE NORMALIZATION\n{}\nresidual literal uses              : {total}\nunique raw literal spellings       : {}\nunique event-conditioned predicates: {}\npredicates retaining BB identity   : {bb}\npredicates retaining PHI identity  : {phi}\npredicates using HW semantic state : {sem}\nPHI selections proven by event     : {resolved}\nPHI selections still ambiguous     : {unresolved}\n\nPredicates\n{}\n{details}",
            "=".repeat(78),
            raw.len(),
            rows.len(),
            "-".repeat(78)
        );
        notes(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"residual_literal_uses":total,"unique_raw_literals":raw.len(),"unique_event_conditioned_predicates":rows.len(),"predicates_with_bb_identity":bb,"predicates_with_phi_identity":phi,"predicates_with_semantic_state":sem,"phi_inputs_resolved_by_event":resolved,"phi_inputs_unresolved":unresolved,"rows":rows,"notes":NOTES}),
        )
    }
}
