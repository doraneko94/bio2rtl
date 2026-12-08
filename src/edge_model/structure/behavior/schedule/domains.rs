use super::{Map, Report, Set, note_lines, transitions::names};
use num_bigint::BigUint;
use serde_json::{Number, json};
use std::fmt::Write;

pub(super) struct Domain<'a> {
    pub(super) register: &'a str,
    pub(super) width: &'a Number,
    pub(super) uses: Map<&'a str, usize>,
    pub(super) active: Set<&'a str>,
}
impl Domain<'_> {
    pub(super) fn bits(&self) -> BigUint {
        self.width
            .to_string()
            .parse()
            .expect("validated register width")
    }
}
pub(super) struct Domains<'a> {
    pub(super) rows: Vec<Domain<'a>>,
    pub(super) reset: Set<&'a str>,
}
impl Domains<'_> {
    pub(super) fn multi_bits(&self) -> BigUint {
        self.rows
            .iter()
            .filter(|row| row.active.len() > 1)
            .map(Domain::bits)
            .sum()
    }
    pub(super) fn report(&self) -> Report {
        const NOTES: [&str; 3] = [
            "Reset-like events are inferred only from shared unconditional CONST(0) writes.",
            "A SINGLE_EVENT register can in principle map to one event clock plus reset events without multi-clock state.",
            "A MULTI_EVENT register is a state-recovery/retiming target; directly emitting one FF from multiple event clocks would be unsafe.",
        ];
        let mut rows = Vec::new();
        let mut details = String::new();
        let mut counts = [0usize; 3];
        let mut bits = [BigUint::default(), BigUint::default(), BigUint::default()];
        for row in &self.rows {
            let reg = row.register;
            let width = row.width;
            let uses = &row.uses;
            let all: Vec<_> = uses.keys().copied().collect();
            let active = &row.active;
            let local: Vec<_> = all
                .iter()
                .copied()
                .filter(|e| self.reset.contains(e))
                .collect();
            let (index, kind) = match active.len() {
                0 => (0, "RESET_ONLY"),
                1 => (1, "SINGLE_EVENT"),
                _ => (2, "MULTI_EVENT"),
            };
            counts[index] += 1;
            bits[index] += row.bits();
            let operations = uses
                .iter()
                .map(|(id, n)| format!("{id}={n}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(details,"{reg} [{width} bit]: {kind}\n  active events : {}\n  reset events  : {}\n  operations    : {operations}\n",names(active.iter().copied()),names(local.iter().copied())).unwrap();
            rows.push(json!({"register":reg,"width":width,"all_events":all,"reset_events":local,"active_events":active,"event_operation_counts":uses,"domain_kind":kind}));
        }
        let [reset_bits, single_bits, multi_bits] =
            bits.map(|n| n.to_string().parse::<Number>().expect("integer bit count"));
        let [reset_regs, single_regs, multi_regs] = counts;
        let mut text = format!(
            "EVENT DOMAIN / HARDWARE STATE DIAGNOSTIC\n{}\nreset-like canonical events : {}\nsingle-event registers      : {single_regs}\nmulti-event registers       : {multi_regs}\nreset-only registers        : {reset_regs}\nsingle-event state bits     : {single_bits}\nmulti-event state bits      : {multi_bits}\nreset-only state bits       : {reset_bits}\n\n{details}",
            "=".repeat(78),
            names(self.reset.iter().copied())
        );
        note_lines(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"registers":rows,"reset_events":self.reset,"single_event_registers":single_regs,"multi_event_registers":multi_regs,"reset_only_registers":reset_regs,"single_event_bits":single_bits,"multi_event_bits":multi_bits,"reset_only_bits":reset_bits,"notes":NOTES}),
        )
    }
}
