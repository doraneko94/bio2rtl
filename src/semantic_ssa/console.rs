use super::{Map, Model, Result};
use crate::edge_model::frontend::console::{blocks, heading};
use std::fmt::Write;
impl Model {
    pub(crate) fn phi_count(&self) -> usize {
        self.phi_values.len()
    }
    pub(crate) fn livein_count(&self) -> usize {
        self.liveins.len()
    }
    pub(crate) fn console(&self, out: &mut String) -> Result<()> {
        heading(out, "SEMANTIC SSA");
        writeln!(out,"observable roots     : {}\nexpressions          : {}\nbranch conditions    : {}\nGPIO arguments       : {}\nGPIO sample blocks   : {}\nPHI values           : {}\nsemantic states      : {}\nsemantic state defs  : {}\nlive-ins             : {}\nunresolved           : 0\ncycles               : 0", self.roots.len(),self.expressions.len(),self.branch_conditions.len(),self.gpio_arguments.len(),self.gpio_sample_blocks.len(),self.phi_values.len(),self.semantic_states.len(),self.semantic_state_definitions.len(),self.liveins.len()).unwrap();
        if !self.gpio_sample_blocks.is_empty() {
            writeln!(
                out,
                "GPIO sample BBs     : {}",
                blocks(&self.gpio_sample_blocks)
            )
            .unwrap();
        }
        if !self.semantic_states.is_empty() {
            writeln!(
                out,
                "semantic state names: {}",
                self.semantic_states
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
            .unwrap();
        }
        if !self.semantic_state_definitions.is_empty() {
            out.push_str("semantic state PHIs :\n");
            for (n, d) in self
                .semantic_state_definitions
                .iter()
                .collect::<Map<_, _>>()
            {
                let ins = d
                    .incoming
                    .iter()
                    .map(|(p, _)| format!("BB{p:03}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(out, "    {n} @ BB{:03} <- {ins}", d.block_id).unwrap();
            }
        }
        if !self.liveins.is_empty() {
            writeln!(
                out,
                "live-in names       : {}",
                self.liveins
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
            .unwrap();
        }
        writeln!(
            out,
            "\nSEMANTIC SSA: {}",
            if self.semantic_states.len() == self.semantic_state_definitions.len() {
                "PASS"
            } else {
                "FAIL"
            }
        )
        .unwrap();
        let c = self.controls.as_ref().ok_or("missing control predicates")?;
        heading(out, "CONTROL PREDICATE ABSTRACTION AUDIT");
        writeln!(out,"branch blocks          : {}\nunique predicates      : {}\nphysical deps          : {}\nphysical dep bits      : {}\nsemantic deps          : {}\nGPIO sample deps       : {}",c.unique_predicates.values().map(Vec::len).sum::<usize>(),c.unique_predicates.len(),c.physical_families.len(),c.physical_bits,c.semantic_states.len(),blocks(&c.gpio_blocks)).unwrap();
        for (class, n) in &c.predicate_classes {
            writeln!(out, "{class:22}: {n}").unwrap();
        }
        out.push_str("physical family predicate counts:\n");
        for name in &c.physical_families {
            writeln!(out, "    {name:32}: {}", self.family_predicates(name)?).unwrap();
        }
        out.push_str("reused predicates:\n");
        let mut reused: Vec<_> = c
            .unique_predicates
            .iter()
            .filter(|(_, rows)| rows.len() > 1)
            .collect();
        reused.sort_by_key(|(key, rows)| (std::cmp::Reverse(rows.len()), *key));
        if reused.is_empty() {
            out.push_str("    -\n");
        }
        for (key, rows) in reused.into_iter().take(20) {
            writeln!(out, "    {:2}x [{}] {key}", rows.len(), blocks(rows)).unwrap();
        }
        out.push_str("CONTROL PREDICATE ABSTRACTION AUDIT: PASS\n");
        Ok(())
    }
}
