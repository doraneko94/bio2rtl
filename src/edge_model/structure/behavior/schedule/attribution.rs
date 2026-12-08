//! Attribute each physical write to the path predicates and raw events that guard it.
use super::{
    Map, Report, Set,
    locations::{Edge, Edges, Literal},
};
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::{cmp::Reverse, fmt::Write};
fn literals<'a>(items: impl Iterator<Item = Literal<'a>>) -> Vec<Value> {
    items
        .map(|l| {
            let (category, text) = l.parts();
            json!({"block":l.block,"truth":l.truth,"category":category,"text":text})
        })
        .collect()
}

pub(super) fn report(edges: &Edges, families: &Map<Edge, Vec<&str>>) -> Report {
    const NOTES: [&str; 4] = [
        "A required branch literal is reported only when one branch edge CFG-dominates the physical write edge; this is conservative.",
        "An event guards a write only when the recovered event success edge CFG-dominates that write edge.",
        "Event constituent predicates are removed only for compression accounting; generated RTL is not modified.",
        "Stack offsets and I2C pin names are not used by the classification logic.",
    ];
    let mut rows = Vec::new();
    let mut details = String::new();
    let (mut unique, mut guarded, mut signatures) = (Set::new(), Set::new(), Set::new());
    let (mut contexts, mut rises, mut falls, mut only, mut required, mut residual) =
        (0, 0, 0, 0, 0, 0);
    let mut usage = Map::new();
    let mut categories = Map::new();
    let mut frequencies = IndexMap::new();
    let mut contexts_by_category = Map::new();
    for (&(region, edge), f) in edges {
        let (source, target) = edge;
        unique.insert(edge);
        let events: Vec<_> = f.raw_events.iter().map(|(id, _)| *id).collect();
        if !events.is_empty() {
            guarded.insert(edge);
            contexts += 1;
            rises += usize::from(f.raw_events.iter().any(|(_, d)| *d == "RISE"));
            falls += usize::from(f.raw_events.iter().any(|(_, d)| *d == "FALL"));
            only += usize::from(f.residual.is_empty());
        }
        for id in &events {
            *usage.entry(*id).or_insert(0usize) += 1;
        }
        let mut group = Map::new();
        for l in f.required.iter().filter(|l| l.residual) {
            let (kind, text) = l.parts();
            *categories.entry(kind).or_insert(0usize) += 1;
            *group.entry(kind).or_insert(0usize) += 1;
            *frequencies.entry((kind, text)).or_insert(0usize) += 1;
        }
        for kind in group.keys() {
            *contexts_by_category.entry(*kind).or_insert(0usize) += 1;
        }
        let mut sig = f.residual.clone();
        sig.sort_unstable();
        signatures.insert(sig);
        let rem = f.residual.len();
        let req = f.required.len();
        residual += rem;
        required += req;
        let covered = req - rem;
        let updates = &families[&edge];
        let names: Set<_> = updates.iter().copied().collect();
        let count = |kind| group.get(kind).copied().unwrap_or(0);
        rows.push(json!({"region":region,"source_block":source,"target_block":target,"write_count":updates.len(),"families":names,"events":events,
            "required_literals":literals(f.required.iter().copied()),"gpio_level_literals":count("GPIO_LEVEL"),"physical_state_literals":count("PHYSICAL_STATE"),
            "semantic_state_literals":count("SEMANTIC_STATE"),"other_literals":count("OTHER"),"event_covered_literals":covered,
            "residual_literals":rem,"residual_required_literals":literals(f.required.iter().copied().filter(|l|l.residual))}));
        let event_text = if events.is_empty() {
            "-".into()
        } else {
            events.join(",")
        };
        writeln!(details,"BB{source:03}->BB{target:03} writes={:2} events={event_text} required={req:2} covered={covered:2} residual={rem:2}\n  families: {}",updates.len(),names.into_iter().collect::<Vec<_>>().join(", ")).unwrap();
        if f.required.is_empty() {
            details.push_str("  required literals: -\n");
        }
        for l in &f.required {
            let (kind, text) = l.parts();
            writeln!(
                details,
                "  {} {kind:16} BB{:03} {}  {text}",
                if l.residual { "RES" } else { "EVT" },
                l.block,
                if l.truth { 'T' } else { 'F' }
            )
            .unwrap();
        }
    }
    let covered = required - residual;
    let fraction = if required == 0 {
        0.0
    } else {
        100.0 * covered as f64 / required as f64
    };
    let cat = |k| contexts_by_category.get(k).copied().unwrap_or(0);
    let mut text = format!(
        "PHYSICAL WRITE GUARD / EVENT ATTRIBUTION DIAGNOSTIC\n{}\nphysical write edge contexts    : {}\nunique physical write edges     : {}\nevent-guarded contexts          : {contexts}\nevent-guarded unique edges      : {}\n  rise-guarded                   : {rises}\n  fall-guarded                   : {falls}\nresidual GPIO-level guarded      : {}\nresidual physical-state guarded  : {}\nresidual semantic-state guarded  : {}\nresidual other guarded           : {}\nevent-only after compression     : {only}\nrequired branch literals total   : {required}\ncovered by recovered events      : {covered}\nresidual branch literals         : {residual}\nevent literal coverage            : {fraction:.2}%\nunique residual guard signatures : {}\nevent usage:\n",
        "=".repeat(78),
        rows.len(),
        unique.len(),
        guarded.len(),
        cat("GPIO_LEVEL"),
        cat("PHYSICAL_STATE"),
        cat("SEMANTIC_STATE"),
        cat("OTHER"),
        signatures.len()
    );
    for (label, width, counts) in [
        ("", 12, &usage),
        ("residual literal categories:\n", 20, &categories),
    ] {
        text.push_str(label);
        if counts.is_empty() {
            text.push_str("  -\n");
        }
        for (k, n) in counts {
            writeln!(text, "  {k:width$}: {n}").unwrap();
        }
    }
    writeln!(text, "\nTOP RESIDUAL LITERALS\n{}", "-".repeat(78)).unwrap();
    let mut frequent: Vec<_> = frequencies.into_iter().collect();
    frequent.sort_by_key(|(_, n)| Reverse(*n));
    frequent.truncate(20);
    if frequent.is_empty() {
        text.push_str("-\n");
    }
    let mut top = Vec::new();
    for ((kind, label), n) in frequent {
        writeln!(text, "{n:3}x {kind:16} {label}").unwrap();
        top.push((kind, label, n));
    }
    writeln!(
        text,
        "\nWRITE EDGE CONTEXTS\n{}\n{details}\nNOTES\n{}",
        "-".repeat(78),
        "-".repeat(78)
    )
    .unwrap();
    for note in NOTES {
        writeln!(text, "- {note}").unwrap();
    }
    Report::from_parts(
        text,
        json!({"total_write_edge_contexts":rows.len(),"write_edges":rows,"unique_physical_write_edges":unique.len(),"event_guarded_contexts":contexts,"event_guarded_unique_edges":guarded.len(),"rise_guarded_edges":rises,"fall_guarded_edges":falls,"gpio_level_guarded_edges":cat("GPIO_LEVEL"),"physical_state_guarded_edges":cat("PHYSICAL_STATE"),"semantic_state_guarded_edges":cat("SEMANTIC_STATE"),"other_guarded_edges":cat("OTHER"),"zero_residual_after_event_edges":only,"total_required_literals":required,"total_event_covered_literals":covered,"total_residual_literals":residual,"unique_residual_literal_signatures":signatures.len(),"category_counts":categories,"event_usage":usage,"top_residual_literals":top,"notes":NOTES}),
    )
}
