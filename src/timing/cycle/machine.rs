//! Observable quotient of the official half-clock machine under a fixed host.
use super::Result;
use crate::timing::oracle::{Bridge, Sample};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Row {
    pub out: u8,          // enable, then driven value
    pub next: [usize; 4], // input GPIO in bit 0, runtime reset in bit 1
}
pub(super) struct Reference {
    pub rows: Vec<Row>,
    pub high: Vec<bool>,
    pub boot: usize,
    pub steps: usize,
    pub quantum_enable: Vec<u8>,
}
fn pad(s: Sample, output: u8) -> Result<u8> {
    let mask = 1u32 << output;
    if s.oe & !mask != 0 {
        return Err(format!("UNSUPPORTED: undeclared driven GPIO {:#x}", s.oe & !mask).into());
    }
    Ok(if s.oe == 0 {
        0
    } else {
        2 | u8::from(s.data & mask != 0)
    })
}
pub(super) fn explore(
    mut bridge: Bridge,
    input: u8,
    output: u8,
    sampled: bool,
) -> Result<Reference> {
    let first = bridge.read()?;
    let boot = match (sampled, bridge.cold_boot_half_cycles) {
        (true, None) if first.quantum_enable.is_some() => 0,
        (false, Some(n)) if n > 0 => n,
        _ => return Err("incompatible initial checkpoint or host profile".into()),
    };
    let mut quantum = Vec::new();
    if sampled {
        quantum.push(first.quantum_enable.unwrap());
    }
    if first.id != 0 {
        return Err("invalid initial checkpoint".into());
    }
    let mut states = vec![(0usize, pad(first, output)?)];
    let mut rows = Vec::new();
    let mut high = Vec::new();
    let mut steps = 0;
    while rows.len() < states.len() {
        let first = rows.len();
        let end = states.len().min(first + 128);
        let count = |depth| {
            if sampled || depth < boot { 2 } else { 4 }
        };
        let expected = states[first..end]
            .iter()
            .map(|&(depth, _)| count(depth))
            .sum();
        let batch = bridge.cycle_batch(first, end - first, input, expected)?;
        let mut cursor = 0;
        for id in first..end {
            let (depth, out) = states[id];
            let samples = &batch[cursor..cursor + count(depth)];
            cursor += samples.len();
            steps += samples.len();
            let mut next = [0; 4];
            for (i, &s) in samples.iter().enumerate() {
                let observed = pad(s, output)?;
                if s.id == states.len() {
                    states.push((depth + 1, observed));
                    if sampled {
                        quantum.push(s.quantum_enable.ok_or("missing Quantum observer")?);
                    }
                }
                let &(n, o) = states.get(s.id).ok_or("noncontiguous checkpoint")?;
                if n % 2 == depth % 2 || o != observed {
                    return Err("inconsistent checkpoint phase or observation".into());
                }
                if sampled && s.quantum_enable != Some(quantum[s.id]) {
                    return Err("inconsistent Quantum enable at checkpoint recurrence".into());
                }
                next[i] = s.id;
            }
            if samples.len() == 2 {
                next[2] = next[0];
                next[3] = next[1];
            }
            if depth % 2 == 1 && next.iter().any(|&j| states[j].1 != out) {
                return Err("UNSUPPORTED: GPIO changes on a falling reference clock".into());
            }
            high.push(depth % 2 == 1);
            rows.push(Row { out, next });
        }
        if first / 100_000 != end / 100_000 {
            eprintln!(
                "Official cycle proof: {end} checkpoints expanded, {} discovered",
                states.len()
            );
        }
    }
    Ok(Reference {
        rows,
        high,
        boot,
        steps,
        quantum_enable: quantum,
    })
}

