//! Count final register values on simple paths between sampling boundaries.
use super::{Design, Graph, Map, Result, Set};
use crate::{edge_model::Expr, semantic_ssa::Report};
use num_bigint::BigInt;
use num_traits::{One, Zero};
use serde_json::{Number, json};
use std::{fmt::Write, path::Path};

const NOTES: [&str; 3] = [
    "All semantic-region paths are evaluated to their boundary persistent-state outcomes.",
    "A boolean candidate has only HOLD or CONST(0/1) outcomes at every semantic boundary; with reset-zero this is an inductive <=1 invariant.",
    "No path-guard simplification is assumed for this proof.",
];

enum Outcome<'a> {
    Hold,
    Constant(BigInt),
    Copy(&'a str),
    Complex(&'static str),
}
impl<'a> Outcome<'a> {
    fn new(family: &str, expr: &'a Expr) -> Result<Self> {
        Ok(match expr {
            Expr::State { state_family } if state_family == family => Self::Hold,
            Expr::Const { value } => Self::Constant(
                value
                    .to_string()
                    .parse()
                    .map_err(|_| format!("invalid integer {value}"))?,
            ),
            Expr::State { state_family } => Self::Copy(state_family),
            Expr::Op { .. } => Self::Complex("OP"),
            Expr::Semantic { .. } => Self::Complex("SEMANTIC"),
            Expr::Gpio { .. } => Self::Complex("GPIO"),
        })
    }
}

struct Row<'a> {
    family: &'a str,
    width: &'a num_bigint::BigUint,
    nonholds: usize,
    constants: Set<BigInt>,
    copies: Set<&'a str>,
    tags: Set<&'static str>,
}
impl<'a> Row<'a> {
    fn observe(&mut self, outcome: &Outcome<'a>) {
        match outcome {
            Outcome::Hold => return,
            Outcome::Constant(n) => {
                self.constants.insert(n.clone());
            }
            Outcome::Copy(f) => {
                self.copies.insert(f);
            }
            Outcome::Complex(t) => {
                self.tags.insert(t);
            }
        }
        self.nonholds += 1;
    }
    fn constant_zero(&self) -> bool {
        self.copies.is_empty() && self.tags.is_empty() && self.constants.iter().all(Zero::is_zero)
    }
    fn boolean(&self) -> bool {
        !self.width.is_one()
            && self.copies.is_empty()
            && self.tags.is_empty()
            && self.constants.iter().all(|v| v.is_zero() || v.is_one())
    }
}
pub(crate) struct Ranges<'a> {
    paths: usize,
    rows: Vec<Row<'a>>,
}

