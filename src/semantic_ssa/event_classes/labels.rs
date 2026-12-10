//! Identify simultaneous history edges and the first-to-last polling phase change.
use super::super::{Map, Model, Report, Set, polling};
use crate::edge_model::regions::{EdgeKind, ReachRegion};
use num_traits::ToPrimitive;
type Edge = (usize, usize);

pub(crate) struct Labels<'a> {
    history: Map<Edge, Vec<&'a str>>,
    levels: Map<Edge, (bool, bool)>,
}
impl<'a> Labels<'a> {
    pub(crate) fn new(
        model: &Model,
        region: &ReachRegion,
        events: impl Iterator<Item = (&'a str, &'a Set<usize>, &'a Set<usize>)>,
        polling: Option<&Report>,
    ) -> Self {
        let mut history: Map<_, Vec<_>> = Map::new();
        for (name, detectors, targets) in events {
            for e in &region.edges {
                if detectors.contains(&e.source) && targets.contains(&e.target) {
                    history.entry((e.source, e.target)).or_default().push(name);
                }
            }
        }
        let mut levels = Map::new();
        if let Some([phase]) = polling
            .and_then(|p| p.data["rows"].as_array())
            .map(Vec::as_slice)
        {
            for e in &region.edges {
                let Some((test, positive)) = model
                    .branch_conditions
                    .get(&e.source)
                    .and_then(|c| model.phase_test(c))
                else {
                    continue;
                };
                let level = match e.kind {
                    EdgeKind::True => positive,
                    EdgeKind::False => !positive,
                    EdgeKind::Goto => continue,
                };
                let state = match test {
                    polling::Test::State(n) if phase["state"] == n => true,
                    polling::Test::Gpio(_, bit)
                        if bit.to_u64().is_some_and(|n| phase["gpio_bit"] == n) =>
                    {
                        false
                    }
                    _ => continue,
                };
                levels.insert((e.source, e.target), (state, level));
            }
        }
        Self { history, levels }
    }
    pub(crate) fn classify(&self, path: &[Edge]) -> (Vec<&'a str>, Option<&'static str>) {
        let mut labels = Set::new();
        let (mut state, mut gpio) = (None, None);
        for edge in path {
            if let Some(names) = self.history.get(edge) {
                labels.extend(names.iter().copied());
            }
            match self.levels.get(edge) {
                Some(&(true, level)) => {
                    state.get_or_insert(level);
                }
                Some(&(false, level)) => gpio = Some(level),
                None => {}
            }
        }
        let phase = match (state, gpio) {
            (Some(true), Some(false)) => Some("PHEVT_FALL"),
            (Some(false), Some(true)) => Some("PHEVT_RISE"),
            _ => None,
        };
        (labels.into_iter().collect(), phase)
    }
}
