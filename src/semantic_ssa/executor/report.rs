//! Reduce the ordered predicate traces and render the two stage-00 executor outputs.
use super::{Context, Map, Node, Output, Report, Set, Symbol, Transition, expression::node_repr};
use serde_json::{Value, json};
use std::fmt::Write;
type Decision = (String, bool);
#[derive(Default)]
struct Trie<'a> {
    next: Map<&'a Decision, Trie<'a>>,
    outputs: Set<&'a Output>,
}
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
enum Reduced {
    Leaf(usize),
    Branch(usize),
}
type BranchKey<'a> = (Vec<(&'a Decision, Reduced)>, Set<&'a Output>);
#[derive(Default)]
struct Dag<'a> {
    nodes: Map<BranchKey<'a>, usize>,
    leaves: Map<Set<&'a Output>, usize>,
    conflicts: usize,
}
impl<'a> Dag<'a> {
    fn reduce(&mut self, trie: Trie<'a>) -> Reduced {
        if trie.next.is_empty() {
            if trie.outputs.len() != 1 {
                self.conflicts += 1
            }
            let id = self.leaves.len();
            return Reduced::Leaf(*self.leaves.entry(trie.outputs).or_insert(id));
        }
        let children = trie
            .next
            .into_iter()
            .map(|(label, ch)| (label, self.reduce(ch)))
            .collect();
        let id = self.nodes.len();
        Reduced::Branch(*self.nodes.entry((children, trie.outputs)).or_insert(id))
    }
}
fn group(events: &[String], items: &[&Transition]) -> Value {
    let mut observations: Map<&str, (usize, u8)> = Map::new();
    for t in items {
        let mut seen = Set::new();
        for (p, level) in &t.predicates {
            let (present, levels) = observations.entry(p.as_str()).or_default();
            if seen.insert(p) {
                *present += 1
            }
            *levels |= 1 << u8::from(*level);
        }
    }
    let implied: Set<_> = observations
        .into_iter()
        .filter(|(_, (n, vs))| *n == items.len() && vs.count_ones() == 1)
        .map(|(name, _)| name)
        .collect();
    let mut root = Trie::default();
    for t in items {
        let mut cur = &mut root;
        for label in &t.predicates {
            if !implied.contains(label.0.as_str()) {
                cur = cur.next.entry(label).or_default()
            }
        }
        cur.outputs.insert(&t.output);
    }
    let mut dag = Dag::default();
    dag.reduce(root);
    json!({"events":events,"transitions":items.len(),
        "physical_outcomes":items.iter().map(|t|&t.output.physical).collect::<Set<_>>().len(),
        "complete_outcomes":items.iter().map(|t|&t.output).collect::<Set<_>>().len(),
        "max_predicates":items.iter().map(|t|t.predicates.len()).max().unwrap_or(0),
        "decision_nodes":dag.nodes.len(),"leaves":dag.leaves.len(),"conflicts":dag.conflicts,
        "event_implied_predicates":implied.len(),"all_hold":items.iter().all(|t|t.output.physical.iter().all(|(n,v)| matches!(v,Symbol::State(f) if f==n)))})
}
fn transition(i: usize, t: &Transition) -> Value {
    let outcomes = |o: &super::Outcome| {
        o.iter()
            .map(|(f, v)| json!({"state":f,"expr":v.json()}))
            .collect::<Vec<_>>()
    };
    json!({"transition_id":format!("T{i:03}"),"terminal_completion":t.terminal,"events":t.events,
        "constraints":t.predicates.iter().map(|(p,level)|json!({"predicate":p,"polarity":level})).collect::<Vec<_>>(),
        "physical_outcome":outcomes(&t.output.physical),"semantic_outcome":outcomes(&t.output.semantic),
        "gpio_effects":t.output.effects.iter().map(|(kind,e)|json!({"kind":kind,"expression":e})).collect::<Vec<_>>()})
}

