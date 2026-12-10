//! Group equivalent register writes and compare their occurrences with source assignments.
mod barriers;
mod diagnostics;
mod objects;
pub(in crate::edge_model) mod proof;
mod schedule;
use super::{Expr, Map, Register, Structure, Write};
use crate::{edge_model::DefinitionWrites, event_relation::quoted_name, semantic_ssa::Report};
use serde_json::{Value, json};
use std::{cmp::Reverse, fmt::Write as _, path::Path};

impl Expr {
    pub(crate) fn python_key(&self) -> String {
        match self {
            Self::Const { value } => format!("('CONST', {value})"),
            Self::State { state_family } => format!("('STATE', {})", quoted_name(state_family)),
            Self::Semantic { semantic_value } => {
                format!("('SEMANTIC', {})", quoted_name(semantic_value))
            }
            Self::Gpio { gpio_value } => format!("('GPIO', {})", quoted_name(gpio_value)),
            Self::Op { operation, args } => {
                let comma = if args.len() == 1 { "," } else { "" };
                let children = args
                    .iter()
                    .map(Self::python_key)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("('OP', '{}', ({children}{comma}))", operation.name())
            }
        }
    }
}
pub(in crate::edge_model) struct DefinitionSites<'a> {
    by_form: Map<&'a str, std::collections::HashMap<&'a Expr, Vec<usize>>>,
    total: usize,
}
impl<'a> DefinitionSites<'a> {
    pub(in crate::edge_model) fn new(definitions: &'a DefinitionWrites) -> Self {
        let mut sites = Self {
            by_form: Map::new(),
            total: 0,
        };
        for (b, writes) in definitions {
            for (family, expr) in writes {
                sites
                    .by_form
                    .entry(family)
                    .or_default()
                    .entry(expr)
                    .or_default()
                    .push(*b);
                sites.total += 1;
            }
        }
        sites
    }
    fn for_expression(&self, family: &str, expr: &Expr) -> &[usize] {
        self.by_form
            .get(family)
            .and_then(|forms| forms.get(expr))
            .map_or(&[], Vec::as_slice)
    }
}
struct Rule<'a> {
    expression: &'a Expr,
    pattern: &'a super::Pattern,
    key: String,
    edges: Vec<(usize, usize)>,
}
impl Rule<'_> {
    fn kind(&self) -> &'static str {
        self.pattern.kind.name()
    }
}
pub(in crate::edge_model) struct Behavior<'a> {
    registers: &'a Map<String, Register>,
    rules: Map<&'a str, Vec<Rule<'a>>>,
    writes: usize,
}
impl Structure {
    pub(in crate::edge_model) fn behavior<'a>(&'a self, writes: &'a [Write]) -> Behavior<'a> {
        let mut grouped = std::collections::HashMap::new();
        let updates = writes
            .iter()
            .filter_map(|w| Some((w, w.expression.as_ref()?)));
        for ((w, expr), pattern) in updates.zip(&self.patterns) {
            let (_, edges) = grouped
                .entry((w.family.as_str(), expr))
                .or_insert_with(|| (pattern, Vec::new()));
            edges.push((w.source_block, w.target_block));
        }
        let mut rules: Map<_, Vec<_>> = Map::new();
        for ((family, expression), (pattern, mut edges)) in grouped {
            edges.sort_unstable();
            rules.entry(family).or_default().push(Rule {
                pattern,
                expression,
                key: expression.python_key(),
                edges,
            });
        }
        for family in rules.values_mut() {
            family.sort_by(|a, b| (a.kind(), &a.key).cmp(&(b.kind(), &b.key)));
        }
        Behavior {
            registers: &self.registers,
            rules,
            writes: self.patterns.len(),
        }
    }
}
impl Behavior<'_> {
    pub(in crate::edge_model) fn enables(
        &self,
    ) -> impl Iterator<Item = (&str, &'static str, &[(usize, usize)])> {
        self.rules.iter().flat_map(|(&name, rules)| {
            rules
                .iter()
                .map(move |r| (name, r.kind(), r.edges.as_slice()))
        })
    }
    pub(in crate::edge_model) fn write(&self, path: &Path) -> Result<(), String> {
        let count: usize = self.rules.values().map(Vec::len).sum();
        let mut text = format!(
            "BEHAVIORAL HARDWARE IR\n{}\nhardware objects             : {}\noriginal CFG-selected writes : {}\ncollapsed update rules       : {count}\n",
            "=".repeat(72),
            self.registers.len(),
            self.writes
        );
        if self.writes != 0 {
            let ratio = count as f64 / self.writes as f64;
            writeln!(
                text,
                "write->rule reduction        : {:.2}%\nwrites per rule              : {:.2}x",
                100. * (1. - ratio),
                self.writes as f64 / count as f64
            )
            .unwrap();
        }
        text.push('\n');
        let mut objects = Map::new();
        for (family, reg) in self.registers {
            let rules = self
                .rules
                .get(family.as_str())
                .map_or(&[][..], Vec::as_slice);
            let json_rules: Vec<_> = rules.iter().map(|r| {
                let guards: Vec<_> = r.edges.iter().map(|(s,t)| json!({"source_block":s,"target_block":t})).collect();
                json!({"operation_kind":r.kind(),"expression_key":r.key,"occurrence_count":r.edges.len(),"guard_edges":guards})
            }).collect();
            objects.insert(
                family,
                json!({"width":reg.width,"hardware_kind":reg.hardware_kind,"rules":json_rules}),
            );
            writeln!(
                text,
                "{family} [{} bit] {}\n  rules : {}",
                reg.width,
                reg.hardware_kind,
                rules.len()
            )
            .unwrap();
            let mut ranked: Vec<_> = rules.iter().collect();
            ranked.sort_by_key(|r| (Reverse(r.edges.len()), r.kind()));
            for (i, r) in ranked.into_iter().enumerate() {
                let key = if r.key.chars().count() > 180 {
                    r.key.chars().take(177).collect::<String>() + "..."
                } else {
                    r.key.clone()
                };
                let edges = r
                    .edges
                    .iter()
                    .map(|(s, t)| format!("BB{s}->BB{t}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(
                    text,
                    "  R{i:02} {:<18} occurrences={}\n      expr  : {key}\n      edges : {edges}",
                    r.kind(),
                    r.edges.len()
                )
                .unwrap();
            }
            text.push('\n');
        }
        Report::from_parts(
            text,
            json!({"objects":objects,"collapsed_rules":count,"original_edge_writes":self.writes}),
        )
        .write(path)
    }

    pub(in crate::edge_model) fn write_definitions(
        &self,
        sites: &DefinitionSites,
        path: &Path,
    ) -> Result<(), String> {
        const NOTES: [&str; 3] = [
            "STATE_DEF sites are recovered before edge-exit next-state expansion.",
            "A form with fewer definition sites than edge occurrences is direct evidence that state SSA/exit lowering duplicated one CPU assignment across multiple CFG exits.",
            "This report is diagnostic only and does not change RTL.",
        ];
        let total = sites.total;
        let mut forms = Vec::<Value>::new();
        let mut inflated = Vec::new();
        let mut duplicated = 0;
        let mut excess = 0;
        for (&family, rules) in &self.rules {
            for r in rules {
                let blocks = sites.for_expression(family, r.expression);
                let n = r.edges.len();
                let d = blocks.len();
                let ratio = (d != 0).then(|| n as f64 / d as f64);
                forms.push(json!({"family":family,"expression_key":r.key,"definition_blocks":blocks,"definition_count":d,"edge_occurrences":n,"inflation":ratio}));
                if let Some(ratio) = ratio
                    && n > d
                {
                    duplicated += n;
                    excess += n - d;
                    inflated.push((ratio, n, blocks, family, &r.key));
                }
            }
        }
        inflated.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        let mut text = format!(
            "DEFINITION-SITE -> EDGE-WRITE INFLATION DIAGNOSTIC\n{}\noriginal lowered STATE_DEF sites : {total}\nedge-selected state writes       : {}\nduplicated update forms          : {}\nedge occurrences in dup forms    : {duplicated}\nexcess edge occurrences          : {excess}\n\nForms with edge-write inflation\n{}\n",
            "=".repeat(76),
            self.writes,
            inflated.len(),
            "-".repeat(76)
        );
        let count = inflated.len();
        for (ratio, n, blocks, family, key) in inflated {
            let names = blocks
                .iter()
                .map(|b| format!("BB{b:03}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(text,"{family}\n  definition blocks : {names}\n  definition sites  : {}\n  edge occurrences  : {n}\n  inflation         : {ratio:.2}x\n  expression        : {key}\n",blocks.len()).unwrap();
        }
        writeln!(text, "Notes\n{}", "-".repeat(76)).unwrap();
        for note in NOTES {
            writeln!(text, "- {note}").unwrap();
        }
        Report::from_parts(text,json!({"forms":forms,"state_definitions":total,"edge_selected_writes":self.writes,"duplicated_forms":count,"duplicated_edge_occurrences":duplicated,"recoverable_edge_occurrences":excess,"notes":NOTES})).write(path)
    }
}
