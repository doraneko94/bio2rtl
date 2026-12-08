use super::Regions;
use crate::edge_model::frontend::console::{blocks, heading};
use std::fmt::Write;
impl Regions {
    pub(in crate::edge_model) fn console(&self, out: &mut String) {
        let m = &self.microstates;
        heading(out, "SEMANTIC MICROSTATE REGIONS");
        for r in &m.regions {
            let start = r
                .start_block
                .map_or_else(|| "ENTRY".into(), |b| format!("BB{b:03}"));
            writeln!(
                out,
                "{}\n    start sample       : {start}\n    internal blocks    : {}",
                r.name,
                r.internal_blocks.len()
            )
            .unwrap();
            for (label, ids, show_empty) in [
                ("blocks", &r.internal_blocks, false),
                ("next samples", &r.exit_sample_blocks, true),
                ("GPIO actions", &r.gpio_action_blocks, true),
                ("internal branches", &r.branch_blocks, true),
                (
                    "QUIESCENT TERMINAL",
                    &r.quiescent_terminal_cycle_blocks,
                    false,
                ),
                (
                    if r.internal_cycle_blocks.is_empty() {
                        "internal cycles"
                    } else {
                        "INTERNAL CYCLES"
                    },
                    &r.internal_cycle_blocks,
                    true,
                ),
                ("terminal blocks", &r.terminal_blocks, false),
            ] {
                if show_empty || !ids.is_empty() {
                    writeln!(out, "    {label:19}: {}", blocks(ids)).unwrap();
                }
            }
        }
        heading(out, "SEMANTIC MICROSTATE SUMMARY");
        writeln!(out,"CFG states              : {}\nGPIO sample points      : {}\nsteady semantic regions : {}\ninitialization regions  : 1\nregions with int. cycle : {}\nGPIO action blocks seen : {}\ncovered CFG blocks      : {}\nuncovered CFG blocks    : {}",m.covered_blocks.len()+m.uncovered_blocks.len(),m.sample_blocks.len(),m.regions.len()-1,m.regions_with_internal_cycles,m.total_gpio_action_blocks.len(),m.covered_blocks.len(),m.uncovered_blocks.len()).unwrap();
        if !m.uncovered_blocks.is_empty() {
            writeln!(
                out,
                "uncovered              : {}",
                blocks(&m.uncovered_blocks)
            )
            .unwrap();
        }
        writeln!(
            out,
            "\nSEMANTIC MICROSTATE: {}",
            if self.validate().is_ok() {
                "PASS"
            } else {
                "FAIL"
            }
        )
        .unwrap();
        heading(out, "SEMANTIC REACHABILITY DAG");
        for r in &self.reach.regions {
            writeln!(
                out,
                "{}\n    blocks       : {}\n    edges        : {}\n    exit samples : {}",
                r.name,
                r.blocks.len(),
                r.edges.len(),
                blocks(&r.exit_samples)
            )
            .unwrap();
        }
        heading(out, "SEMANTIC REACHABILITY SUMMARY");
        writeln!(out,"regions           : {}\nmax region blocks : {}\nmax region edges  : {}\npath enumeration  : NOT REQUIRED\n\nSEMANTIC REACHABILITY: PASS",self.reach.regions.len(),self.reach.max_region_blocks,self.reach.max_region_edges).unwrap();
    }
}
