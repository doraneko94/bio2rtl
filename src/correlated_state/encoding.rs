use crate::combinations::combinations;
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct Feature {
    pub inputs: Vec<usize>,
    pub values: u8,
    separates: u32,
}
pub(super) fn best(width: usize, bits: usize, patterns: &[u8]) -> Option<Vec<Feature>> {
    let mut features = Vec::new();
    let mut by_values = BTreeMap::new();
    let pairs = patterns.len() * (patterns.len() - 1) / 2;
    let required = (1u32 << pairs) - 1;
    for size in 1..=width {
        combinations::<()>(width, size, |inputs| {
            let mask = inputs.iter().fold(0, |m, &i| m | (1 << (width - 1 - i)));
            let values = patterns
                .iter()
                .enumerate()
                .fold(0u8, |m, (i, &p)| m | (u8::from(p & mask != 0) << i));
            if values == 0 || values.count_ones() as usize == patterns.len() {
                return None;
            }
            // The tuples are visited by input count, then lexical order. Later
            // ORs with the same column can only increase the selection score.
            if by_values.insert(values, ()).is_some() {
                return None;
            }
            let mut separates = 0;
            for i in 0..patterns.len() {
                for j in 0..i {
                    separates = (separates << 1) | u32::from(((values >> i) ^ (values >> j)) & 1)
                }
            }
            features.push(Feature {
                inputs: inputs.to_vec(),
                values,
                separates,
            });
            None
        });
    }
    let mut best: Option<Vec<usize>> = None;
    let mut best_cost = usize::MAX;
    combinations::<()>(features.len(), bits, |selected| {
        let covered = selected.iter().fold(0, |m, &i| m | features[i].separates);
        if covered != required {
            return None;
        }
        let cost = selected.iter().map(|&i| features[i].inputs.len()).sum();
        if cost < best_cost
            || (cost == best_cost
                && best.as_ref().is_none_or(|old| {
                    selected
                        .iter()
                        .map(|&i| &features[i].inputs)
                        .lt(old.iter().map(|&i| &features[i].inputs))
                }))
        {
            best_cost = cost;
            best = Some(selected.to_vec());
        }
        None
    });
    best.map(|ids| ids.into_iter().map(|i| features[i].clone()).collect())
}
