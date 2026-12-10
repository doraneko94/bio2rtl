use super::{Atom, Cover, Result, STAR, Set, literals, simplify};
use crate::{edge_model::frontend::console::blocks, semantic_ssa::Report};
use serde::Serialize;
use serde_json::json;
use std::{cmp::Reverse, fmt::Write, path::Path};

#[derive(Default, Serialize)]
struct Counts {
    raw_cubes: usize,
    raw_literal_uses: usize,
    simplified_cubes: usize,
    simplified_literal_uses: usize,
    cube_reduction_pct: f64,
    literal_reduction_pct: f64,
}
impl Counts {
    fn rates(&mut self) {
        fn reduction(raw: usize, reduced: usize) -> f64 {
            if raw == 0 {
                0.0
            } else {
                100.0 * (raw as f64 - reduced as f64) / raw as f64
            }
        }
        self.cube_reduction_pct = reduction(self.raw_cubes, self.simplified_cubes);
        self.literal_reduction_pct = reduction(self.raw_literal_uses, self.simplified_literal_uses);
    }
}
#[derive(Serialize)]
pub(super) struct Rule<'a> {
    register: &'a str,
    operation_kind: &'static str,
    occurrence_count: usize,
    exact_guard_occurrences: usize,
    #[serde(flatten)]
    counts: Counts,
    region_atoms: Set<String>,
    predicate_blocks: Set<usize>,
    simplified_terms: Vec<String>,
}
impl<'a> Rule<'a> {
    pub(super) fn new(
        register: &'a str,
        operation_kind: &'static str,
        occurrence_count: usize,
        exact_guard_occurrences: usize,
        atoms: &[Atom],
        raw: Cover,
    ) -> Self {
        let mut counts = Counts {
            raw_cubes: raw.len(),
            raw_literal_uses: raw.iter().map(|c| literals(c)).sum(),
            ..Counts::default()
        };
        let cover = simplify(raw);
        counts.simplified_cubes = cover.len();
        let mut region_atoms = Set::new();
        let mut predicate_blocks = Set::new();
        let mut terms = Vec::new();
        for c in cover {
            let mut labels = Vec::new();
            for (atom, value) in atoms.iter().zip(c).filter(|(_, v)| *v != STAR) {
                match atom {
                    Atom::Active(region) => {
                        region_atoms.insert((*region).to_owned());
                    }
                    Atom::Predicate(b) => {
                        predicate_blocks.insert(*b);
                    }
                }
                let label = atom.label();
                labels.push(if value == 0 {
                    format!("!{label}")
                } else {
                    label
                });
            }
            counts.simplified_literal_uses += labels.len();
            terms.push((
                labels.len(),
                if labels.is_empty() {
                    "1".into()
                } else {
                    labels.join(" & ")
                },
            ));
        }
        terms.sort_unstable();
        counts.rates();
        Self {
            register,
            operation_kind,
            occurrence_count,
            exact_guard_occurrences,
            counts,
            region_atoms,
            predicate_blocks,
            simplified_terms: terms.into_iter().map(|(_, t)| t).collect(),
        }
    }
    fn write(&self, text: &mut String) {
        let c = &self.counts;
        let regions = self
            .region_atoms
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(text,"{} :: {}\n  CFG occurrences     : {}\n  exact guard instances: {}\n  guard cubes         : {} -> {} ({:.2}% reduction)\n  literal uses        : {} -> {} ({:.2}% reduction)\n  active regions      : {}\n  remaining predicates: {}\n  simplified enable terms:",self.register,self.operation_kind,self.occurrence_count,self.exact_guard_occurrences,c.raw_cubes,c.simplified_cubes,c.cube_reduction_pct,c.raw_literal_uses,c.simplified_literal_uses,c.literal_reduction_pct,if regions.is_empty(){"-"}else{&regions},blocks(&self.predicate_blocks)).unwrap();
        for t in &self.simplified_terms {
            writeln!(text, "    {t}").unwrap();
        }
        text.push('\n');
    }
}
pub(super) fn write(rules: Vec<Rule>, path: &Path) -> Result<()> {
    const NOTES: [&str; 3] = [
        "Guards are exact symbolic reach guards grouped by identical state update expression.",
        "Simplification removes CFG path distinctions only by Boolean absorption and complementary-literal merging.",
        "PRED(BBxxx) atoms are still program-control predicates; this report measures path collapse before semantic predicate lowering.",
    ];
    let mut multi: Vec<_> = rules.iter().filter(|r| r.occurrence_count > 1).collect();
    multi.sort_by_key(|r| (Reverse(r.occurrence_count), r.register, r.operation_kind));
    let mut totals = Counts::default();
    let (mut occurrences, mut reductions, mut singles) = (0, 0, 0);
    for r in &multi {
        let c = &r.counts;
        totals.raw_cubes += c.raw_cubes;
        totals.raw_literal_uses += c.raw_literal_uses;
        totals.simplified_cubes += c.simplified_cubes;
        totals.simplified_literal_uses += c.simplified_literal_uses;
        occurrences += r.occurrence_count;
        reductions += usize::from(c.simplified_literal_uses < c.raw_literal_uses);
        singles += usize::from(c.simplified_cubes == 1);
    }
    totals.rates();
    let mut text = format!(
        "CPU PATH -> HARDWARE ENABLE DIAGNOSTIC\n{}\nmulti-path hardware rules       : {}\nCFG-selected occurrences        : {occurrences}\nraw exact guard cubes           : {}\nsimplified guard cubes          : {}\ncube reduction                  : {:.2}%\nraw guard literal uses          : {}\nsimplified guard literal uses   : {}\nliteral reduction               : {:.2}%\nrules with guard reduction      : {reductions}\nrules collapsed to one cube     : {singles}\n\nPer hardware update rule\n{}\n",
        "=".repeat(76),
        multi.len(),
        totals.raw_cubes,
        totals.simplified_cubes,
        totals.cube_reduction_pct,
        totals.raw_literal_uses,
        totals.simplified_literal_uses,
        totals.literal_reduction_pct,
        "-".repeat(76)
    );
    for r in &multi {
        r.write(&mut text);
    }
    writeln!(text, "Notes\n{}", "-".repeat(76)).unwrap();
    for n in NOTES {
        writeln!(text, "- {n}").unwrap();
    }
    let mut data = json!(totals);
    let fields = data.as_object_mut().unwrap();
    fields.insert("multi_path_rules".into(), json!(multi.len()));
    fields.insert("multi_path_occurrences".into(), json!(occurrences));
    fields.insert("rules_with_reduction".into(), json!(reductions));
    fields.insert("rules_collapsed_to_one_cube".into(), json!(singles));
    fields.insert("notes".into(), json!(NOTES));
    fields.insert("rules".into(), json!(rules));
    Report::from_parts(text, data).write(path)
}
