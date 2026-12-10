//! Check the supplied relation without using the partition refinement algorithm.
//! The input rows are checkpoints already projected by the Verilator bridge.
use super::{Result, machine::Row};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct Certificate {
    pub reachable_checkpoints: usize,
    pub observable_classes: usize,
    pub transition_slots_checked: usize,
    pub constant_low_prefix_half_clocks: usize,
    pub constant_low_period_half_clocks: usize,
}

pub(super) fn check(
    raw: &[Row],
    high: &[bool],
    compact: &[Row],
    relation: &[usize],
) -> Result<Certificate> {
    if raw.is_empty()
        || relation.len() != raw.len()
        || high.len() != raw.len()
        || compact.is_empty()
        || relation[0] != 0
        || high[0]
    {
        return Err("FAIL: invalid initial checkpoint or relation dimensions".into());
    }
    let mut phase = vec![None; compact.len()];
    let mut seen = vec![false; raw.len()];
    let mut todo = vec![0];
    seen[0] = true;
    while let Some(i) = todo.pop() {
        let class = relation[i];
        let c = compact.get(class).ok_or("FAIL: absent quotient class")?;
        if phase[class]
            .replace(high[i])
            .is_some_and(|previous| previous != high[i])
            || !matches!(raw[i].out, 0 | 2 | 3)
            || c.out != raw[i].out
        {
            return Err(format!("FAIL: quotient phase or pad at checkpoint {i}").into());
        }
        for (input, &next) in raw[i].next.iter().enumerate() {
            if next >= raw.len() || high[i] == high[next] || c.next[input] != relation[next] {
                return Err(
                    format!("FAIL: quotient successor at checkpoint {i}, input {input}").into(),
                );
            }
            if !seen[next] {
                seen[next] = true;
                todo.push(next);
            }
        }
    }
    if seen.contains(&false) || phase.contains(&None) {
        return Err("FAIL: unreachable checkpoint or surplus quotient class".into());
    }
    // Input zero is admitted before, during and after boot: external GPIO Low,
    // the prescribed host reset during boot and inactive runtime reset. Following
    // this actual history to recurrence witnesses non-emptiness of infinite traces.
    let mut at = vec![usize::MAX; raw.len()];
    let (mut i, mut steps) = (0, 0);
    while at[i] == usize::MAX {
        at[i] = steps;
        steps += 1;
        i = raw[i].next[0];
    }
    Ok(Certificate {
        reachable_checkpoints: raw.len(),
        observable_classes: compact.len(),
        transition_slots_checked: 4 * raw.len(),
        constant_low_prefix_half_clocks: at[i],
        constant_low_period_half_clocks: steps - at[i],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_changed_pad_reset_transition_phase_initial_class_and_surplus_state() {
        let raw = vec![
            Row {
                out: 0,
                next: [1, 3, 1, 3],
            },
            Row {
                out: 2,
                next: [2; 4],
            },
            Row {
                out: 0,
                next: [3, 1, 3, 1],
            },
            Row {
                out: 2,
                next: [0; 4],
            },
        ];
        let compact = vec![
            Row {
                out: 0,
                next: [1; 4],
            },
            Row {
                out: 2,
                next: [0; 4],
            },
        ];
        let ids = [0, 1, 0, 1];
        let phase = [false, true, false, true];
        let cert = check(&raw, &phase, &compact, &ids).unwrap();
        assert_eq!(
            (
                cert.constant_low_prefix_half_clocks,
                cert.constant_low_period_half_clocks
            ),
            (0, 4)
        );
        for out in [0, 3] {
            let mut bad = compact.clone();
            bad[1].out = out;
            assert!(check(&raw, &phase, &bad, &ids).is_err());
        }
        let mut bad = compact.clone();
        bad[0].next[2] = 0;
        assert!(check(&raw, &phase, &bad, &ids).is_err());
        assert!(check(&raw, &phase, &compact, &[1, 0, 1, 0]).is_err());
        assert!(check(&raw, &[false, true, true, false], &compact, &ids).is_err());
        let mut extra = compact.clone();
        extra.push(extra[0].clone());
        assert!(check(&raw, &phase, &extra, &ids).is_err());
        let mut disconnected = raw;
        disconnected[0].next = [1; 4];
        disconnected[1].next = [0; 4];
        assert!(check(&disconnected, &phase, &compact, &ids).is_err());
    }
}
