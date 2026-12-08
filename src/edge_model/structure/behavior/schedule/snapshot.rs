//! Recognize registers sampled from a common source and the priority tests that read them.
mod canonical;
use super::{
    Map, Report, Set,
    locations::{Edge, Edges},
};
use crate::edge_model::{Expr, Write, physical::Physical};
use serde::Serialize;
use serde_json::{Number, json};
use std::fmt::Write as _;

#[derive(Serialize)]
struct Cluster<'a> {
    source_family: &'a str,
    source_width: Number,
    member_families: Vec<&'a str>,
    member_widths: Map<&'a str, u64>,
    copy_edges: Vec<String>,
    copied_members_per_edge: Map<String, Vec<&'a str>>,
    members_used_in_control: usize,
    total_control_predicate_uses: usize,
    evidence: Vec<String>,
}
fn edge_name((a, b): Edge) -> String {
    format!("BB{a:03}->BB{b:03}")
}
fn clusters<'a>(physical: &'a Physical, updates: &'a [Write]) -> Vec<Cluster<'a>> {
    let families: Map<_, _> = physical
        .families
        .iter()
        .map(|f| (f.family.as_str(), f))
        .collect();
    let mut copies: Map<_, Map<_, Vec<_>>> = Map::new();
    for w in updates {
        if w.kind == "STATE_COPY"
            && let Some(Expr::State { state_family }) = &w.expression
            && w.family != *state_family
            && families
                .get(w.family.as_str())
                .is_some_and(|f| f.width.as_u64().is_some_and(|n| n <= 2))
        {
            copies
                .entry(state_family.as_str())
                .or_default()
                .entry((w.source_block, w.target_block))
                .or_default()
                .push(w.family.as_str());
        }
    }
    let mut found = Vec::new();
    for (source, edges) in copies {
        let members: Set<_> = edges.values().flatten().copied().collect();
        if members.len() < 3 {
            continue;
        }
        let widths: Map<_, _> = members
            .iter()
            .map(|&m| (m, families[m].width.as_u64().unwrap()))
            .collect();
        let uses: usize = members
            .iter()
            .map(|m| families[*m].branch_predicate_count)
            .sum();
        let used = members
            .iter()
            .filter(|m| families[**m].branch_predicate_count > 0)
            .count();
        let copied: Map<_, _> = edges
            .into_iter()
            .map(|(e, mut names)| {
                names.sort_unstable();
                (edge_name(e), names)
            })
            .collect();
        let evidence = vec![
            format!(
                "one persistent source is copied into {} small state families",
                members.len()
            ),
            format!(
                "{} destination state bits participate in the snapshot cluster",
                widths.values().sum::<u64>()
            ),
            format!("{used} cluster members are used by branch predicates"),
        ];
        found.push(Cluster {
            source_family: source,
            source_width: families
                .get(source)
                .map_or_else(|| 0.into(), |f| f.width.clone()),
            member_families: members.into_iter().collect(),
            member_widths: widths,
            copy_edges: copied.keys().cloned().collect(),
            copied_members_per_edge: copied,
            members_used_in_control: used,
            total_control_predicate_uses: uses,
            evidence,
        });
    }
    found
}
#[derive(Clone, Copy)]
struct Test<'a> {
    block: usize,
    family: &'a str,
    level: Option<bool>,
    text: &'a str,
}
#[derive(Serialize)]
struct Chain<'a> {
    cluster_source: &'a str,
    families: Vec<&'a str>,
    branch_blocks: Set<usize>,
    literal_occurrences: Map<&'a str, usize>,
    zero_prefix_occurrences: Map<&'a str, usize>,
    terminal_true_occurrences: Map<&'a str, usize>,
    contexts_with_2_or_more_members: usize,
    contexts_with_3_or_more_members: usize,
    max_members_in_context: usize,
    total_cluster_literals: usize,
    distinct_cluster_guard_signatures: usize,
    prefix_like_contexts: usize,
    prefix_like_fraction: f64,
    evidence: Vec<String>,
}
type Contexts<'a> = Vec<(Edge, Vec<Test<'a>>)>;
impl<'a> Chain<'a> {
    fn new(cluster: &Cluster<'a>, contexts: &Contexts<'a>) -> Self {
        let mut occurrences: Map<_, _> = cluster.member_families.iter().map(|&m| (m, 0)).collect();
        let mut zeros = occurrences.clone();
        let mut ones = occurrences.clone();
        let mut first = Map::new();
        let mut blocks = Set::new();
        let mut signatures = Set::new();
        let (mut two, mut three, mut max, mut total, mut prefix) = (0, 0, 0, 0, 0);
        for (_, local) in contexts {
            let mut members = Set::new();
            for l in local {
                *occurrences.get_mut(l.family).unwrap() += 1;
                members.insert(l.family);
                blocks.insert(l.block);
                first
                    .entry(l.family)
                    .and_modify(|b: &mut usize| *b = (*b).min(l.block))
                    .or_insert(l.block);
                match l.level {
                    Some(false) => *zeros.get_mut(l.family).unwrap() += 1,
                    Some(true) => *ones.get_mut(l.family).unwrap() += 1,
                    None => {}
                }
            }
            total += local.len();
            let count = members.len();
            max = max.max(count);
            two += usize::from(count >= 2);
            three += usize::from(count >= 3);
            if count >= 2
                && local
                    .iter()
                    .position(|l| l.level == Some(true))
                    .is_none_or(|i| local[..i].iter().all(|l| l.level == Some(false)))
            {
                prefix += 1;
            }
            signatures.insert(local.iter().map(|l| l.text).collect::<Vec<_>>());
        }
        let mut families = cluster.member_families.clone();
        families.sort_by_key(|m| first.get(m).copied().unwrap_or(1_000_000_000));
        Self {
            cluster_source: cluster.source_family,
            families,
            branch_blocks: blocks,
            literal_occurrences: occurrences,
            zero_prefix_occurrences: zeros,
            terminal_true_occurrences: ones,
            contexts_with_2_or_more_members: two,
            contexts_with_3_or_more_members: three,
            max_members_in_context: max,
            total_cluster_literals: total,
            distinct_cluster_guard_signatures: signatures.len(),
            prefix_like_contexts: prefix,
            prefix_like_fraction: prefix as f64 / two.max(1) as f64,
            evidence: vec![
                format!("cluster members appear in {two} write contexts with >=2 members"),
                format!("{three} contexts contain >=3 cluster members"),
                format!("maximum of {max} cluster members are tested in one write context"),
                format!("{prefix}/{two} multi-member contexts have priority-prefix-like polarity"),
            ],
        }
    }
}
pub(super) struct Snapshots<'a> {
    clusters: Vec<Cluster<'a>>,
    chains: Vec<Chain<'a>>,
    contexts: Vec<Contexts<'a>>,
    guarded: usize,
    physical_literals: usize,
}
impl<'a> Snapshots<'a> {
    pub(super) fn new(physical: &'a Physical, updates: &'a [Write], edges: &'a Edges<'a>) -> Self {
        let clusters = clusters(physical, updates);
        let mut indices: Map<_, Vec<_>> = Map::new();
        for (index, c) in clusters.iter().enumerate() {
            for m in &c.member_families {
                indices.entry(*m).or_default().push(index);
            }
        }
        let mut contexts = vec![Contexts::new(); clusters.len()];
        let (mut guarded, mut physical_literals) = (0, 0);
        for ((_, edge), f) in edges {
            let mut by_cluster: Map<_, Vec<_>> = Map::new();
            for l in f.required.iter().filter(|l| l.residual) {
                let (kind, text) = l.parts();
                if kind != "PHYSICAL_STATE" {
                    continue;
                }
                physical_literals += 1;
                let Some((_, tail)) = text.split_once("STATE(") else {
                    continue;
                };
                let Some((family, _)) = tail.split_once(')') else {
                    continue;
                };
                let level = if text.ends_with("=0") {
                    Some(false)
                } else if text.ends_with("=1") {
                    Some(true)
                } else {
                    None
                };
                for &idx in indices.get(family).into_iter().flatten() {
                    by_cluster.entry(idx).or_default().push(Test {
                        block: l.block,
                        family,
                        level,
                        text,
                    });
                }
            }
            guarded += usize::from(!by_cluster.is_empty());
            for (i, tests) in by_cluster {
                contexts[i].push((*edge, tests));
            }
        }
        let chains = clusters
            .iter()
            .zip(&contexts)
            .map(|(c, x)| Chain::new(c, x))
            .collect();
        Self {
            clusters,
            chains,
            contexts,
            guarded,
            physical_literals,
        }
    }
    pub(super) fn canonical(&self) -> Report {
        // As in Python's max(), keep the first cluster on a tie.
        let best = self
            .chains
            .iter()
            .enumerate()
            .max_by_key(|(i, c)| (c.total_cluster_literals, std::cmp::Reverse(*i)));
        canonical::report(best.map(|(i, chain)| (chain, &self.contexts[i])))
    }
    pub(super) fn report(&self) -> Report {
        const NOTES: [&str; 4] = [
            "Snapshot clusters are inferred only from common STATE_COPY sources into >=3 small persistent families; stack offsets and protocol names are not used.",
            "Guard-chain analysis is diagnostic-only and does not claim that cluster members are logically equivalent or mutually exclusive.",
            "Prefix-like polarity is evidence for priority/control-phase decoding, not proof that destination FFs can be removed.",
            "Generated RTL is not modified by this analysis.",
        ];
        let bits: u64 = self
            .clusters
            .iter()
            .flat_map(|c| c.member_widths.values())
            .sum();
        let literals: usize = self.chains.iter().map(|c| c.total_cluster_literals).sum();
        let fraction = literals as f64 / self.physical_literals.max(1) as f64;
        let mut text = format!(
            "CONTROL SNAPSHOT / PHASE-CHAIN DIAGNOSTIC\n{}\ncandidate snapshot clusters      : {}\ncandidate snapshot destination bits: {bits}\nwrite contexts with cluster guards: {}\ncluster physical guard literals   : {literals}\nshare of physical guard literals  : {:.2}%\n\n",
            "=".repeat(78),
            self.clusters.len(),
            self.guarded,
            100.0 * fraction
        );
        for (i, (c, k)) in self.clusters.iter().zip(&self.chains).enumerate() {
            writeln!(text,"CLUSTER {}\n{}\ncommon source       : {} [{} bit]\ndestination members : {}\ndestination bits    : {}\nmembers used control: {}/{}\ncontrol predicate uses: {}\ncopy edges:",i+1,"-".repeat(78),c.source_family,c.source_width,c.member_families.join(", "),c.member_widths.values().sum::<u64>(),c.members_used_in_control,c.member_families.len(),c.total_control_predicate_uses).unwrap();
            for (edge, members) in &c.copied_members_per_edge {
                writeln!(text, "  {edge}: {}", members.join(", ")).unwrap();
            }
            text.push_str("guard-chain order (by first branch block):\n");
            for m in &k.families {
                writeln!(
                    text,
                    "  {m:28} uses={:3} zero={:3} one={:3}",
                    k.literal_occurrences[m],
                    k.zero_prefix_occurrences[m],
                    k.terminal_true_occurrences[m]
                )
                .unwrap();
            }
            let blocks = k
                .branch_blocks
                .iter()
                .map(|b| format!("BB{b:03}"))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(text,"branch blocks          : {blocks}\ncontexts >=2 members   : {}\ncontexts >=3 members   : {}\nmax members/context    : {}\ncluster guard literals : {}\ndistinct guard signatures: {}\npriority-prefix-like   : {}/{} ({:.2}%)\nevidence:",k.contexts_with_2_or_more_members,k.contexts_with_3_or_more_members,k.max_members_in_context,k.total_cluster_literals,k.distinct_cluster_guard_signatures,k.prefix_like_contexts,k.contexts_with_2_or_more_members,100.0*k.prefix_like_fraction).unwrap();
            for n in c.evidence.iter().chain(&k.evidence) {
                writeln!(text, "  - {n}").unwrap();
            }
            text.push('\n');
        }
        write_notes(&mut text, &NOTES);
        Report::from_parts(
            text,
            json!({"snapshot_clusters":self.clusters,"guard_chains":self.chains,"candidate_snapshot_clusters":self.clusters.len(),"candidate_snapshot_bits":bits,"cluster_guard_literals":literals,"cluster_guard_literal_fraction_of_physical":fraction,"contexts_with_cluster_guards":self.guarded,"notes":NOTES}),
        )
    }
}
fn write_notes(text: &mut String, notes: &[&str]) {
    writeln!(text, "NOTES\n{}", "-".repeat(78)).unwrap();
    for n in notes {
        writeln!(text, "- {n}").unwrap();
    }
}
