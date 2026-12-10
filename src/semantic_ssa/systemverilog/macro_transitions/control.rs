//! Project path outcomes onto the control registers and classify their updates.
use super::{Expr, Map, Outcomes, Report, Result, Set, notes};
use crate::{event_relation::quoted_name, semantic_literal::tuple};
use serde_json::json;
use std::fmt::Write;

// The public report traverses the fields following the tag in each tuple of the
// serialized expression key. The operand tuple is itself traversed in that order.
fn key_dependencies<'a>(expr: &'a Expr, deps: &mut Set<&'a str>) {
    match expr {
        Expr::State { state_family } => {
            deps.insert(state_family);
        }
        Expr::Op { args, .. } => {
            for arg in args.iter().skip(1) {
                key_dependencies(arg, deps);
            }
        }
        _ => {}
    }
}
fn list(values: impl Iterator<Item = impl AsRef<str>>) -> String {
    let joined = values
        .map(|s| s.as_ref().to_owned())
        .collect::<Vec<_>>()
        .join(", ");
    if joined.is_empty() {
        "-".into()
    } else {
        joined
    }
}
impl Outcomes<'_> {
    pub(crate) fn control_report(&self) -> Result<Report> {
        if let Some(id) = self.truncated_event(true) {
            return Err(format!("{id}: path enumeration truncated"));
        }
        const NOTES: [&str; 3] = [
            "This is a transition-template diagnostic, not yet a state-minimization proof.",
            "A simple outcome updates each control register only by HOLD, constant load, or state copy.",
            "The theoretical code width is only an information bound for the number of distinct outcome templates; it does not prove that current control storage can be replaced by that many bits.",
        ];
        let mut ordered = Map::new();
        for row in &self.rows {
            for (signature, &count) in &row.control {
                let repr = tuple(
                    self.registers
                        .iter()
                        .zip(signature)
                        .map(|(reg, &id)| {
                            let dest = quoted_name(reg);
                            let key = if id == 0 {
                                format!("('STATE', {dest})")
                            } else {
                                self.expressions[id - 1].python_key()
                            };
                            format!("({dest}, {key})")
                        })
                        .collect(),
                );
                ordered.insert((&row.event.event_id, repr), (signature, count));
            }
        }
        let mut masks = Set::new();
        let mut all_deps = Set::new();
        let mut outcomes = Vec::new();
        let mut details = String::new();
        let (mut simple_count, mut paths) = (0, 0);
        for ((event_id, repr), (signature, count)) in ordered {
            let mut kinds = Map::new();
            let mut changed = Vec::new();
            let mut deps = Set::new();
            let mut simple = true;
            let mut operations = Vec::new();
            for (reg, &id) in self.registers.iter().zip(signature) {
                let kind = if id == 0 {
                    "HOLD".to_string()
                } else {
                    changed.push(reg);
                    match self.expressions[id - 1] {
                        Expr::State { state_family } => {
                            deps.insert(state_family.as_str());
                            "COPY_STATE".into()
                        }
                        Expr::Const { value } => format!("CONST({value})"),
                        expr => {
                            simple = false;
                            key_dependencies(expr, &mut deps);
                            match expr {
                                Expr::Op { .. } => "OP",
                                Expr::Gpio { .. } => "GPIO",
                                Expr::Semantic { .. } => "SEMANTIC",
                                _ => unreachable!(),
                            }
                            .into()
                        }
                    }
                };
                operations.push(format!("{reg}={kind}"));
                kinds.insert(reg, kind);
            }
            writeln!(
                details,
                "{event_id} x{count}: {}\n  changed : {}\n  deps    : {}\n  ops     : {}\n",
                if simple { "SIMPLE" } else { "COMPLEX" },
                list(changed.iter()),
                list(deps.iter()),
                operations.join(", ")
            )
            .unwrap();
            outcomes.push(json!({"event_id":event_id,"signature":repr,"occurrences":count,"register_kinds":kinds,"changed_registers":changed,"source_state_dependencies":deps,"all_simple":simple}));
            masks.insert(changed);
            all_deps.extend(deps);
            simple_count += usize::from(simple);
            paths += count;
        }
        let n = outcomes.len();
        let complex = n - simple_count;
        let bits = usize::BITS - n.saturating_sub(1).leading_zeros();
        let mut text = format!(
            "CONTROL-AUTOMATON RECOVERY DIAGNOSTIC\n{}\ncontrol registers : {}\ncontrol bits      : {}\nCPU paths         : {paths}\ndistinct outcomes : {n}\nsimple outcomes   : {simple_count}\ncomplex outcomes  : {complex}\nupdate masks      : {}\noutcome info bound: {bits} bit\nsource state deps  : {}\n\n{details}",
            "=".repeat(78),
            self.registers.join(", "),
            self.control_bits,
            masks.len(),
            list(all_deps.iter())
        );
        notes(&mut text, &NOTES);
        Ok(Report::from_parts(
            text,
            json!({"control_registers":self.registers,"control_bits":self.control_bits,"cpu_paths":paths,"distinct_outcomes":n,"simple_outcomes":simple_count,"complex_outcomes":complex,"distinct_update_masks":masks.len(),"source_dependency_registers":all_deps,"theoretical_code_bits_for_outcomes":bits,"outcomes":outcomes,"notes":NOTES}),
        ))
    }
}
