//! Compose register updates across transparent input samples. Paths with the same
//! incoming result or the same continuation are represented by a multiplicity.
mod reports;
use super::{Design, Map, Result, Set, composition::Composition};
use crate::semantic_ssa::{event_classes::labels::Labels, events::CanonicalEvent};
type Edge = (usize, usize);
type Sample = Option<usize>;
type Continuations = Map<usize, Map<(Sample, Vec<Edge>), usize>>;
#[derive(Default)]
struct Group {
    paths: usize,
    states: Map<(Sample, Vec<usize>), usize>,
}
impl Group {
    fn add(&mut self, target: Sample, state: &[usize]) {
        self.paths += 1;
        *self.states.entry((target, state.to_vec())).or_default() += 1;
    }
}
struct Counts {
    software: usize,
    fused: usize,
    unique: usize,
    final_samples: Map<Sample, usize>,
    returns: bool,
}
impl Counts {
    fn collapse(&self) -> f64 {
        if self.fused == 0 {
            0.0
        } else {
            100.0 * (self.fused - self.unique) as f64 / self.fused as f64
        }
    }
}
fn fuse(
    physical: &mut Composition,
    group: &Group,
    follow: &Set<usize>,
    suffixes: &Continuations,
    root: Sample,
    preserve_root: bool,
) -> Result<Counts> {
    let mut ends = Map::new();
    let mut states = Set::new();
    for ((sample, state), &n) in &group.states {
        if let Some(target) =
            sample.filter(|b| follow.contains(b) && !(preserve_root && root == Some(*b)))
        {
            let paths = suffixes
                .get(&target)
                .ok_or_else(|| format!("KeyError: 'SAMPLE_BB{target:03}'"))?;
            for ((end, writes), &m) in paths {
                let mut after = state.clone();
                physical.apply(&mut after, writes);
                states.insert(after);
                *ends.entry(*end).or_default() += m * n;
            }
        } else {
            states.insert(state.clone());
            *ends.entry(*sample).or_default() += n;
        }
    }
    Ok(Counts {
        software: group.paths,
        fused: ends.values().sum(),
        unique: states.len(),
        returns: ends.keys().all(|&t| t == root),
        final_samples: ends,
    })
}
struct HardwareRow<'a> {
    event: &'a str,
    transparent: Set<usize>,
    counts: Counts,
}
struct VectorRow<'a> {
    events: Vec<&'a str>,
    counts: Counts,
}
pub(crate) struct Fused<'a> {
    hardware: Result<Vec<HardwareRow<'a>>>,
    vectors: Result<Vec<VectorRow<'a>>>,
}
impl Design<'_> {
    pub(crate) fn fused_events<'a>(
        &self,
        events: &'a [CanonicalEvent],
        by_event: &Map<&str, &Set<usize>>,
        hardware: bool,
        vector_region: Option<&str>,
    ) -> Fused<'a> {
        let transparent: Set<_> = by_event.values().flat_map(|s| s.iter().copied()).collect();
        let mut groups: Map<&str, Group> = events
            .iter()
            .map(|e| (e.event_id.as_str(), Group::default()))
            .collect();
        let mut vectors: Map<Vec<&str>, Group> = Map::new();
        let mut physical = self.composition();
        let mut suffixes = Continuations::new();
        let mut truncated = Vec::new();
        let mut roots = Map::new();
        for g in &self.graphs {
            let r = g.region;
            let sample = r.start_sample;
            roots.insert(r.name.as_str(), sample);
            let vector = vector_region == Some(&r.name);
            let suffix = sample.filter(|b| transparent.contains(b));
            if !hardware && !vector && suffix.is_none() {
                continue;
            }
            if let Some(b) = suffix {
                suffixes.entry(b).or_default();
            }
            let labels = Labels::new(
                self.ssa,
                r,
                events
                    .iter()
                    .filter(|e| vector || e.region == r.name)
                    .map(|e| (e.event_id.as_str(), &e.detector_blocks, &e.success_targets)),
                None,
            );
            let relevant: Set<_> = events
                .iter()
                .filter(|e| e.region == r.name)
                .map(|e| e.event_id.as_str())
                .collect();
            let order = g.boundary_priorities(g.return_depths().as_ref());
            let complete = r.visit_paths(200_000, |nodes, path| {
                let edges: Vec<_> = path.iter().map(|e| (e.source, e.target)).collect();
                let (names, _) = labels.classify(&edges);
                if names.is_empty() && suffix.is_none() {
                    return;
                }
                let target = r.path_target(nodes, &edges);
                let writes = physical.ordered_writes(&edges, &order);
                if !names.is_empty() {
                    let mut state = physical.initial();
                    physical.apply(&mut state, &writes);
                    if hardware {
                        for &name in &names {
                            if relevant.contains(name) {
                                groups.get_mut(name).unwrap().add(target, &state);
                            }
                        }
                    }
                    if vector {
                        vectors.entry(names).or_default().add(target, &state);
                    }
                }
                if let Some(b) = suffix {
                    *suffixes
                        .get_mut(&b)
                        .unwrap()
                        .entry((target, writes))
                        .or_default() += 1;
                }
            });
            if !complete {
                truncated.push((r.name.as_str(), sample));
            }
        }
        let hrows = (|| {
            if !hardware {
                return Ok(Vec::new());
            }
            if let Some((r, _)) = truncated.first() {
                return Err(format!("{r}: path enumeration truncated at 200000"));
            }
            events
                .iter()
                .map(|e| {
                    let name = e.event_id.as_str();
                    let follow = *by_event
                        .get(name)
                        .ok_or_else(|| format!("KeyError: '{name}'"))?;
                    Ok(HardwareRow {
                        event: name,
                        counts: fuse(
                            &mut physical,
                            &groups[name],
                            follow,
                            &suffixes,
                            roots[e.region.as_str()],
                            true,
                        )?,
                        transparent: follow.clone(),
                    })
                })
                .collect()
        })();
        let vrows = (|| {
            let Some(region) = vector_region else {
                return Ok(Vec::new());
            };
            let root = *roots
                .get(region)
                .ok_or_else(|| format!("KeyError: '{region}'"))?;
            if truncated.iter().any(|(r, _)| *r == region) {
                return Err("event-vector transition path enumeration truncated".into());
            }
            for b in &transparent {
                if !suffixes.contains_key(b) {
                    return Err(format!("KeyError: 'SAMPLE_BB{b:03}'"));
                }
                if truncated.iter().any(|(_, s)| *s == Some(*b)) {
                    return Err(format!("SAMPLE_BB{b:03}: truncated"));
                }
            }
            let mut groups: Vec<_> = vectors.into_iter().collect();
            groups.sort_by(|(a, g), (b, h)| h.paths.cmp(&g.paths).then(a.cmp(b)));
            groups
                .into_iter()
                .map(|(events, g)| {
                    Ok(VectorRow {
                        events,
                        counts: fuse(&mut physical, &g, &transparent, &suffixes, root, false)?,
                    })
                })
                .collect()
        })();
        Fused {
            hardware: hrows,
            vectors: vrows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        edge_model::regions::{Edge as Flow, EdgeKind, ReachRegion},
        semantic_ssa::{Model, check_reference},
    };
    #[test]
    fn retain_path_counts_when_events_share_a_transparent_continuation() {
        fn region(
            name: &str,
            start: usize,
            blocks: &[usize],
            exits: &[usize],
            edges: &[Edge],
        ) -> ReachRegion {
            ReachRegion {
                name: name.into(),
                start_sample: Some(start),
                blocks: blocks.iter().copied().collect(),
                exit_samples: exits.iter().copied().collect(),
                terminal_blocks: Set::new(),
                edges: edges
                    .iter()
                    .map(|&(source, target)| Flow {
                        source,
                        target,
                        kind: EdgeKind::Goto,
                    })
                    .collect(),
            }
        }
        let regions = [
            region(
                "start",
                0,
                &[1, 2, 3],
                &[4],
                &[(0, 1), (1, 2), (1, 3), (2, 4), (3, 4)],
            ),
            region(
                "SAMPLE_BB004",
                4,
                &[5, 6],
                &[0, 9],
                &[(4, 5), (4, 6), (5, 0), (6, 9)],
            ),
        ];
        let ssa = Model::default();
        let design = Design::new(
            &ssa,
            &Map::from([("x".into(), 2.into())]),
            &regions,
            &[],
            &[],
        )
        .unwrap();
        let events = [("a", 0, 1), ("b", 1, 2)].map(|(name, a, b)| CanonicalEvent {
            event_id: name.into(),
            region: "start".into(),
            latch: "pin".into(),
            gpio_bit: 0.into(),
            edge: "RISE",
            qualifiers: vec![],
            source_candidates: vec![],
            detector_blocks: Set::from([a]),
            success_targets: Set::from([b]),
        });
        let four = Set::from([4]);
        let empty = Set::new();
        let result = design.fused_events(
            &events,
            &Map::from([("a", &four), ("b", &empty)]),
            true,
            Some("start"),
        );
        check_reference(
            result.hardware_report().unwrap(),
            "75e1619dec9f1d0c1fb22775c566876aea1fe1316f9acadbdb40ce97bcb8b629",
            "b0c577be168106fabb7af2387df7f2ddcaf860caa1624cbac26bcb3016b06a04",
        );
        check_reference(
            result.vector_report().unwrap(),
            "2e0f5536788005bf12d158a76f0d6b43f3de72d877bfe74d9472e3bbbad914ab",
            "4300ab9f84f3330455320c92238331be00aae76dc02e01980a7bd917cc30284c",
        );
    }
}
