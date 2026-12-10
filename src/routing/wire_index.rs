//! Inclusive rectangle queries over axis-aligned routed segments. Retain wire
//! indices so callers can reproduce the audit's original diagnostic ordering.
use super::Segment;
use std::collections::BTreeMap;

struct Interval {
    start: i32,
    end: i32,
    largest_end: i32,
    id: usize,
}

pub(super) struct WireIndex {
    lines: [BTreeMap<i32, Vec<Interval>>; 2],
}

impl WireIndex {
    pub(super) fn new(segments: impl IntoIterator<Item = Segment>) -> Self {
        let mut lines: [BTreeMap<i32, Vec<Interval>>; 2] = Default::default();
        for (id, s) in segments.into_iter().enumerate() {
            let axis = usize::from(!s.horizontal());
            lines[axis]
                .entry(s.0[1 - axis])
                .or_default()
                .push(Interval {
                    start: s.0[axis],
                    end: s.0[axis + 2],
                    largest_end: 0,
                    id,
                });
        }
        for line in lines.iter_mut().flat_map(|map| map.values_mut()) {
            line.sort_unstable_by_key(|interval| interval.start);
            let mut end = i32::MIN;
            for interval in line {
                end = end.max(interval.end);
                interval.largest_end = end;
            }
        }
        Self { lines }
    }
    pub(super) fn query(&self, rect: [i32; 4], radius: i32, ids: &mut Vec<usize>) {
        ids.clear();
        for (axis, direction) in self.lines.iter().enumerate() {
            let cross = 1 - axis;
            let lo = rect[axis].saturating_sub(radius);
            let hi = rect[axis + 2].saturating_add(radius);
            for line in direction
                .range(rect[cross].saturating_sub(radius)..=rect[cross + 2].saturating_add(radius))
                .map(|(_, v)| v)
            {
                let first = line.partition_point(|r| r.largest_end < lo);
                for r in line[first..].iter().take_while(|r| r.start <= hi) {
                    if r.end >= lo {
                        ids.push(r.id);
                    }
                }
            }
        }
        ids.sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rectangle_queries_match_exhaustive_inclusive_intersection() {
        let lines = [
            Segment::new((-40, 0), (90, 0)),
            Segment::new((-2, 0), (2, 0)),
            Segment::new((25, 0), (33, 0)),
            Segment::new((20, -10), (20, 28)),
            Segment::new((20, 28), (20, 28)),
            Segment::new((20, -15), (20, 0)),
        ];
        let index = WireIndex::new(lines);
        let mut hits = Vec::new();
        for x in -45..98 {
            for y in [-21, 0, 10, 28] {
                for radius in [0, 9, 37] {
                    index.query([x, y, x + 3, y + 1], radius, &mut hits);
                    let expected = lines
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            s.0[0] <= x + 3 + radius
                                && s.0[2] >= x - radius
                                && s.0[1] <= y + 1 + radius
                                && s.0[3] >= y - radius
                        })
                        .map(|(id, _)| id)
                        .collect::<Vec<_>>();
                    assert_eq!(hits, expected);
                }
            }
        }
    }
}
