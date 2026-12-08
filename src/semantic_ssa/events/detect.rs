use super::*;
use std::collections::{VecDeque, btree_map::Entry};
type Key = (String, String, &'static str, usize, usize, Vec<String>);
pub(super) struct Search<'a, 'm> {
    pub region: &'a ReachRegion,
    pub succ: Map<usize, Vec<Edge>>,
    pub atoms: &'a Map<usize, (Test<'m>, bool)>,
    pub depth: usize,
    pub found: &'a mut Map<Key, Candidate>,
}
fn truth(k: EdgeKind) -> Option<bool> {
    match k {
        EdgeKind::True => Some(true),
        EdgeKind::False => Some(false),
        EdgeKind::Goto => None,
    }
}
fn qualifier(atom: &Test<'_>, level: bool) -> String {
    let v = u8::from(level);
    match atom {
        Test::Gpio(b, bit) => format!("GPIO@BB{b:03}[{bit}]={v}"),
        Test::State(n) | Test::Physical(n) => format!("STATE({n})={v}"),
    }
}
struct Hit<'a> {
    latch: &'a Latch,
    sample: Option<usize>,
    current: bool,
    edge: Edge,
    path: Vec<usize>,
    qualifiers: Vec<String>,
}
impl Search<'_, '_> {
    fn insert(found: &mut Map<Key, Candidate>, region: &str, hit: Hit<'_>, keep_shortest: bool) {
        let name = if hit.current { "RISE" } else { "FALL" };
        let e = hit.edge;
        let key = (
            region.into(),
            hit.latch.family.clone(),
            name,
            e.source,
            e.target,
            hit.qualifiers.clone(),
        );
        match found.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(Candidate {
                    event_id: String::new(),
                    region: region.into(),
                    sample_block: hit.sample,
                    family: hit.latch.family.clone(),
                    gpio_bit: hit.latch.bit.clone(),
                    edge: name,
                    current_level: u8::from(hit.current),
                    previous_level: u8::from(!hit.current),
                    detector_block: e.source,
                    success_target: e.target,
                    path_blocks: hit.path,
                    qualifiers: hit.qualifiers,
                    matching_paths: 1,
                });
            }
            Entry::Occupied(slot) => {
                let c = slot.into_mut();
                c.matching_paths += 1;
                if keep_shortest && hit.path.len() < c.path_blocks.len() {
                    c.path_blocks = hit.path
                }
            }
        }
    }
    pub fn level_then_history(&mut self, latch: &Latch) {
        for (&start, (atom, pos)) in self.atoms {
            if !matches!(atom,Test::Gpio(_,n) if *n==latch.bit)
                || (self.region.start_sample != Some(start) && !self.region.blocks.contains(&start))
            {
                continue;
            }
            for first in self.succ.get(&start).into_iter().flatten() {
                let Some(first_truth) = truth(first.kind) else {
                    continue;
                };
                let current = *pos == first_truth;
                let mut work = VecDeque::from([(
                    first.target,
                    vec![(start, first_truth)],
                    vec![start, first.target],
                    1usize,
                )]);
                let mut seen = Set::new();
                while let Some((b, decisions, path, depth)) = work.pop_front() {
                    if depth >= self.depth {
                        continue;
                    }
                    let tests = self.atoms.get(&b);
                    if matches!(tests,Some((Test::Gpio(_,bit),_)) if *bit==latch.bit) {
                        continue;
                    }
                    for &e in self.succ.get(&b).into_iter().flatten() {
                        let mut path = path.clone();
                        path.push(e.target);
                        let Some((atom, pos)) = tests else {
                            if e.kind == EdgeKind::Goto {
                                work.push_back((e.target, decisions.clone(), path, depth + 1))
                            }
                            continue;
                        };
                        let Some(t) = truth(e.kind) else { continue };
                        if matches!(atom,Test::State(n)|Test::Physical(n) if *n==latch.family) {
                            if (*pos == t) == current {
                                continue;
                            }
                            let qs: Set<_> = decisions[1..]
                                .iter()
                                .filter_map(|(b, t)| {
                                    let (a, pos) = &self.atoms[b];
                                    (!matches!(a,Test::Gpio(_,n) if *n==latch.bit))
                                        .then(|| qualifier(a, *pos == *t))
                                })
                                .collect();
                            Self::insert(
                                self.found,
                                &self.region.name,
                                Hit {
                                    latch,
                                    sample: latch.sample_block,
                                    current,
                                    edge: e,
                                    path,
                                    qualifiers: qs.into_iter().collect(),
                                },
                                true,
                            )
                        } else {
                            let mut ds = decisions.clone();
                            ds.push((b, t));
                            if seen.insert((e.target, ds.clone())) {
                                work.push_back((e.target, ds, path, depth + 1))
                            }
                        }
                    }
                }
            }
        }
    }
    pub fn history_then_level(
        &mut self,
        latch: &Latch,
        cmp: usize,
        sample: usize,
        changed: EdgeKind,
    ) {
        for first in self
            .succ
            .get(&cmp)
            .into_iter()
            .flatten()
            .filter(|e| e.kind == changed)
        {
            let mut work = VecDeque::from([(first.target, vec![cmp, first.target], 0usize)]);
            let mut seen = Set::new();
            while let Some((b, path, depth)) = work.pop_front() {
                if depth >= self.depth || !seen.insert(b) {
                    continue;
                }
                for &e in self.succ.get(&b).into_iter().flatten() {
                    let mut path = path.clone();
                    path.push(e.target);
                    match self.atoms.get(&b) {
                        Some((Test::Gpio(_, bit), pos)) if *bit == latch.bit => {
                            if let Some(t) = truth(e.kind) {
                                Self::insert(
                                    self.found,
                                    &self.region.name,
                                    Hit {
                                        latch,
                                        sample: Some(sample),
                                        current: *pos == t,
                                        edge: e,
                                        path,
                                        qualifiers: Vec::new(),
                                    },
                                    false,
                                )
                            }
                        }
                        None if e.kind == EdgeKind::Goto => {
                            work.push_back((e.target, path, depth + 1))
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}
