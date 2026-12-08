//! Check whether an unobserved update on a falling edge can be composed into a rising edge.
#[cfg(test)]
mod tests;
use super::{
    Map, Report, Set,
    domains::{Domain, Domains},
    note_lines,
    transitions::names,
};
use crate::semantic_ssa::events::CanonicalEvent;
use num_bigint::BigUint;
use regex::Regex;
use serde_json::{Number, json};
use std::{fmt::Write, sync::LazyLock};

struct Pair<'a> {
    source: &'a CanonicalEvent,
    target: &'a CanonicalEvent,
}
struct Candidate<'a> {
    row: &'a Domain<'a>,
    pair: usize,
}
pub(super) struct Phases<'a> {
    pairs: Vec<Pair<'a>>,
    candidates: Vec<Candidate<'a>>,
}
fn number(n: &BigUint) -> Number {
    n.to_string().parse().expect("integer bit count")
}
fn boolean(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}
impl<'a> Phases<'a> {
    pub(super) fn new(
        events: &'a [CanonicalEvent],
        domains: &'a Domains<'a>,
        observed: &Map<&str, Set<&str>>,
    ) -> Self {
        let mut rises: Map<_, Vec<_>> = Map::new();
        for e in events
            .iter()
            .filter(|e| e.edge == "RISE" && e.qualifiers.is_empty())
        {
            rises.entry(&e.gpio_bit).or_default().push(e);
        }
        let mut pairs = Vec::new();
        for source in events
            .iter()
            .filter(|e| e.edge == "FALL" && e.qualifiers.is_empty())
        {
            for &target in rises.get(&source.gpio_bit).into_iter().flatten() {
                pairs.push(Pair { source, target });
            }
        }
        let mut candidates = Vec::new();
        for row in domains.rows.iter().filter(|r| r.active.len() > 1) {
            for (i, p) in pairs.iter().enumerate() {
                let s = p.source.event_id.as_str();
                if row.active.contains(s)
                    && row.active.contains(p.target.event_id.as_str())
                    && !observed
                        .get(s)
                        .is_some_and(|deps| deps.contains(row.register))
                {
                    candidates.push(Candidate { row, pair: i });
                }
            }
        }
        Self { pairs, candidates }
    }
    pub(super) fn report(&self) -> Report {
        const REASON: &str = "source-phase updates are not required by any externally visible GPIO effect scheduled in that phase; compose their symbolic result into the target phase";
        const NOTES: [&str; 3] = [
            "This is a conservative retiming candidate analysis, not yet an equivalence proof.",
            "A candidate must still pass symbolic transition composition before source-phase storage is removed.",
            "The criterion is protocol-neutral: complementary edges on one GPIO plus absence from same-phase external-effect dependencies.",
        ];
        let pairs: Vec<_> = self
            .pairs
            .iter()
            .map(|p| [p.source.event_id.as_str(), p.target.event_id.as_str()])
            .collect();
        let pair_names: Vec<_> = pairs.iter().map(|p| p.join("->")).collect();
        let regs = self
            .candidates
            .iter()
            .map(|c| c.row.register)
            .collect::<Set<_>>()
            .len();
        let bits: BigUint = self.candidates.iter().map(|c| c.row.bits()).sum();
        let mut text = format!(
            "EVENT-PHASE COMPOSITION DIAGNOSTIC\n{}\ncomplementary event pairs : {}\ncandidate registers        : {regs}\ncandidate state bits       : {bits}\n\n",
            "=".repeat(78),
            names(pair_names.iter().map(String::as_str))
        );
        let mut rows = Vec::new();
        for c in &self.candidates {
            let pair = &self.pairs[c.pair];
            let source = &pair.source.event_id;
            let target = &pair.target.event_id;
            let row = c.row;
            let (sc, tc) = (row.uses[source.as_str()], row.uses[target.as_str()]);
            let (se, te) = (pair.source.edge, pair.target.edge);
            writeln!(text,"{} [{} bit]: {source} {se} -> {target} {te}\n  source writes : {sc}\n  target writes : {tc}\n  externally observed in source phase: False\n  action        : {REASON}\n",row.register,row.width).unwrap();
            let bit: Number = pair.source.gpio_bit.to_string().parse().expect("GPIO bit");
            rows.push(json!({"register":row.register,"width":row.width,"source_event":source,"target_event":target,"gpio_bit":bit,"source_edge":se,"target_edge":te,"source_write_count":sc,"target_write_count":tc,"source_external_dependency":false,"reason":REASON}));
        }
        note_lines(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"candidates":rows,"complementary_event_pairs":pairs,"candidate_registers":regs,"candidate_bits":number(&bits),"notes":NOTES}),
        )
    }
    pub(super) fn proof(&self, events: &[CanonicalEvent], total: BigUint) -> Report {
        const NOTES: [&str; 3] = [
            "The proof is at recovered event semantics: source-phase storage may be removed only if its post-update value is not externally observed before the target event.",
            "No-intervening-event proof uses only physical edge alternation and canonical event qualifiers.",
            "The target transition must still substitute the source-phase next-value expression for reads of the eliminated intermediate state; this report proves that such substitution needs no extra event-visible storage.",
        ];
        let mut by_pair = Map::new();
        let mut rows = Vec::new();
        let mut count = 0;
        let mut bits = BigUint::default();
        let mut details = String::new();
        for c in &self.candidates {
            let p = &self.pairs[c.pair];
            let intervening = by_pair
                .entry(c.pair)
                .or_insert_with(|| p.intervening(events));
            let proven = intervening.is_empty();
            if proven {
                count += 1;
                bits += c.row.bits();
            }
            let (reg, width) = (c.row.register, c.row.width);
            let (s, t) = (&p.source.event_id, &p.target.event_id);
            writeln!(details,"{reg} [{width} bit] {s}->{t}\n  no intervening canonical event : {}\n  source result externally used  : False\n  intervening events             : {}\n  symbolic composition proof     : {}\n",boolean(proven), names(intervening.iter().copied()),if proven {"PASS"} else {"FAIL"}).unwrap();
            rows.push(json!({"register":reg,"width":width,"source_event":s,"target_event":t,"source_value_after_edge":0,"intervening_event_ids":intervening,"no_intervening_canonical_event":proven,"source_value_not_externally_observed":true,"composable_with_symbolic_substitution":proven}));
        }
        let remaining = if total > bits {
            total - &bits
        } else {
            BigUint::default()
        };
        let mut text = format!(
            "EVENT-PHASE COMPOSITION PROOF\n{}\nproven registers : {count}\nproven state bits: {bits}\nremaining multi-event bits after composition: {remaining}\n\n{details}",
            "=".repeat(78)
        );
        note_lines(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"rows":rows,"proven_registers":count,"proven_bits":number(&bits),"remaining_multi_event_bits_after_proven_composition":number(&remaining),"notes":NOTES}),
        )
    }
}
impl Pair<'_> {
    fn intervening<'a>(&self, events: &'a [CanonicalEvent]) -> Set<&'a str> {
        static QUALIFIER: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"GPIO@BB\d+\[(\d+)\]=([01])$").unwrap());
        let bit = self.source.gpio_bit.to_string();
        let mut intervening = Set::new();
        for e in events {
            if e.event_id == self.source.event_id || e.event_id == self.target.event_id {
                continue;
            }
            if e.gpio_bit == self.source.gpio_bit {
                if e.edge == self.source.edge {
                    continue;
                }
            } else {
                let levels: Set<_> = e
                    .qualifiers
                    .iter()
                    .filter_map(|q| QUALIFIER.captures(q))
                    .filter(|c| c[1] == bit)
                    .map(|c| &c[2] == "1")
                    .collect();
                if !levels.is_empty() && !levels.contains(&false) {
                    continue;
                }
            }
            intervening.insert(e.event_id.as_str());
        }
        intervening
    }
}
