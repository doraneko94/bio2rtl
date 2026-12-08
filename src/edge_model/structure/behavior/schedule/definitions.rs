use super::{Report, Set, Update, common_event, note_lines};
use serde_json::json;
use std::{cmp::Reverse, fmt::Write};

pub(super) fn guards(rows: &[Update]) -> Report {
    const NOTES: [&str; 3] = [
        "Guards are measured at original STATE_DEF blocks, so downstream CPU branches after an assignment do not contaminate the hardware enable.",
        "Recovered physical-event constituent predicates are removed only when the event success edge dominates the definition block.",
        "Residual predicates are retained as the dedicated hardware operation enable.",
    ];
    let mut rules = Vec::new();
    let mut details = Vec::new();
    let (mut occurrences, mut definitions, mut required, mut residual) = (0, 0, 0, 0);
    for row in rows {
        let (mut req, mut rem) = (0, 0);
        let mut signatures = Set::new();
        let mut sites = Vec::new();
        for s in &row.sites {
            let f = s.first;
            req += f.required.len();
            rem += f.residual.len();
            let mut signature = f.residual.clone();
            signature.sort_unstable();
            signatures.insert(signature);
            sites.push(json!({"register":row.register,"operation_kind":row.kind,"block":s.block,"region":f.region,"canonical_events":f.events,"required_literals":f.required.iter().map(|lit|lit.label).collect::<Vec<_>>(),"residual_literals":f.residual}));
        }
        let event = common_event(row.sites.iter().map(|s| &s.first.events));
        rules.push(json!({"register":row.register,"operation_kind":row.kind,"expression_key":row.key,
            "edge_occurrences":row.occurrences,"definition_sites":sites.len(),"canonical_event":event,
            "raw_exit_predicate_blocks":0,"definition_required_literal_uses":req,"definition_residual_literal_uses":rem,
            "residual_signatures":signatures,"sites":sites}));
        if row.occurrences > 1 {
            occurrences += row.occurrences;
            definitions += row.sites.len();
            required += req;
            residual += rem;
            details.push((row, event, req, rem, signatures.len()));
        }
    }
    let mut text = format!(
        "DEFINITION-SITE HARDWARE ENABLE DIAGNOSTIC\n{}\nmulti-path rules                    : {}\nedge-write occurrences              : {occurrences}\noriginal definition sites           : {definitions}\ndefinition guard literal uses       : {required}\nafter hardware-event abstraction    : {residual}\n\nMulti-path operations\n{}\n",
        "=".repeat(78),
        details.len(),
        "-".repeat(78)
    );
    details.sort_by_key(|(r, ..)| (Reverse(r.occurrences), r.register));
    for &(r, event, req, rem, forms) in &details {
        writeln!(text,"{}: {}\n  edge writes       : {}\n  definition sites  : {}\n  common event      : {}\n  def guard literals: {req} -> {rem}\n  residual forms    : {forms}",r.register,r.kind,r.occurrences,r.sites.len(),event.unwrap_or("-")).unwrap();
        for s in &r.sites {
            let events = s.first.events.iter().copied().collect::<Vec<_>>().join(",");
            let guard = s.first.residual.join(" && ");
            writeln!(
                text,
                "    BB{:03} event={}\n      residual: {}",
                s.block,
                if events.is_empty() { "-" } else { &events },
                if guard.is_empty() {
                    "<event only>"
                } else {
                    &guard
                }
            )
            .unwrap();
        }
        text.push('\n');
    }
    note_lines(&mut text, &NOTES);
    Report::from_parts(
        text,
        json!({"rules":rules,"multi_path_rules":details.len(),"edge_occurrences":occurrences,"definition_sites":definitions,
        "definition_required_literal_uses":required,"definition_residual_literal_uses":residual,"notes":NOTES}),
    )
}

pub(super) fn schedule(rows: &[Update]) -> Report {
    const NOTES: [&str; 3] = [
        "Scheduling is recovered at original STATE_DEF blocks, before state-SSA exit-edge duplication.",
        "An event is accepted only if its success edge CFG-dominates the original definition block.",
        "No protocol names, reference RTL signals, or stack-offset special cases are used.",
    ];
    let (mut rules, mut sites, mut scheduled) = (Vec::new(), Vec::new(), Vec::new());
    let (mut blocks, mut edges, mut removed) = (0, 0, 0);
    for r in rows {
        let event = common_event(r.sites.iter().map(|s| &s.scheduled.events));
        let mut n = 0;
        let kind = if let Some(event) = event {
            blocks += r.sites.len();
            edges += r.occurrences;
            n = r.occurrences.saturating_sub(r.sites.len());
            removed += n;
            scheduled.push((r, event, n));
            "EVENT_SCHEDULED"
        } else if r.sites.iter().any(|s| !s.scheduled.events.is_empty()) {
            "MIXED_EVENT"
        } else {
            "NO_EVENT"
        };
        for s in &r.sites {
            sites.push(json!({"register":r.register,"operation_kind":r.kind,"expression_key":r.key,"block":s.block,"region":s.scheduled.region,"canonical_events":s.scheduled.events}));
        }
        rules.push(json!({"register":r.register,"operation_kind":r.kind,"expression_key":r.key,
            "definition_blocks":r.sites.iter().map(|s|s.block).collect::<Vec<_>>(),"edge_occurrences":r.occurrences,
            "canonical_event":event,"schedule_kind":kind,"eliminated_edge_occurrences":n}));
    }
    let mut text = format!(
        "DEFINITION-SITE HARDWARE SCHEDULE RECOVERY\n{}\nevent-scheduled rules            : {}\nevent-scheduled definition sites : {blocks}\ncovered edge-write occurrences   : {edges}\neliminable duplicated occurrences: {removed}\n\nEvent-scheduled rules\n{}\n",
        "=".repeat(78),
        scheduled.len(),
        "-".repeat(78)
    );
    scheduled.sort_by_key(|(r, _, n)| (Reverse(*n), r.register));
    for &(r, event, n) in &scheduled {
        let source = crate::edge_model::frontend::console::blocks(r.sites.iter().map(|s| &s.block));
        writeln!(text,"{}: {}\n  definition BBs : {source}\n  edge writes    : {}\n  schedule       : {event}\n  duplicate edge writes removable: {n}\n  expression     : {}\n",r.register,r.kind,r.occurrences,r.key).unwrap();
    }
    note_lines(&mut text, &NOTES);
    Report::from_parts(
        text,
        json!({"sites":sites,"rules":rules,"event_scheduled_rules":scheduled.len(),"event_scheduled_definition_sites":blocks,"event_scheduled_edge_occurrences":edges,"eliminated_edge_occurrences":removed,"notes":NOTES}),
    )
}
