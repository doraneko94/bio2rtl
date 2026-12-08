use super::*;
use crate::semantic_literal::read;
use serde_json::Value;
impl Decisions<'_> {
    pub(in crate::semantic_ssa) fn feasible_report(&self) -> Result<Report> {
        self.complete(
            "feasible transition path enumeration truncated",
            "feasible transition path enumeration truncated",
        )?;
        const NOTES: [&str; 4] = [
            "Syntactic CFG paths are pruned when the same normalized hardware predicate is required both true and false in one macro-step.",
            "Decision keys contain normalized hardware expressions only; BB/reach/edge identity is forbidden from the transition core.",
            "Polling-phase events and trusted history-latch events are unified only as transition-input labels; their recovery proofs remain separate.",
            "This is a hardware-transition core diagnostic, not yet a SystemVerilog backend.",
        ];
        let mut rows = Vec::new();
        let mut details = String::new();
        let (
            mut feasible,
            mut raw,
            mut nodes,
            mut leaves,
            mut conflicts,
            mut cube_nodes,
            mut cube_leaves,
            mut cube_conflicts,
            mut cfg,
        ) = (0, 0, 0, 0, 0, 0, 0, 0, 0);
        let mut all_keys = Set::new();
        let mut all_out = Set::new();
        let mut residual = Set::new();
        let mut muxes = Set::new();
        for (ev, g) in ordered(&self.core) {
            let constant = g.constants();
            let mut tree = Trie::new();
            let mut outs = Set::new();
            for (seq, out) in &g.traces {
                outs.insert(*out);
                tree.insert(
                    seq.iter()
                        .copied()
                        .filter(|(p, _)| !constant.contains(p))
                        .inspect(|(p, _)| {
                            raw += 1;
                            all_keys.insert(*p);
                            let key = &self.keys[*p];
                            cfg += usize::from(has_cfg(key));
                            if key.contains("NORMALIZATION_RESIDUAL") {
                                residual.insert(*p);
                            }
                            if key.contains("UNRESOLVED_VALUE_MUX") {
                                muxes.insert(*p);
                            }
                        }),
                    *out,
                );
            }
            let mut dag = Dag::default();
            tree.reduce(&self.keys, &mut dag, false)?;
            let cube = CubesDag::new(g, constant, &self.keys, true);
            let (n, l, c) = (dag.nodes.len(), dag.leaves.len(), dag.conflicts);
            let (cn, cl, cc) = cube.counts();
            let f = g.traces.len();
            let o = outs.len();
            let i = constant.len();
            writeln!(details,"{}\n  feasible paths          : {f}\n  physical outcomes       : {o}\n  reduced decision nodes  : {n}\n  leaves                  : {l}\n  event-implied predicates: {i}\n  cube nodes/conflicts    : {cn} / {cc}",event_name(ev,"NO_EXTERNAL_EVENT")).unwrap();
            for e in cube.examples.iter().take(3) {
                writeln!(
                    details,
                    "    conflict: outcomes={} items={}\n      common={}\n      remaining={}",
                    e.outcomes,
                    e.items,
                    assignment_list(e),
                    pred_list(e, 6)
                )
                .unwrap();
            }
            details.push('\n');
            rows.push(json!({"events":ev,"feasible_paths":f,"physical_outcomes":o,"reduced_nodes":n,"leaves":l,"event_implied_predicates":i,"cube_nodes":cn,"cube_leaves":cl,"cube_conflicts":cc,"cube_conflict_examples":cube.examples}));
            all_out.extend(outs);
            feasible += f;
            nodes += n;
            leaves += l;
            conflicts += c;
            cube_nodes += cn;
            cube_leaves += cl;
            cube_conflicts += cc;
        }
        let total = self.fused_paths;
        let infeasible = total - feasible;
        let pct = if total == 0 {
            0.0
        } else {
            100.0 * infeasible as f64 / total as f64
        };
        let mut text = format!(
            "FEASIBLE CFG-FREE HARDWARE TRANSITION CORE\n{}\nsyntactic root paths      : {}\nfused syntactic paths     : {total}\ninfeasible paths pruned   : {infeasible}\nfeasible hardware paths   : {feasible}\npath prune                : {pct:.2}%\nhardware event classes    : {}\nphysical outcomes         : {}\nnormalized predicates     : {}\nraw predicate occurrences : {raw}\nreduced decision nodes    : {nodes}\nleaf nodes                : {leaves}\nsequence conflicts        : {conflicts}\ncube decision nodes       : {cube_nodes}\ncube leaf nodes           : {cube_leaves}\ncube conflicts            : {cube_conflicts}\nCFG identity tokens       : {cfg}\nnormalization residuals   : {}\nunresolved value muxes    : {}\n\nEvent classes\n{}\n{details}",
            "=".repeat(78),
            self.root_paths,
            rows.len(),
            all_out.len(),
            all_keys.len(),
            residual.len(),
            muxes.len(),
            "-".repeat(78)
        );
        let mut examples = Vec::new();
        if !self.contradictions.is_empty() {
            writeln!(text, "Contradiction examples\n{}", "-".repeat(78)).unwrap();
            for (ev, keys) in &self.contradictions {
                writeln!(text, "events: {}", event_name(ev, "NONE")).unwrap();
                for p in keys {
                    writeln!(text, "  {p}").unwrap();
                }
                examples.push(json!({"events":ev,"predicates":keys}));
            }
            text.push('\n');
        }
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"syntactic_paths":self.root_paths,"fused_syntactic_paths":total,"infeasible_paths":infeasible,"feasible_paths":feasible,"prune_pct":pct,"hardware_event_classes":rows.len(),"physical_outcomes":all_out.len(),"normalized_predicates":all_keys.len(),"raw_predicate_occurrences":raw,"reduced_decision_nodes":nodes,"leaf_nodes":leaves,"sequence_conflicts":conflicts,"cube_decision_nodes":cube_nodes,"cube_leaf_nodes":cube_leaves,"cube_conflicts":cube_conflicts,"cfg_identity_tokens":cfg,"normalization_residual_predicates":residual.len(),"unresolved_value_mux_predicates":muxes.len(),"event_rows":rows,"contradiction_examples":examples,"notes":NOTES}),
        ))
    }
    pub(in crate::semantic_ssa) fn dedicated_ir(&self, regs: &Set<String>) -> Result<Value> {
        self.complete(
            "dedicated transition core path enumeration truncated",
            "dedicated transition continuation truncated",
        )?;
        if self.core.contains_key(&Vec::new()) {
            return Err("feasible event-free path remains in dedicated transition core".into());
        }
        const NOTES: [&str; 4] = [
            "This IR is indexed by recovered hardware-event classes, not CPU basic blocks.",
            "All transition predicates are normalized hardware expressions evaluated in order.",
            "Infeasible syntactic CFG paths are removed before IR construction.",
            "Leaves contain persistent physical-state next expressions; GPIO/semantic observable completion is the next extension before RTL emission.",
        ];
        let mut roots = Vec::new();
        let mut dag = Dag::default();
        let mut feasible = 0;
        for (ev, g) in ordered(&self.core) {
            let constant = g.constants();
            let mut tree = Trie::new();
            for (seq, out) in &g.traces {
                tree.insert(
                    seq.iter().copied().filter(|(p, _)| !constant.contains(p)),
                    *out,
                );
            }
            let root = tree.reduce(&self.keys, &mut dag, true)?;
            let paths = g.traces.len();
            roots.push(json!({"events":ev,"root_ref":root.name(),"feasible_paths":paths}));
            feasible += paths;
        }
        let mut nodes = Vec::new();
        let mut leaves = Vec::new();
        let mut cfg = 0;
        let mut muxes = Set::new();
        let mut residual = Set::new();
        for (id, (children, _)) in dag.nodes.iter().enumerate() {
            let edges: Vec<_> = children
                .iter()
                .map(|&((p, v), child)| {
                    let k = &self.keys[p];
                    cfg += usize::from(has_cfg(k));
                    if k.contains("NORMALIZATION_RESIDUAL") {
                        residual.insert(p);
                    }
                    if k.contains("UNRESOLVED_VALUE_MUX") {
                        muxes.insert(p);
                    }
                    json!([k, v, child.name()])
                })
                .collect();
            nodes.push(json!({"node_id":format!("N{id:03}"),"edges":edges}));
        }
        for (id, out) in dag.leaves.iter().enumerate() {
            leaves.push(json!({"leaf_id":format!("L{id:03}"),"state_updates":read(&self.physical[out[0]])?}));
        }
        Ok(
            json!({"event_roots":roots,"nodes":nodes,"leaves":leaves,"persistent_states":regs,"source_syntactic_paths":self.fused_paths,"feasible_paths":feasible,"infeasible_paths_pruned":self.fused_paths-feasible,"cfg_identity_tokens":cfg,"normalization_residual_predicates":residual.len(),"unresolved_value_mux_predicates":muxes.len(),"notes":NOTES}),
        )
    }
}
fn has_cfg(p: &str) -> bool {
    p.contains("BB") || p.contains("reach_") || p.contains("edge_")
}
fn event_name(names: &[&str], empty: &str) -> String {
    if names.is_empty() {
        empty.to_owned()
    } else {
        names.join("+")
    }
}
