//! Linear scan over the same topological order as the word worker. Reserve
//! four 32-bit register slots (sixteen byte registers on AVR); the remainder
//! is available for addresses, short-lived operands, the ABI and peripheral IO.
use super::*;

pub(super) fn word_accesses(
    c: &Circuits,
    cuts: &BTreeMap<usize, Replacement>,
    m: &Machine,
) -> (usize, usize, usize) {
    let order = c.needed(cuts);
    let inputs = |id: usize| cuts.get(&id).map_or(&c.nets[&id].inputs, |r| &r.sources);
    let mut end = BTreeMap::new();
    for &id in &order {
        for &input in inputs(id) {
            end.insert(input, id);
        }
    }
    for state in &c.storage {
        end.insert(state.d, usize::MAX);
    }
    let lanes = |id| {
        let n = &c.nets[&id];
        m.lanes(32 - (n.variable_mask | n.fixed_ones).leading_zeros())
    };
    let mut live = BTreeMap::<usize, usize>::new();
    let mut loads = 0;
    let mut stores = 0;
    let mut materialize = 0;
    let mut read = |id: usize, loads: &mut usize| {
        if c.nets[&id].op == "literal" {
            // One immediate move per native lane; a larger Thumb constant can use a literal load.
            if m.bits == 32 && c.nets[&id].value.unwrap_or(0) > 255 {
                *loads += 1;
            } else {
                materialize += lanes(id);
            }
        } else {
            *loads += lanes(id);
        }
    };
    for id in order {
        for &input in inputs(id) {
            if !live.contains_key(&input) {
                read(input, &mut loads);
            }
        }
        live.retain(|v, _| end[v] > id);
        let n = &c.nets[&id];
        let fits = live.values().sum::<usize>() + lanes(id) <= 4 * m.lanes(32);
        if fits {
            if matches!(n.op, "previous" | "literal") {
                read(id, &mut loads);
            }
            live.insert(id, lanes(id));
        } else if !matches!(n.op, "literal" | "previous") {
            stores += lanes(id);
        }
    }
    for state in &c.storage {
        if !live.contains_key(&state.d) {
            read(state.d, &mut loads);
        }
        stores += lanes(state.d);
    }
    (loads, stores, materialize)
}
