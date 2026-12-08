use super::{Counter, Physical};
use serde_json::{Value, json};
use std::fmt::{Display, Write};
fn join(items: impl IntoIterator<Item = impl Display>) -> String {
    let values: Vec<_> = items.into_iter().map(|v| v.to_string()).collect();
    if values.is_empty() {
        "-".into()
    } else {
        values.join(", ")
    }
}
pub(super) fn counts(c: &Counter) -> String {
    join(c.iter().map(|(k, v)| format!("{k}={v}")))
}
fn blocks<'a>(items: impl IntoIterator<Item = &'a usize>) -> String {
    join(items.into_iter().map(|b| format!("BB{b:03}")))
}
impl Physical {
    pub(crate) fn report(&self) -> Value {
        let mut text = format!("PHYSICAL STATE SEMANTIC DIAGNOSTIC\n{}\n", "=".repeat(72));
        for (label, value) in [
            ("families", self.total_families.to_string()),
            ("IR persistent bits", self.total_bits.to_string()),
            ("edge writes", self.total_edge_writes.to_string()),
            (
                "effective edge writes",
                self.total_effective_writes.to_string(),
            ),
            (
                "families in control",
                self.families_used_by_control.to_string(),
            ),
            (
                "families feeding GPIO",
                self.families_used_by_gpio_effects.to_string(),
            ),
            (
                "effective write edges",
                self.effective_write_edges.to_string(),
            ),
            (
                "max writes on one edge",
                self.max_effective_writes_on_edge.to_string(),
            ),
            ("max-write edges", join(&self.max_write_edges)),
            (
                "repeated RHS groups/edge",
                self.repeated_rhs_groups.to_string(),
            ),
        ] {
            writeln!(text, "{label:<25}: {value}").unwrap();
        }
        writeln!(text, "{:<25}:", "state-copy relations").unwrap();
        if self.state_copy_relations.is_empty() {
            text.push_str("  -\n")
        }
        for (relation, count) in &self.state_copy_relations {
            writeln!(text, "  {count:3}x {relation}").unwrap()
        }
        for f in &self.families {
            writeln!(
                text,
                "\n{} [{} bit] {}",
                f.family, f.width, f.structural_role
            )
            .unwrap();
            for (label, value) in [
                ("proof", f.proof.clone()),
                ("PHI headers", blocks(&f.phi_headers)),
                ("initial values", join(&f.initial_values)),
                ("feedback values", join(&f.feedback_values)),
                (
                    "edge writes",
                    format!("{} (effective {})", f.edge_writes, f.effective_writes),
                ),
                ("write kinds", counts(&f.write_kinds)),
                ("HW patterns", counts(&f.hardware_patterns)),
                ("expr ops", counts(&f.expression_ops)),
                (
                    "expr nodes/depth",
                    format!("{} / {}", f.expression_nodes, f.expression_depth_max),
                ),
                ("state deps", join(&f.state_dependencies)),
                ("semantic deps", join(&f.semantic_dependencies)),
                ("GPIO deps", join(&f.gpio_dependencies)),
                ("branch predicates", f.branch_predicate_count.to_string()),
                (
                    "GPIO effect deps",
                    format!(
                        "{} ({})",
                        f.gpio_effect_dependency_count,
                        counts(&f.gpio_effect_kinds)
                    ),
                ),
                ("defining BBs", blocks(&f.defining_blocks)),
                ("defining addresses", join(&f.defining_addresses)),
            ] {
                writeln!(text, "  {label:<19}: {value}").unwrap()
            }
            for e in &f.evidence {
                writeln!(text, "  {:<19}: {e}", "evidence").unwrap()
            }
        }
        json!({"text":text,"data":self})
    }
}