// Greatest output-preserving deterministic bisimulation. Labels are assigned in
// discovery order so the initial class remains zero and numbering is reproducible.
pub(super) fn minimize(rows: &[Row], high: &[bool]) -> (Vec<Row>, Vec<usize>) {
    let mut blocks = vec![Vec::new(); 8];
    for (i, (row, &phase)) in rows.iter().zip(high).enumerate() {
        blocks[2 * usize::from(row.out) + usize::from(phase)].push(i);
    }
    blocks.retain(|b| !b.is_empty());
    let mut classes = vec![0; rows.len()];
    let mut positions = vec![0; rows.len()];
    for (class, block) in blocks.iter().enumerate() {
        for (pos, &i) in block.iter().enumerate() {
            classes[i] = class;
            positions[i] = pos;
        }
    }
    // Reverse adjacency with one link per concrete transition. After a split
    // only the smaller half is a new splitter unless both halves were pending.
    let mut first = vec![[usize::MAX; 4]; rows.len()];
    let mut link = vec![[usize::MAX; 4]; rows.len()];
    for (i, row) in rows.iter().enumerate() {
        for (x, &to) in row.next.iter().enumerate() {
            link[i][x] = std::mem::replace(&mut first[to][x], i);
        }
    }
    let mut work = (0..blocks.len()).collect::<VecDeque<_>>();
    let mut queued = vec![true; blocks.len()];
    while let Some(splitter) = work.pop_front() {
        queued[splitter] = false;
        let targets = blocks[splitter].clone();
        for x in 0..4 {
            let mut incoming = HashMap::<usize, Vec<usize>>::new();
            for &to in &targets {
                let mut from = first[to][x];
                while from != usize::MAX {
                    incoming.entry(classes[from]).or_default().push(from);
                    from = link[from][x];
                }
            }
            for (old, members) in incoming {
                if members.len() == blocks[old].len() {
                    continue;
                }
                let new = blocks.len();
                for (pos, &i) in members.iter().enumerate() {
                    let previous = positions[i];
                    blocks[old].swap_remove(previous);
                    if let Some(&moved) = blocks[old].get(previous) {
                        positions[moved] = previous;
                    }
                    classes[i] = new;
                    positions[i] = pos;
                }
                blocks.push(members);
                queued.push(false);
                let add = if queued[old] || blocks[new].len() <= blocks[old].len() {
                    new
                } else {
                    old
                };
                queued[add] = true;
                work.push_back(add);
            }
        }
    }
    let mut rename = vec![usize::MAX; blocks.len()];
    let mut representatives = Vec::new();
    for (i, class) in classes.iter_mut().enumerate() {
        if rename[*class] == usize::MAX {
            rename[*class] = representatives.len();
            representatives.push(i);
        }
        *class = rename[*class];
    }
    let compact: Vec<_> = representatives
        .iter()
        .map(|&i| Row {
            out: rows[i].out,
            next: rows[i].next.map(|j| classes[j]),
        })
        .collect();
    (compact, classes)
}

#[derive(Serialize)]
pub(super) struct ClockState {
    pub out: u8,
    pub next: [usize; 16], // sampled falling pair in bits 3:2; rising pair in bits 1:0
}
/// One rising-edge state register. Any information from a falling input that
/// is observable at a later rise is retained by the mapper.
pub(super) fn rising(half: &[Row]) -> Vec<ClockState> {
    let mut ids = HashMap::new();
    let mut sequence = vec![None];
    let mut result = Vec::new();
    while result.len() < sequence.len() {
        let state: Option<usize> = sequence[result.len()];
        let mut next = [0; 16];
        for (i, n) in next.iter_mut().enumerate() {
            let low = state.map_or(0, |s| half[s].next[i >> 2]);
            let target = half[low].next[i & 3];
            *n = *ids.entry(target).or_insert_with(|| {
                let id = sequence.len();
                sequence.push(Some(target));
                id
            });
        }
        result.push(ClockState {
            out: half[state.unwrap_or(0)].out,
            next,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Row, minimize};
    #[test]
    fn refinement_preserves_long_delays_phase_and_distinct_ordered_inputs() {
        let mut rows = Vec::new();
        let mut high = Vec::new();
        // Two copies of the same delay chain, with different raw state IDs.
        for i in 0..512 {
            let t = if i % 256 == 255 { i } else { i + 1 };
            let base = i / 256 * 256;
            rows.push(Row {
                out: u8::from(i % 256 == 255) * 2,
                next: [t, t, base, base],
            });
            high.push(i % 2 == 1);
        }
        let (compact, ids) = minimize(&rows, &high);
        assert_eq!(compact.len(), 256);
        assert_eq!(ids[..256], ids[256..]);
        assert_eq!(compact[254].next, [255, 255, 0, 0]);
    }
}
