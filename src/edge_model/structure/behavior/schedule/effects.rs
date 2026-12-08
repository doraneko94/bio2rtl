//! State consumed by external pin writes that occur under exactly one canonical event.
use super::{Facts, Map, Report, Set, note_lines, transitions::names};
use crate::lower::OpKind;
use regex::Regex;
use serde::Serialize;
use serde_json::json;
use std::{fmt::Write, sync::LazyLock};

static STACK_STATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"STATE\((stack_[A-Za-z0-9_]+)\)").unwrap());

#[derive(Serialize)]
struct Effect<'a> {
    event_id: &'a str,
    block: usize,
    kind: OpKind,
    expression_state_reads: Set<&'a str>,
    residual_guard_state_reads: Set<&'a str>,
    residual_guard_literals: &'a [&'a str],
}
pub(super) struct Scheduled<'a> {
    rows: Vec<Effect<'a>>,
    pub(super) dependencies: Map<&'a str, Set<&'a str>>,
}
impl<'a> Scheduled<'a> {
    pub(super) fn new(
        writes: Vec<(usize, OpKind, Set<&'a str>)>,
        facts: &'a Map<usize, Vec<Facts<'a>>>,
    ) -> Self {
        let mut rows = Vec::new();
        let mut dependencies: Map<_, Set<_>> = Map::new();
        for (block, kind, reads) in writes {
            let Some(site) = facts
                .get(&block)
                .and_then(|r| r.iter().find(|f| !f.events.is_empty()))
            else {
                continue;
            };
            if site.events.len() != 1 {
                continue;
            }
            let event_id = *site.events.first().unwrap();
            let guards: Set<_> = site
                .residual
                .iter()
                .flat_map(|s| STACK_STATE.captures_iter(s))
                .map(|c| c.get(1).unwrap().as_str())
                .collect();
            let deps = dependencies.entry(event_id).or_default();
            deps.extend(&reads);
            deps.extend(&guards);
            rows.push(Effect {
                event_id,
                block,
                kind,
                expression_state_reads: reads,
                residual_guard_state_reads: guards,
                residual_guard_literals: &site.residual,
            });
        }
        Self { rows, dependencies }
    }
    pub(super) fn report(&self) -> Report {
        const NOTES: [&str; 3] = [
            "Only GPIO effects dominated by exactly one recovered canonical event are included.",
            "Dependencies include both effect data expressions and residual control guards.",
            "A state absent from an event's dependency set is not directly required to determine that event's external GPIO writes under this analysis.",
        ];
        let mut text = format!(
            "EVENT-SCHEDULED GPIO EFFECT DIAGNOSTIC\n{}\n",
            "=".repeat(78)
        );
        let mut groups: Map<_, Vec<_>> = Map::new();
        for row in &self.rows {
            groups.entry(row.event_id).or_default().push(row);
        }
        let mut counts = Map::new();
        for (id, effects) in groups {
            counts.insert(id, effects.len());
            writeln!(
                text,
                "{id}\n  effects            : {}\n  state dependencies : {}",
                effects.len(),
                names(self.dependencies[id].iter().copied())
            )
            .unwrap();
            for row in effects {
                writeln!(
                    text,
                    "    BB{:03} {}\n      expr states : {}\n      guard states: {}",
                    row.block,
                    row.kind.name(),
                    names(row.expression_state_reads.iter().copied()),
                    names(row.residual_guard_state_reads.iter().copied())
                )
                .unwrap();
            }
            text.push('\n');
        }
        note_lines(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"effects":self.rows,"event_counts":counts,"event_state_dependencies":self.dependencies,"notes":NOTES}),
        )
    }
}
