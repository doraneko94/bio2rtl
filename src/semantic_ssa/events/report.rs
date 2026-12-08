use super::*;
use std::fmt::Write;
fn blocks(items: &Set<usize>) -> String {
    items
        .iter()
        .map(|b| format!("BB{b:03}"))
        .collect::<Vec<_>>()
        .join(", ")
}
fn qualifiers(q: &[String]) -> String {
    if q.is_empty() {
        "-".into()
    } else {
        q.join(", ")
    }
}
impl Analysis {
    pub(crate) fn canonical_report(&self) -> Value {
        let n = self.canonical.len();
        let raw = self.edges.candidate_events;
        let pct = if raw == 0 {
            0.0
        } else {
            100.0 * (raw - n) as f64 / raw as f64
        };
        let notes = [
            "Candidates with the same previous-sample storage, GPIO bit and edge direction are one physical edge event.",
            "Only qualifiers common to every CFG spelling are retained; path-specific qualifiers are treated as software control-flow artifacts.",
            "No I2C pin names or protocol labels are used.",
        ];
        let mut text = format!(
            "CANONICAL HARDWARE EVENT DIAGNOSTIC\n{}\nraw CFG event candidates : {raw}\ncanonical hardware events: {n}\ncandidate reduction      : {pct:.2}%\n\n",
            "=".repeat(72)
        );
        for e in &self.canonical {
            writeln!(text,"{}: {} GPIO[{}] previous={} in {}\n  qualifiers       : {}\n  CFG candidates   : {}\n  detector blocks  : {}\n  success targets  : {}\n",
                e.event_id,e.edge,e.gpio_bit,e.latch,e.region,qualifiers(&e.qualifiers),e.source_candidates.join(", "),blocks(&e.detector_blocks),blocks(&e.success_targets)).unwrap();
        }
        writeln!(text, "Notes\n{}", "-".repeat(72)).unwrap();
        for n in notes {
            writeln!(text, "- {n}").unwrap()
        }
        json!({"text":text,"data":{"raw_candidates":raw,"canonical_events":self.canonical,"canonical_count":n,"reduction_pct":pct,"notes":notes}})
    }
}
impl Edges {
    pub(super) fn text(&self) -> String {
        let mut lines = vec![
            "GPIO EDGE EVENT RECOVERY DIAGNOSTIC".into(),
            "=".repeat(72),
            format!(
                "sample latch families       : {}",
                self.sample_latches.len()
            ),
            format!(
                "simple GPIO predicate blocks: {}",
                self.gpio_predicate_blocks
            ),
            format!(
                "unique GPIO level signals   : {}",
                self.gpio_level_signatures.len()
            ),
        ];
        lines.extend(
            self.gpio_level_signatures
                .iter()
                .map(|s| format!("  level primitive           : {s}")),
        );
        lines.extend([
            format!("candidate edge events       : {}", self.candidate_events),
            format!(
                "rise / fall                 : {} / {}",
                self.rise_events, self.fall_events
            ),
            format!("qualified events            : {}", self.qualified_events),
            format!("regions containing events   : {}", self.regions_with_events),
            format!(
                "physical next-state edges   : {}",
                self.physical_write_edges
            ),
            format!(
                "write edges in event regions: {}",
                self.write_edges_in_event_regions
            ),
            String::new(),
            "SAMPLE LATCHES".into(),
            "-".repeat(72),
        ]);
        if self.sample_latches.is_empty() {
            lines.push("-".into())
        }
        for l in &self.sample_latches {
            let block = l
                .sample_block
                .map_or_else(|| "?".into(), |b| format!("BB{b:03}"));
            lines.push(format!(
                "{} [{}b] <- {block}[bit {}] ({}/{} matching writes)",
                l.family, l.width, l.bit, l.matching_writes, l.total_effective_writes
            ));
        }
        lines.extend([String::new(), "EVENT CANDIDATES".into(), "-".repeat(72)]);
        if self.event_candidates.is_empty() {
            lines.push("-".into())
        }
        for c in &self.event_candidates {
            lines.extend([
                format!(
                    "{} {} GPIO[bit {}] in {}: prev={} -> now={}",
                    c.event_id, c.edge, c.gpio_bit, c.region, c.previous_level, c.current_level
                ),
                format!(
                    "  latch/detector : {} / BB{:03}",
                    c.family, c.detector_block
                ),
                format!("  success target : BB{:03}", c.success_target),
                format!(
                    "  path           : {}",
                    c.path_blocks
                        .iter()
                        .map(|b| format!("BB{b:03}"))
                        .collect::<Vec<_>>()
                        .join(" -> ")
                ),
                format!("  qualifiers     : {}", qualifiers(&c.qualifiers)),
                format!("  matching paths : {}", c.matching_paths),
            ]);
        }
        lines.extend([String::new(), "NOTES".into(), "-".repeat(72)]);
        lines.extend(self.notes.iter().map(|n| format!("- {n}")));
        lines.join("\n")
    }
}
