//! Match the existing public decision graph diagnostics and their JSON sidecars.
mod core;
use super::{
    Decisions, Map, Report, Result, Set, ordered,
    reduce::{Conflict, CubesDag, Dag, Trie},
};
use crate::event_relation::quoted_name;
use serde_json::json;
use std::fmt::Write;
fn notes(text: &mut String, lines: &[&str]) {
    writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
    for line in lines {
        writeln!(text, "- {line}").unwrap();
    }
}
fn assignment_list(c: &Conflict) -> String {
    let pairs = c
        .common_assignments
        .iter()
        .map(|(p, v)| {
            format!(
                "({}, {})",
                quoted_name(p),
                if *v { "True" } else { "False" }
            )
        })
        .collect::<Vec<_>>();
    format!("[{}]", pairs.join(", "))
}
fn pred_list(c: &Conflict, limit: usize) -> String {
    format!(
        "[{}]",
        c.remaining_predicates
            .iter()
            .take(limit)
            .map(|p| quoted_name(p))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
impl Decisions<'_> {
    pub(in crate::semantic_ssa) fn decision_report(&self) -> Result<Report> {
        self.complete(
            "event-vector decision path enumeration truncated",
            "decision-DAG path enumeration truncated",
        )?;
        const NOTES: [&str; 4] = [
            "Each event vector is reduced independently after event-implied branch predicates are removed.",
            "Decision nodes are keyed only by normalized hardware predicates; BB/reach/edge identity is absent.",
            "Identical sub-decisions and identical outcomes are hash-consed; a node whose true/false children are identical is eliminated.",
            "Any cube overlap that cannot be distinguished by normalized predicates is reported as a conflict rather than guessed.",
        ];
        let mut rows = Vec::new();
        let mut details = String::new();
        let mut keys = Set::new();
        let (mut cpu, mut fused, mut outs, mut tests, mut nodes, mut leaves, mut conf) =
            (0, 0, 0, 0, 0, 0, 0);
        for (ev, g) in ordered(&self.vectors) {
            let constants = g.constants();
            let n = g.software;
            let f = g.traces.len();
            let o = g.traces.iter().map(|(_, o)| o).collect::<Set<_>>().len();
            let raw: usize = g.traces.iter().map(|(seq, _)| seq.len()).sum();
            let used: Set<_> = g
                .traces
                .iter()
                .flat_map(|(seq, _)| seq.iter().map(|l| l.0))
                .filter(|p| !constants.contains(p))
                .collect();
            let dag = CubesDag::new(g, constants, &self.keys, false);
            let (nc, lc, cc) = dag.counts();
            let rem = used.len();
            let implied = constants.len();
            writeln!(details,"{}\n  software paths          : {n}\n  physical outcomes       : {o}\n  raw branch tests        : {raw}\n  event-implied predicates: {implied}\n  remaining predicates    : {rem}\n  reduced decision nodes  : {nc}\n  leaf nodes              : {lc}\n  unresolved conflicts    : {cc}",ev.join("+")).unwrap();
            for c in dag.examples.iter().take(3) {
                writeln!(
                    details,
                    "    conflict: outcomes={} items={} common={} remaining={}",
                    c.outcomes,
                    c.items,
                    assignment_list(c),
                    pred_list(c, usize::MAX)
                )
                .unwrap();
            }
            details.push('\n');
            rows.push(json!({"events":ev,"software_paths":n,"fused_paths":f,"physical_outcomes":o,"raw_branch_tests":raw,"event_implied_predicates":implied,"remaining_predicates":rem,"decision_nodes":nc,"leaf_nodes":lc,"unresolved_conflicts":cc,"conflict_examples":dag.examples}));
            keys.extend(used);
            cpu += n;
            fused += f;
            outs += o;
            tests += raw;
            nodes += nc;
            leaves += lc;
            conf += cc;
        }
        let mut text = format!(
            "EVENT-VECTOR REDUCED HARDWARE DECISION DAG\n{}\nevent vectors             : {}\nCPU paths                 : {cpu}\nfused paths               : {fused}\nphysical outcomes          : {outs}\nraw branch-test occurrences: {tests}\nnormalized predicates      : {}\nreduced decision nodes     : {nodes}\nreduced leaf nodes         : {leaves}\nunresolved conflicts       : {conf}\n\nVectors\n{}\n{details}",
            "=".repeat(78),
            rows.len(),
            keys.len(),
            "-".repeat(78)
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"event_vectors":rows.len(),"cpu_paths":cpu,"fused_paths":fused,"physical_outcomes":outs,"raw_branch_tests":tests,"normalized_predicates":keys.len(),"reduced_decision_nodes":nodes,"reduced_leaf_nodes":leaves,"unresolved_conflicts":conf,"rows":rows,"notes":NOTES}),
        ))
    }
    pub(in crate::semantic_ssa) fn sequence_report(
        &self,
        roles: &[(&str, &str)],
    ) -> Result<Report> {
        self.complete(
            "event-vector decision path enumeration truncated",
            "sequence-DAG path enumeration truncated",
        )?;
        const NOTES: [&str; 3] = [
            "Predicates are normalized hardware expressions; BB/reach/edge identity is not part of the DAG key.",
            "Unlike unordered path cubes, the sequence DAG preserves whether a later predicate is conditionally evaluated.",
            "Identical suffix subgraphs are hash-consed across each event vector.",
        ];
        let categories: Vec<_> = self
            .keys
            .iter()
            .map(|p| {
                if p.contains("HW_STATE") {
                    "SEMANTIC_CONTROL"
                } else if roles
                    .iter()
                    .any(|(r, k)| matches!(*k, "UP_COUNTER" | "DOWN_COUNTER") && p.contains(r))
                {
                    "COUNTER"
                } else if roles
                    .iter()
                    .any(|(r, k)| *k == "SHIFT_REGISTER" && p.contains(r))
                {
                    "SHIFT_DATAPATH"
                } else if p.contains("GPIO_") {
                    "GPIO_LEVEL"
                } else if p.contains("STATE") {
                    "PHYSICAL_CONTROL"
                } else {
                    "OTHER"
                }
            })
            .collect();
        let mut rows = Vec::new();
        let mut details = String::new();
        let mut cats: Map<_, usize> = Map::new();
        let mut used = Set::new();
        let mut allouts = Set::new();
        let (mut cpu, mut fused, mut raw, mut tries, mut nodes, mut leaves, mut conflicts) =
            (0, 0, 0, 0, 0, 0, 0);
        for (ev, g) in ordered(&self.vectors) {
            let constants = g.constants();
            let mut tree = Trie::new();
            let mut outcomes = Set::new();
            for (seq, out) in &g.traces {
                outcomes.insert(*out);
                tree.insert(
                    seq.iter()
                        .copied()
                        .filter(|(p, _)| !constants.contains(p))
                        .inspect(|(p, _)| {
                            raw += 1;
                            used.insert(*p);
                            *cats.entry(categories[*p]).or_default() += 1;
                        }),
                    *out,
                );
            }
            let mut dag = Dag::default();
            tree.reduce(&self.keys, &mut dag, false)?;
            let (n, t, l, c) = (dag.nodes.len(), tree.len(), dag.leaves.len(), dag.conflicts);
            let f = g.traces.len();
            let o = outcomes.len();
            writeln!(details,"{}\n  paths/reduced nodes: {f} / {n}\n  outcomes           : {o}\n  sequence conflicts : {c}\n",ev.join("+")).unwrap();
            rows.push(json!({"events":ev,"software_paths":g.software,"fused_paths":f,"outcomes":o,"trie_nodes":t,"reduced_suffix_nodes":n,"leaves":l,"sequence_conflicts":c,"event_implied_predicates":constants.len()}));
            cpu += g.software;
            fused += f;
            tries += t;
            nodes += n;
            leaves += l;
            conflicts += c;
            allouts.extend(outcomes);
        }
        let mut text = format!(
            "EVENT-VECTOR ORDERED HARDWARE DECISION DAG\n{}\nevent vectors          : {}\nCPU paths              : {cpu}\nfused paths            : {fused}\ncomplete outcomes       : {}\nnormalized predicates  : {}\nraw test occurrences   : {raw}\ntrie nodes             : {tries}\nreduced suffix nodes    : {nodes}\nleaves                 : {leaves}\nsequence conflicts     : {conflicts}\n\nPredicate-use categories\n{}\n",
            "=".repeat(78),
            rows.len(),
            allouts.len(),
            used.len(),
            "-".repeat(78)
        );
        for (cat, n) in &cats {
            writeln!(text, "{cat:20}: {n}").unwrap();
        }
        text.push('\n');
        text.push_str(&details);
        Ok(Report::from_parts(
            text,
            json!({"event_vectors":rows.len(),"cpu_paths":cpu,"fused_paths":fused,"complete_outcomes":allouts.len(),"normalized_predicates":used.len(),"raw_test_occurrences":raw,"trie_nodes":tries,"reduced_suffix_nodes":nodes,"leaves":leaves,"sequence_conflicts":conflicts,"rows":rows,"predicate_categories":cats,"notes":NOTES}),
        ))
    }
}
