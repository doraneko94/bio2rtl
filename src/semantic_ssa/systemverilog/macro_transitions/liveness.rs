//! Find old register values used before a definite local write on each event path.
use super::{DefinitionWrites, Design, Expr, Map, Outcomes, Report, Result, Set, notes};
use crate::semantic_ssa::{Id, Node};
use num_bigint::BigUint;
use serde_json::{Number, json};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct PathReads {
    live: Set<usize>,
    written: Set<usize>,
}
#[derive(Default)]
pub(super) struct Summary {
    live: Set<usize>,
    definite: Option<Set<usize>>,
    maybe: Set<usize>,
}
impl Summary {
    pub(super) fn record(&mut self, path: &PathReads) {
        self.live.extend(&path.live);
        self.maybe.extend(&path.written);
        if let Some(definite) = &mut self.definite {
            definite.retain(|r| path.written.contains(r));
        } else {
            self.definite = Some(path.written.clone());
        }
    }
}
pub(super) struct Reads(Map<usize, PathReads>);
impl Reads {
    pub(super) fn new(design: &Design, defs: &DefinitionWrites) -> Self {
        let regs: Map<_, _> = design.widths.keys().map(String::as_str).zip(0..).collect();
        let model = design.ssa;
        let mut blocks: Map<usize, PathReads> = Map::new();
        let mut deps: Vec<Set<usize>> = Vec::new();
        for node in &model.nodes {
            let mut states = Set::new();
            match node {
                Node::State { state_family } => {
                    states.insert(regs[state_family.as_str()]);
                }
                Node::Phi { phi_inputs, .. } => {
                    for (_, id) in phi_inputs {
                        states.extend(&deps[*id]);
                    }
                }
                Node::Op { args, .. } => {
                    for id in args {
                        states.extend(&deps[*id]);
                    }
                }
                _ => {}
            }
            deps.push(states);
        }
        let mut add = |b: usize, id: Id| blocks.entry(b).or_default().live.extend(&deps[id]);
        for (&b, c) in &model.branch_conditions {
            add(b, c.lhs);
            add(b, c.rhs);
        }
        for (&b, effects) in &design.effects {
            for &(_, id) in effects {
                add(b, id);
            }
        }
        for (&b, writes) in defs {
            let local = blocks.entry(b).or_default();
            for (family, expr) in writes {
                let mut todo = vec![expr];
                while let Some(e) = todo.pop() {
                    match e {
                        Expr::State { state_family } => {
                            let r = regs[state_family.as_str()];
                            if !local.written.contains(&r) {
                                local.live.insert(r);
                            }
                        }
                        Expr::Op { args, .. } => todo.extend(args),
                        _ => {}
                    }
                }
                local.written.insert(regs[family.as_str()]);
            }
        }
        Self(blocks)
    }
    pub(super) fn path(&self, blocks: &[usize]) -> PathReads {
        let mut path = PathReads::default();
        for local in blocks.iter().filter_map(|b| self.0.get(b)) {
            path.live.extend(local.live.difference(&path.written));
            path.written.extend(&local.written);
        }
        path
    }
}
impl Outcomes<'_> {
    pub(crate) fn liveness_report(&self) -> Result<Report> {
        if let Some(id) = self.truncated_event(false) {
            return Err(format!("{id}: path enumeration truncated"));
        }
        const NOTES: [&str; 4] = [
            "A physical state is event-live-in when some canonical-event CPU path reads its old value before any definition of that state on the same path.",
            "Reads include branch predicates, GPIO-effect arguments, and RHS operands of original STATE_DEF assignments.",
            "Within one basic block reads are conservatively ordered before definitions, so this analysis may overestimate persistence but does not underestimate it.",
            "States never event-live-in are candidates for demotion from FF storage to event-local SSA wires; a separate live-out/use proof is still required before removal.",
        ];
        let regs: Vec<_> = self.widths.iter().collect();
        let names = |rs: &Set<usize>| rs.iter().map(|&i| regs[i].0.as_str()).collect::<Vec<_>>();
        let bits = |rs: &Set<usize>| {
            rs.iter()
                .map(|&i| regs[i].1)
                .sum::<BigUint>()
                .to_string()
                .parse::<Number>()
                .expect("register widths are integers")
        };
        let list = |rs: &[&str]| {
            if rs.is_empty() {
                "-".into()
            } else {
                rs.join(", ")
            }
        };
        let empty = Set::new();
        let mut persistent = Set::new();
        let mut rows = Vec::new();
        let mut details = String::new();
        for r in &self.rows {
            let live = names(&r.liveness.live);
            let n = bits(&r.liveness.live);
            let definite = names(r.liveness.definite.as_ref().unwrap_or(&empty));
            let maybe = names(&r.liveness.maybe);
            writeln!(details,"{}: paths={} live-in bits={n}\n  live-in           : {}\n  definitely written: {}\n  maybe written     : {}\n",r.event.event_id,r.paths,list(&live),list(&definite),list(&maybe)).unwrap();
            rows.push(json!({"event_id":r.event.event_id,"cpu_paths":r.paths,"live_in_registers":live,"live_in_bits":n,"definitely_written_registers":definite,"maybe_written_registers":maybe}));
            persistent.extend(&r.liveness.live);
        }
        let rest = (0..regs.len())
            .filter(|r| !persistent.contains(r))
            .collect();
        let (p, z) = (bits(&persistent), bits(&rest));
        let (live, nonlive) = (names(&persistent), names(&rest));
        let mut text = format!(
            "EVENT-BOUNDARY PERSISTENT-STATE LIVENESS\n{}\nevent-live-in registers : {}\nevent-live-in bits      : {p}\nnon-live-in registers   : {}\nnon-live-in bits        : {z}\npersistent registers  : {}\ndemotion candidates   : {}\n\n{details}",
            "=".repeat(78),
            live.len(),
            nonlive.len(),
            list(&live),
            list(&nonlive)
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"rows":rows,"persistent_registers":live,"persistent_bits":p,"non_live_in_registers":nonlive,"non_live_in_bits":z,"notes":NOTES}),
        ))
    }
}