pub(super) fn finish(ctx: Context<'_>) -> Report {
    let ts = &ctx.transitions;
    let mut groups: Map<&[String], Vec<&Transition>> = Map::new();
    let (mut cfg, mut residual, mut muxes) = (0, Set::new(), Set::new());
    for t in ts {
        groups.entry(&t.events).or_default().push(t);
        for (p, _) in &t.predicates {
            cfg += usize::from(["BB", "reach_", "edge_"].iter().any(|s| p.contains(s)));
            if p.contains("NORMALIZATION_RESIDUAL") {
                residual.insert(p);
            }
            if p.contains("UNRESOLVED_VALUE_MUX") {
                muxes.insert(p);
            }
        }
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|(a, items), (b, others)| others.len().cmp(&items.len()).then(a.cmp(b)));
    let rows: Vec<_> = groups.iter().map(|(ev, items)| group(ev, items)).collect();
    let total = |key: &str| {
        rows.iter()
            .map(|r| r[key].as_u64().expect("count"))
            .sum::<u64>()
    };
    let mut promoted: Vec<_> = ctx.resolver.promoted.iter().collect();
    promoted.sort_by_key(|(_, n)| *n);
    let mut phi = Vec::new();
    for (&id, n) in promoted {
        let Node::Phi {
            phi_block,
            phi_inputs,
        } = &ctx.model.nodes[id]
        else {
            unreachable!()
        };
        phi.push(json!({"state":n,"phi_block":phi_block,"incoming":phi_inputs.len(),"expr":node_repr(ctx.model,id)}));
    }
    let mut unresolved: Vec<_> = ctx
        .counts
        .unresolved
        .into_iter()
        .map(|(b, n)| (format!("BB{b:03}"), n))
        .collect();
    unresolved.sort_by(|(a, x), (b, y)| y.cmp(x).then(a.cmp(b)));
    let examples: Vec<_> = muxes.iter().take(20).collect();
    let notes = [
        "CFG branch combinations are not enumerated ahead of time.",
        "Transition-local state definitions are symbolically executed before each branch.",
        "Constant-infeasible branches are discarded at the branch site.",
        "Transparent GPIO sample barriers are fused into the same macro-step.",
    ];
    let data = json!({
        "completed_transitions":ts.len(),"pruned_constant_edges":ctx.counts.constants,
        "pruned_constraint_edges":ctx.counts.contradictions,"explored_symbolic_states":ctx.counts.explored,
        "event_classes":rows.len(),"physical_outcomes":ts.iter().map(|t|&t.output.physical).collect::<Set<_>>().len(),
        "complete_outcomes":ts.iter().map(|t|&t.output).collect::<Set<_>>().len(),"ordered_decision_nodes":total("decision_nodes"),
        "ordered_leaf_nodes":total("leaves"),"sequence_conflicts":total("conflicts"),"cfg_identity_tokens":cfg,
        "normalization_residuals":residual.len(),"unresolved_value_muxes":muxes.len(),"unresolved_mux_examples":examples,
        "unresolved_mux_blocks":unresolved.iter().cloned().collect::<Map<_,_>>(),"transition_phi_states":phi.len(),
        "transition_phi_state_rows":phi,"transition_rows":ts.iter().enumerate().map(|(i,t)|transition(i,t)).collect::<Vec<_>>(),
        "rows":rows,"notes":notes
    });
    let mut text = format!(
        "FEASIBILITY-AWARE SYMBOLIC HARDWARE EXECUTOR\n{}\n",
        "=".repeat(78)
    );
    for (label, key) in [
        ("completed transitions", "completed_transitions"),
        ("explored symbolic states", "explored_symbolic_states"),
        ("constant edges pruned", "pruned_constant_edges"),
        ("constraint edges pruned", "pruned_constraint_edges"),
        ("hardware event classes", "event_classes"),
        ("physical outcomes", "physical_outcomes"),
        ("complete observable outcomes", "complete_outcomes"),
        ("ordered decision nodes", "ordered_decision_nodes"),
        ("ordered leaf nodes", "ordered_leaf_nodes"),
        ("sequence conflicts", "sequence_conflicts"),
        ("CFG identity tokens", "cfg_identity_tokens"),
        ("normalization residuals", "normalization_residuals"),
        ("unresolved value muxes", "unresolved_value_muxes"),
        ("promoted transition states", "transition_phi_states"),
    ] {
        writeln!(text, "{label:<28}: {}", data[key]).unwrap()
    }
    for (title, lines) in [
        (
            "Unresolved mux examples",
            examples.iter().map(|p| p.to_string()).collect::<Vec<_>>(),
        ),
        (
            "Unresolved mux branch blocks",
            unresolved
                .into_iter()
                .map(|(b, n)| format!("{b}: {n}"))
                .collect(),
        ),
        (
            "Promoted transition states",
            phi.iter()
                .map(|v| {
                    format!(
                        "{}: phi_block={} incoming={} {}",
                        v["state"].as_str().unwrap(),
                        v["phi_block"],
                        v["incoming"],
                        v["expr"].as_str().unwrap()
                    )
                })
                .collect(),
        ),
    ] {
        writeln!(text, "\n{title}\n{}", "-".repeat(78)).unwrap();
        if lines.is_empty() {
            text.push_str("- none\n")
        }
        for line in lines {
            writeln!(text, "- {line}").unwrap()
        }
    }
    writeln!(text, "\nEvent classes\n{}", "-".repeat(78)).unwrap();
    for (r, (labels, _)) in rows.iter().zip(groups) {
        let event = if labels.is_empty() {
            "EVENT_FREE".into()
        } else {
            labels.join("+")
        };
        writeln!(text,"{event}: transitions={} physical={} complete={} nodes={} conflicts={} hold={} max_predicates={}",r["transitions"],r["physical_outcomes"],r["complete_outcomes"],r["decision_nodes"],r["conflicts"],if r["all_hold"]==true {"True"} else {"False"},r["max_predicates"]).unwrap();
    }
    writeln!(text, "\nNotes\n{}", "-".repeat(78)).unwrap();
    for n in notes {
        writeln!(text, "- {n}").unwrap()
    }
    Report { text, data }
}
