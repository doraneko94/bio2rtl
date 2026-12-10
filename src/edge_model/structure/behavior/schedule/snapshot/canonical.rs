//! Group priority-chain tests while retaining every extra condition in the report.
use super::{Chain, Contexts, Map, Report, Set, Test, edge_name, write_notes};
use crate::semantic_literal::tuple_repr;
use serde_json::json;
use std::{cmp::Reverse, fmt::Write};

#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Key<'a> {
    kind: &'static str,
    zeros: Vec<&'a str>,
    selected: Option<&'a str>,
    extra: Vec<&'a str>,
    exact: Vec<(&'a str, u8)>,
}
impl<'a> Key<'a> {
    fn new(tests: &[Test<'a>], order: &Map<&str, usize>) -> Self {
        let mut simple = Vec::new();
        let mut extra = Vec::new();
        for t in tests {
            if let Some(level) = t.level
                && t.text
                    .strip_prefix("STATE(")
                    .and_then(|s| s.split_once(")="))
                    .is_some_and(|(name, v)| name == t.family && matches!(v, "0" | "1"))
            {
                simple.push((order[t.family], t.family, u8::from(level)));
            } else {
                extra.push(t.text);
            }
        }
        simple.sort_unstable();
        let mut zeros = Vec::new();
        let mut selected = None;
        let mut exact = Vec::new();
        let kind = if !simple.is_empty() && simple.iter().all(|s| s.2 == 0) {
            zeros.extend(simple.iter().map(|s| s.1));
            if extra.is_empty() {
                "FALLTHROUGH"
            } else {
                "EXTENDED_FALLTHROUGH"
            }
        } else if let Some((last, rest)) = simple.split_last()
            && last.2 == 1
            && rest.iter().all(|s| s.2 == 0)
        {
            selected = Some(last.1);
            zeros.extend(rest.iter().map(|s| s.1));
            if extra.is_empty() {
                "SELECT"
            } else {
                "EXTENDED_SELECT"
            }
        } else {
            exact.extend(simple.iter().map(|s| (s.1, s.2)));
            if extra.is_empty() {
                "EXACT"
            } else {
                "EXTENDED_EXACT"
            }
        };
        Self {
            kind,
            zeros,
            selected,
            extra,
            exact,
        }
    }
    fn spelling(&self) -> String {
        tuple_repr(&json!([
            self.kind,
            self.zeros,
            self.selected,
            self.extra,
            self.exact
        ]))
    }
}
struct Record<'a> {
    uses: usize,
    literals: usize,
    examples: Vec<String>,
    members: Set<&'a str>,
}
pub(super) fn report(best: Option<(&Chain, &Contexts)>) -> Report {
    let mut records = Map::new();
    let (mut source, mut families) = (None, &[][..]);
    let mut distinct = 0;
    let mut positions = Map::new();
    if let Some((chain, contexts)) = best {
        source = Some(chain.cluster_source);
        families = chain.families.as_slice();
        distinct = chain.distinct_cluster_guard_signatures;
        positions.extend(families.iter().enumerate().map(|(i, &m)| (m, i)));
        for (edge, tests) in contexts {
            let key = Key::new(tests, &positions);
            let r = records.entry(key).or_insert_with(|| Record {
                uses: 0,
                literals: 0,
                examples: Vec::new(),
                members: tests.iter().map(|t| t.family).collect(),
            });
            r.uses += 1;
            r.literals += tests.len();
            if r.examples.len() < 8 {
                r.examples.push(edge_name(*edge));
            }
        }
    }
    let uses: usize = records.values().map(|r| r.uses).sum();
    let total: usize = records.values().map(|r| r.literals).sum();
    let max = records
        .values()
        .map(|r| r.literals / r.uses)
        .max()
        .unwrap_or(0);
    let mean = total as f64 / uses.max(1) as f64;
    let reduction = if total == 0 {
        0.0
    } else {
        1.0 - uses as f64 / total as f64
    };
    let mut records: Vec<_> = records.into_iter().collect();
    records.sort_by_cached_key(|(k, r)| (Reverse(r.uses), k.spelling()));
    let (mut prefixes, mut selectors, mut direct) = (Set::new(), Set::new(), Set::new());
    let (mut select, mut fall, mut extended) = (0, 0, 0);
    let mut details = String::new();
    let mut rows = Vec::new();
    for (i, (k, r)) in records.into_iter().enumerate() {
        if k.kind == "FALLTHROUGH" {
            fall += 1;
            let prefix = &families[..families.len().min(k.zeros.len())];
            if k.zeros == prefix {
                prefixes.insert(prefix.len());
            } else if k.zeros.len() == 1 {
                direct.insert(format!("{}=0", k.zeros[0]));
            }
        } else if k.kind == "SELECT" {
            select += 1;
            let name = k.selected.unwrap();
            let pos = positions[name];
            if k.zeros == families[..pos] {
                selectors.insert(pos);
                if pos != 0 {
                    prefixes.insert(pos);
                }
            } else if k.zeros.is_empty() {
                direct.insert(format!("{name}=1"));
            }
        } else {
            extended += 1;
        }
        let id = format!("PHASE_P{:02}", i + 1);
        writeln!(
            details,
            "{id}  {}  uses={}  original_literals={}",
            k.kind, r.uses, r.literals
        )
        .unwrap();
        if !k.zeros.is_empty() {
            writeln!(details, "  zero-prefix : {}", k.zeros.join(", ")).unwrap();
        }
        if let Some(s) = k.selected {
            writeln!(details, "  selected    : {s}").unwrap();
        }
        if !k.extra.is_empty() {
            writeln!(details, "  extra       : {}", k.extra.join(" ; ")).unwrap();
        }
        let members: Vec<_> = r.members.into_iter().collect();
        writeln!(
            details,
            "  members     : {}\n  write edges : {}\n",
            members.join(", "),
            r.examples.join(", ")
        )
        .unwrap();
        rows.push(json!({"predicate_id":id,"kind":k.kind,"members":members,"selected_member":k.selected,"required_zero_members":k.zeros,"extra_literals":k.extra,"use_count":r.uses,"original_literal_occurrences":r.literals,"example_write_edges":r.examples}));
    }
    let (prefixes, selectors, direct) = (
        prefixes.into_iter().collect::<Vec<_>>(),
        selectors.into_iter().collect::<Vec<_>>(),
        direct.into_iter().collect::<Vec<_>>(),
    );
    let mut text = format!(
        "CANONICAL CONTROL-PHASE PREDICATE DIAGNOSTIC\n{}\ncluster source                    : {}\ncluster members                   : {}\ncontexts with cluster guards      : {uses}\noriginal cluster literal uses     : {total}\ndistinct original signatures      : {distinct}\ncanonical phase predicates        : {}\ncanonical predicate uses          : {uses}\nselector / fallthrough / extended : {select} / {fall} / {extended}\nreusable zero-prefix lengths      : {prefixes:?}\nreusable chain selector indices   : {selectors:?}\ndirect non-prefix level predicates: {}\nmean literals represented/use     : {mean:.2}\nliteral->predicate occurrence reduction: {:.2}%\n\n{details}",
        "=".repeat(78),
        source.unwrap_or("None"),
        families.join(", "),
        rows.len(),
        direct.join(", "),
        100.0 * reduction
    );
    let notes: &[&str] = if source.is_some() {
        &[
            "Canonical predicates are inferred structurally from priority-prefix snapshot guards; no I2C phase names or stack offsets are hard-coded.",
            "One canonical predicate use can stand for several repeated physical-state literals in a write guard.",
            "Extended predicates retain non-bit comparisons rather than assuming they are equivalent to simple phase selectors.",
            "This is diagnostic-only: physical FFs and generated RTL are not modified.",
        ]
    } else {
        &["No snapshot/control cluster was available for canonical phase analysis."]
    };
    write_notes(&mut text, notes);
    Report::from_parts(
        text,
        json!({"cluster_source":source,"cluster_members":families,"contexts_with_cluster_guards":uses,"original_cluster_literal_occurrences":total,"distinct_original_signatures":distinct,"canonical_predicate_count":rows.len(),"canonical_predicate_uses":uses,"simple_selector_predicates":select,"fallthrough_predicates":fall,"extended_predicates":extended,"reusable_zero_prefix_lengths":prefixes,"reusable_chain_selector_indices":selectors,"direct_level_predicates":direct,"max_original_literals_per_predicate":max,"mean_original_literals_per_use":mean,"literal_to_predicate_reduction":reduction,"predicates":rows,"notes":notes}),
    )
}
