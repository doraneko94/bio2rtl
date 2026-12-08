//! Fuse straight-line, input-only sample intervals into the event that traverses them.
use super::{Map, Region, Regions, Set};
use crate::edge_model::frontend::console::blocks;
use crate::semantic_ssa::events::CanonicalEvent;
use serde_json::{Number, Value, json};
use std::fmt::Write;

fn transparent(r: &Region) -> bool {
    r.start_block
        .is_some_and(|b| r.exit_sample_blocks.len() == 1 && !r.exit_sample_blocks.contains(&b))
        && r.branch_blocks.is_empty()
        && r.gpio_action_blocks.is_empty()
        && r.internal_cycle_blocks.is_empty()
}
fn boolean(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}

fn fuse_exits(
    event: &CanonicalEvent,
    root: usize,
    r: &Region,
    map: &Map<usize, &Region>,
    roots: &Set<usize>,
    blockers: &mut Vec<String>,
) -> Set<usize> {
    let mut fused = Set::new();
    for &exit in &r.exit_sample_blocks {
        if exit == root {
            continue;
        }
        let mut current = exit;
        let mut seen = Set::new();
        while !roots.contains(&current) {
            if !seen.insert(current) {
                blockers.push(format!(
                    "{}: transparent sample chain cycles at BB{current:03}",
                    event.event_id
                ));
                break;
            }
            let Some(next) = map.get(&current).filter(|n| transparent(n)) else {
                blockers.push(format!(
                    "{}: exit BB{exit:03} reaches unresolved sample BB{current:03}",
                    event.event_id
                ));
                break;
            };
            fused.insert(current);
            current = *next.exit_sample_blocks.first().unwrap();
        }
    }
    fused
}

struct EventInterval<'a> {
    event: &'a CanonicalEvent,
    fused: Set<usize>,
    eliminated: bool,
}

pub(in crate::edge_model) struct Intervals<'a> {
    by_start: Map<usize, &'a Region>,
    samples: &'a Set<usize>,
    roots: Set<usize>,
    intervals: Vec<EventInterval<'a>>,
    event_count: usize,
    blockers: Vec<String>,
}