impl Design<'_> {
    pub(crate) fn boundary_ranges(&self) -> Result<Ranges<'_>> {
        let mut rows = Vec::new();
        let mut indices = Map::new();
        for (family, width) in &self.widths {
            indices.insert(family.as_str(), rows.len());
            rows.push(Row {
                family,
                width,
                nonholds: 0,
                constants: Set::new(),
                copies: Set::new(),
                tags: Set::new(),
            });
        }
        let mut assignments = Map::new();
        for (&edge, writes) in &self.writes {
            let mut items = Vec::new();
            for w in writes {
                let expr = w.expression.as_ref().ok_or("missing edge expression")?;
                items.push((indices[w.family.as_str()], Outcome::new(&w.family, expr)?));
            }
            assignments.insert(edge, items);
        }

        let mut paths = 0;
        let mut last = vec![None; rows.len()];
        let mut touched = Vec::new();
        for graph in &self.graphs {
            let priorities = graph.boundary_priorities(graph.return_depths().as_ref());
            let complete = graph.region.visit_paths(200_000, |_, edges| {
                paths += 1;
                for e in edges {
                    let key = (e.source, e.target);
                    let Some(items) = assignments.get(&key) else {
                        continue;
                    };
                    let rank = priorities[&key];
                    for (id, outcome) in items {
                        if last[*id].is_none() {
                            touched.push(*id);
                        }
                        if last[*id].is_none_or(|(prior, _)| rank >= prior) {
                            last[*id] = Some((rank, outcome));
                        }
                    }
                }
                for id in touched.drain(..) {
                    rows[id].observe(last[id].take().unwrap().1);
                }
            });
            if !complete {
                return Err(format!("{}: path enumeration truncated", graph.region.name));
            }
        }
        Ok(Ranges { paths, rows })
    }
}
impl Graph<'_> {
    pub(super) fn return_depths(&self) -> Option<Map<usize, usize>> {
        if !self
            .region
            .exit_samples
            .contains(&self.region.start_sample?)
        {
            return None;
        }
        let internal = self.blocks.iter().copied().collect();
        Some(self.region.depths(self.entry, &internal, true).0)
    }
    pub(super) fn boundary_priorities(
        &self,
        depths: Option<&Map<usize, usize>>,
    ) -> Map<(usize, usize), usize> {
        let mut ordered;
        let edges = if let Some(depths) = depths {
            ordered = self.edges.clone();
            ordered.sort_by_key(|e| (depths.get(&e.source).copied().unwrap_or(1_000_000_000), *e));
            &ordered
        } else {
            &self.edges
        };
        edges
            .iter()
            .enumerate()
            .map(|(i, e)| ((e.source, e.target), i))
            .collect()
    }
}

fn names<'a>(values: impl IntoIterator<Item = &'a str>) -> String {
    let text = values.into_iter().collect::<Vec<_>>().join(", ");
    if text.is_empty() { "-".into() } else { text }
}
impl<'a> Ranges<'a> {
    pub(crate) fn zero_families(&self) -> Set<&'a str> {
        self.rows
            .iter()
            .filter(|r| r.constant_zero())
            .map(|r| r.family)
            .collect()
    }
    pub(crate) fn write(&self, path: &Path) -> Result<()> {
        let booleans: Vec<_> = self
            .rows
            .iter()
            .filter(|r| r.boolean())
            .map(|r| r.family)
            .collect();
        let mut text = format!(
            "SEMANTIC-BOUNDARY RANGE / BOOLEAN-STATE PROOF\n{}\npaths checked      : {}\nboolean candidates : {}\n  {}\n\n",
            "=".repeat(78),
            self.paths,
            booleans.len(),
            names(booleans.iter().copied())
        );
        let mut rows = Vec::new();
        for r in &self.rows {
            let values: Vec<_> = r.constants.iter().map(ToString::to_string).collect();
            let numbers = values
                .iter()
                .map(|v| v.parse::<Number>())
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let width = r
                .width
                .to_string()
                .parse::<Number>()
                .map_err(|e| e.to_string())?;
            let holds = self.paths - r.nonholds;
            let zero = r.constant_zero();
            let boolean = r.boolean();
            rows.push(json!({"register":r.family,"width":width,"path_outcomes":self.paths,"const_values":numbers,"hold_count":holds,"copy_sources":r.copies,"complex_tags":r.tags,"boolean_candidate":boolean,"constant_zero_candidate":zero}));
            if !r.width.is_one() {
                let proof = if zero {
                    "CONST-ZERO-PROOF"
                } else if boolean {
                    "BOOLEAN-PROOF"
                } else {
                    "-"
                };
                let consts = if values.is_empty() {
                    "-".into()
                } else {
                    format!("[{}]", values.join(", "))
                };
                writeln!(text,"{} [{} bit] {proof}\n  const values : {consts}\n  hold outcomes: {holds}\n  copy sources : {}\n  complex tags : {}\n",r.family,r.width,names(r.copies.iter().copied()),names(r.tags.iter().copied())).unwrap();
            }
        }
        writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
        for note in NOTES {
            writeln!(text, "- {note}").unwrap();
        }
        Report {text, data:json!({"rows":rows,"total_paths":self.paths,"boolean_candidates":booleans,"notes":NOTES})}.write(path)
    }
}
