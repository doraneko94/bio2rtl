use super::domains::{Domain, Domains};
use super::{Map, Report, Set, Update, note_lines};
use crate::{edge_model::structure::Register, semantic_ssa::events::CanonicalEvent};
use serde::Serialize;
use serde_json::{Number, json};
use std::fmt::Write;

// Field order is the reference's ordering of operations within one event.
#[derive(Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct Operation<'a> {
    definition_block: usize,
    register: &'a str,
    operation_kind: &'a str,
    expression_key: &'a str,
    residual_guards: Vec<&'a str>,
}
pub(super) struct Transitions<'a> {
    events: &'a [CanonicalEvent],
    by_event: Map<&'a str, Vec<Operation<'a>>>,
    shared_zero: Map<&'a str, Set<&'a str>>,
}
pub(super) fn names<'a>(values: impl IntoIterator<Item = &'a str>) -> String {
    let s = values.into_iter().collect::<Vec<_>>().join(", ");
    if s.is_empty() { "-".into() } else { s }
}
impl<'a> Transitions<'a> {
    pub(super) fn new(events: &'a [CanonicalEvent], rows: &[Update<'a>]) -> Self {
        let mut by_event = Map::new();
        let mut zero: Map<_, Set<_>> = Map::new();
        for r in rows {
            for s in &r.sites {
                if s.first.events.len() != 1 {
                    continue;
                }
                let event = *s.first.events.first().unwrap();
                let mut guards = s.first.residual.clone();
                guards.sort_unstable();
                if guards.is_empty() && r.key == "('CONST', 0)" {
                    zero.entry(event).or_default().insert(r.register);
                }
                by_event
                    .entry(event)
                    .or_insert_with(Vec::new)
                    .push(Operation {
                        definition_block: s.block,
                        register: r.register,
                        operation_kind: r.kind,
                        expression_key: r.key,
                        residual_guards: guards,
                    });
            }
        }
        for ops in by_event.values_mut() {
            ops.sort_unstable();
        }
        zero.retain(|_, registers| registers.len() >= 2);
        Self {
            events,
            by_event,
            shared_zero: zero,
        }
    }
    pub(super) fn report(&self) -> Report {
        const NOTES: [&str; 4] = [
            "Scheduling uses canonical physical events and original STATE_DEF sites, not CFG exit edges.",
            "Basic-block IDs remain only as source provenance; they are not part of the event schedule identity.",
            "Residual guards are preserved verbatim until they can be rewritten as hardware-state predicates.",
            "Shared zero-write groups are detected structurally as candidate event-driven control resets; no I2C names are used.",
        ];
        let (mut count, mut event_only) = (0, 0);
        let mut rows = Vec::new();
        let mut forms = Set::new();
        let mut all_guards = Set::new();
        let mut details = String::new();
        for event in self.events {
            let id = event.event_id.as_str();
            let ops = self.by_event.get(id).map_or(&[][..], Vec::as_slice);
            let mut guards = Set::new();
            let mut simple = 0;
            for op in ops {
                forms.insert((op.register, op.operation_kind, op.expression_key));
                guards.insert(op.residual_guards.as_slice());
                simple += usize::from(op.residual_guards.is_empty());
            }
            let other = ops.len() - simple;
            let bit: Number = event.gpio_bit.to_string().parse().expect("GPIO bit");
            rows.push(json!({"event_id":id,"gpio_bit":bit,"edge":event.edge,"qualifiers":event.qualifiers,"operations":ops,"event_only_operations":simple,"residual_guarded_operations":other,"unique_residual_guards":guards.len()}));
            writeln!(details,"{id}: GPIO[{}] {}\n  qualifiers        : {}\n  operations        : {}\n  event-only        : {simple}\n  residual-guarded  : {other}\n  residual forms    : {}",event.gpio_bit,event.edge,names(event.qualifiers.iter().map(String::as_str)),ops.len(),guards.len()).unwrap();
            if let Some(group) = self.shared_zero.get(id) {
                writeln!(
                    details,
                    "  shared zero-write : {}",
                    names(group.iter().copied())
                )
                .unwrap();
            }
            for op in ops {
                let guard = op.residual_guards.join(" && ");
                writeln!(
                    details,
                    "    BB{:03} {}: {}\n      guard: {}\n      expr : {}",
                    op.definition_block,
                    op.register,
                    op.operation_kind,
                    if guard.is_empty() {
                        "<event only>"
                    } else {
                        &guard
                    },
                    op.expression_key
                )
                .unwrap();
            }
            details.push('\n');
            count += ops.len();
            event_only += simple;
            all_guards.extend(guards);
        }
        let residual = count - event_only;
        let mut text = format!(
            "EVENT TRANSITION IR / CFG-FREE SCHEDULING FRONTIER\n{}\ncanonical events                 : {}\nscheduled definition sites       : {count}\nevent-only definition sites      : {event_only}\nresidual-guarded definition sites: {residual}\nunique operation forms           : {}\nunique residual guard forms      : {}\n\n{details}",
            "=".repeat(78),
            rows.len(),
            forms.len(),
            all_guards.len()
        );
        note_lines(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"transitions":rows,"scheduled_definition_sites":count,"event_only_definition_sites":event_only,"residual_guarded_definition_sites":residual,"unique_operation_forms":forms.len(),"unique_residual_guard_forms":all_guards.len(),"shared_zero_write_groups":self.shared_zero,"notes":NOTES}),
        )
    }
    pub(super) fn domains(&self, registers: &'a Map<String, Register>) -> Domains<'a> {
        let mut frequency: Map<_, Map<_, usize>> = Map::new();
        for (&id, ops) in &self.by_event {
            for op in ops {
                *frequency
                    .entry(op.register)
                    .or_default()
                    .entry(id)
                    .or_default() += 1;
            }
        }
        let reset: Set<_> = self.shared_zero.keys().copied().collect();
        let mut rows = Vec::new();
        for (register, uses) in frequency {
            let active = uses
                .keys()
                .copied()
                .filter(|e| !reset.contains(e))
                .collect();
            rows.push(Domain {
                register,
                width: &registers[register].width,
                uses,
                active,
            });
        }
        Domains { rows, reset }
    }
}