impl Regions {
    pub(in crate::edge_model) fn intervals<'a>(
        &'a self,
        events: &'a [CanonicalEvent],
    ) -> Result<Intervals<'a>, String> {
        let map: Map<_, _> = self
            .microstates
            .regions
            .iter()
            .filter_map(|r| Some((r.start_block?, r)))
            .collect();
        let roots: Set<_> = events
            .iter()
            .filter_map(|e| e.region.strip_prefix("SAMPLE_BB")?.parse::<usize>().ok())
            .collect();
        let mut intervals = Vec::new();
        let mut blockers = Vec::new();
        for e in events {
            let Some(root) = e.region.strip_prefix("SAMPLE_BB") else {
                blockers.push(format!(
                    "{}: source region is not a GPIO sample region",
                    e.event_id
                ));
                continue;
            };
            let root = root.parse::<usize>().map_err(|e| e.to_string())?;
            let Some(r) = map.get(&root).filter(|r| r.name == e.region) else {
                blockers.push(format!(
                    "{}: missing source semantic region {}",
                    e.event_id, e.region
                ));
                continue;
            };
            let fused = fuse_exits(e, root, r, &map, &roots, &mut blockers);
            let eliminated = r.exit_sample_blocks.contains(&root);
            intervals.push(EventInterval {
                event: e,
                fused,
                eliminated,
            });
        }
        if events.is_empty() {
            blockers.push("no canonical hardware events recovered".into());
        }
        Ok(Intervals {
            by_start: map,
            roots,
            intervals,
            event_count: events.len(),
            blockers,
            samples: &self.microstates.sample_blocks,
        })
    }
}
impl Intervals<'_> {
    pub(in crate::edge_model) fn samples_by_event(&self) -> Map<&str, &Set<usize>> {
        self.intervals
            .iter()
            .map(|i| (i.event.event_id.as_str(), &i.fused))
            .collect()
    }
    pub(in crate::edge_model) fn fused_samples(&self) -> Set<usize> {
        self.intervals
            .iter()
            .flat_map(|i| &i.fused)
            .copied()
            .collect()
    }
    pub(in crate::edge_model) fn report(&self) -> Result<Value, String> {
        let roots = &self.roots;
        let blockers = &self.blockers;
        let mut barriers = Set::new();
        let mut startup = Set::new();
        let mut samples = Vec::new();
        let mut classification = String::new();
        for &b in self.samples {
            let r = self.by_start.get(&b).ok_or("missing sample interval")?;
            let kind = if roots.contains(&b) {
                "EVENT_POLLING_ROOT"
            } else if transparent(r) {
                barriers.insert(b);
                "TRANSPARENT_INPUT_BARRIER"
            } else {
                startup.insert(b);
                "STARTUP_OR_CONTROL_SAMPLE"
            };
            samples.push(json!({"sample_block":b,"region":r.name,"kind":kind,"exit_samples":r.exit_sample_blocks,"branch_blocks":r.branch_blocks,
                "gpio_action_blocks":r.gpio_action_blocks,"internal_cycle_blocks":r.internal_cycle_blocks}));
            writeln!(
                classification,
                "BB{b:03}  {kind}\n  exits        : {}\n  branches     : {}\n  GPIO effects : {}\n",
                blocks(&r.exit_sample_blocks),
                blocks(&r.branch_blocks),
                blocks(&r.gpio_action_blocks)
            )
            .unwrap();
        }
        let mut regions = Vec::new();
        let mut temporal = String::new();
        for EventInterval {
            event: e,
            fused,
            eliminated,
        } in &self.intervals
        {
            let bit = e.gpio_bit.to_string().parse::<Number>().expect("GPIO bit");
            regions.push(json!({"event_id":e.event_id,"source_region":e.region,"gpio_bit":bit,"edge":e.edge,"qualifiers":e.qualifiers,
                "fused_transparent_samples":fused,"polling_resample_eliminated":eliminated}));
            writeln!(temporal,"{}: GPIO[{}] {}\n  software polling region      : {}\n  qualifiers                   : {}\n  fused transparent samples    : {}\n  polling re-sample eliminated : {}\n",
                e.event_id,e.gpio_bit,e.edge,e.region,if e.qualifiers.is_empty(){"-".into()}else{e.qualifiers.join(", ")},blocks(fused),boolean(*eliminated)).unwrap();
        }
        let ready = !regions.is_empty() && blockers.is_empty();
        let notes = [
            "GPIO_READ is treated as software observation, not automatically as hardware time.",
            "Canonical GPIO edge events replace polling-root re-samples as steady-state hardware temporal boundaries.",
            "Input-only straight-line sample regions with one exit are fused transparently across the event macro-step.",
            "Startup/control sampling is retained separately and is not silently folded into steady-state event time.",
            "This IR contains no reach/edge predicate identity; basic-block numbers are provenance only.",
        ];
        let count = self.samples.len();
        let mut text = format!(
            "HARDWARE TEMPORAL REGION / SOFTWARE-TIME ELIMINATION\n{}\nsoftware GPIO sample points      : {count}\ncanonical hardware events       : {}\nevent polling roots              : {}\ntransparent sample barriers      : {}\nstartup/control sample points    : {}\nsteady event partition ready    : {}\n\nSOFTWARE SAMPLE CLASSIFICATION\n{}\n{classification}HARDWARE EVENT TEMPORAL REGIONS\n{}\n{temporal}",
            "=".repeat(78),
            self.event_count,
            blocks(roots),
            blocks(&barriers),
            blocks(&startup),
            boolean(ready),
            "-".repeat(78),
            "-".repeat(78)
        );
        if !blockers.is_empty() {
            writeln!(text, "BLOCKERS\n{}", "-".repeat(78)).unwrap();
            for b in blockers {
                writeln!(text, "- {b}").unwrap()
            }
            text.push('\n')
        }
        writeln!(text, "Notes\n{}", "-".repeat(78)).unwrap();
        for n in notes {
            writeln!(text, "- {n}").unwrap()
        }
        Ok(
            json!({"text":text,"data":{"software_sample_points":count,"canonical_hardware_events":self.event_count,"event_polling_roots":roots,
            "transparent_sample_barriers":barriers,"startup_or_control_samples":startup,"event_regions":regions,"sample_classifications":samples,
            "cfg_free_temporal_partition_ready":ready,"blockers":blockers,"notes":notes}}),
        )
    }
}
