//! Match the edges on which each register operation occurs to a common physical event.
#[cfg(test)]
mod tests;
use super::{
    Behavior, DefinitionSites, Map, Report, Set, common_event, locations::Edges, transitions::names,
};
use crate::semantic_ssa::events::CanonicalEvent;
use serde_json::{Number, json};
use std::fmt::Write;

pub(super) fn report(
    behavior: &Behavior,
    defs: &DefinitionSites,
    events: &[CanonicalEvent],
    edges: &Edges,
) -> Report {
    let by_edge: Map<_, _> = edges
        .iter()
        .map(|((_, edge), facts)| (edge, facts))
        .collect();
    let event_info: Map<_, _> = events.iter().map(|e| (e.event_id.as_str(), e)).collect();
    let mut rows = Vec::new();
    let (mut scheduled, mut mixed, mut absent, mut occurrences, mut sites, mut removed) =
        (0, 0, 0, 0, 0, 0);
    let mut details = String::new();
    let empty = Set::new();
    for (&register, rules) in &behavior.rules {
        for rule in rules {
            let mut signatures = Set::new();
            let mut local = Vec::new();
            for edge in &rule.edges {
                if let Some(f) = by_edge.get(edge) {
                    local.push(&f.events);
                    let mut sig = f.residual.clone();
                    sig.sort_unstable();
                    signatures.insert(sig);
                } else {
                    local.push(&empty);
                    signatures.insert(vec!["<missing-write-guard>"]);
                }
            }
            let event = common_event(local.iter().copied()).map(|id| event_info[id]);
            let blocks = defs.for_expression(register, rule.expression);
            let n = rule.edges.len();
            let mut notes = Vec::new();
            let kind = if let Some(e) = event {
                scheduled += 1;
                occurrences += n;
                sites += blocks.len();
                if blocks.is_empty() {
                    notes.push(
                        "event schedule recovered, but original definition site was not recovered",
                    );
                } else {
                    removed += n.saturating_sub(blocks.len());
                }
                notes.push(if signatures.len()==1{"all CFG occurrences share one canonical event and one residual guard signature"}else{"all CFG occurrences share one canonical event; residual control guards still differ"});
                let bb = crate::edge_model::frontend::console::blocks(blocks.iter());
                writeln!(details,"{register}: {}\n  CFG occurrences : {n}\n  definition BBs  : {bb}\n  schedule        : {} GPIO[{}] {}\n  qualifiers      : {}\n  residual forms  : {}\n  expression      : {}",rule.kind(),e.event_id,e.gpio_bit,e.edge,names(e.qualifiers.iter().map(String::as_str)),signatures.len(),rule.key).unwrap();
                for terms in signatures.iter().take(8) {
                    let sig = terms.join(" && ");
                    writeln!(
                        details,
                        "    guard: {}",
                        if sig.is_empty() { "<event only>" } else { &sig }
                    )
                    .unwrap();
                }
                if signatures.len() > 8 {
                    writeln!(details, "    ... {} more", signatures.len() - 8).unwrap();
                }
                details.push('\n');
                "EVENT_SCHEDULED"
            } else if local.iter().any(|s| !s.is_empty()) {
                mixed += 1;
                "MIXED_EVENT"
            } else {
                absent += 1;
                "NO_EVENT"
            };
            let bit = event.map(|e| e.gpio_bit.to_string().parse::<Number>().expect("GPIO bit"));
            rows.push(json!({"register":register,"operation_kind":rule.kind(),"expression_key":rule.key,"occurrence_count":n,"definition_blocks":blocks,"canonical_event":event.map(|e|&e.event_id),"event_gpio_bit":bit,"event_edge":event.map(|e|e.edge),"event_qualifiers":event.map_or(&[][..],|e|e.qualifiers.as_slice()),"residual_guard_signatures":signatures,"schedule_kind":kind,"notes":notes}));
        }
    }
    let count = rows.len();
    let text = format!(
        "DEDICATED HARDWARE IR / EVENT SCHEDULING DIAGNOSTIC\n{}\nbehavioral hardware rules          : {count}\nevent-scheduled rules              : {scheduled}\nevent-scheduled CFG occurrences    : {occurrences}\ndefinition sites under event rules : {sites}\nCFG occurrences eliminable         : {removed}\nmixed-event rules                  : {mixed}\nno-event rules                     : {absent}\n\nRecovered event-scheduled operations\n{}\n{details}Interpretation\n{}\n- EVENT_SCHEDULED means every CFG spelling of the same hardware update is dominated by the same recovered physical event.\n- Residual guards are retained. This pass never assumes that event recovery alone is enough to fire the operation.\n- A large CFG-occurrence/definition-site ratio is direct evidence that CPU path structure can be removed from scheduling.\n- No I2C protocol names, stack offsets, or reference-RTL signal names are used by the recovery rule.\n",
        "=".repeat(78),
        "-".repeat(78),
        "-".repeat(78)
    );
    Report::from_parts(
        text,
        json!({"operations":rows,"behavioral_rules":count,"event_scheduled_rules":scheduled,"event_scheduled_occurrences":occurrences,"event_scheduled_definition_sites":sites,"cfg_occurrences_eliminable_by_schedule":removed,"mixed_event_rules":mixed,"no_event_rules":absent}),
    )
}
