//! Match active-low minterms that share both address inputs to a decoder bank.
use super::{gates::cut, *};

pub(super) fn bind<'a>(
    plan: &mut PackagePlan,
    part: &'a Value,
    complements: &BTreeMap<String, String>,
) -> Option<Vec<(&'a Value, Wires)>> {
    let mut groups: BTreeMap<[String; 2], BTreeMap<usize, String>> = BTreeMap::new();
    for (s, lanes) in &plan.selectors {
        for (f, t, y) in lanes {
            let Some((table, args)) = cut(s, f, t, complements) else {
                continue;
            };
            let [a, b] = args.as_slice() else { continue };
            let zeros = (!table) & 15;
            if zeros.count_ones() != 1 {
                continue;
            }
            let mut code = zeros.trailing_zeros() as usize;
            let mut inputs = [a.clone(), b.clone()];
            for (i, input) in inputs.iter_mut().enumerate() {
                if let Some(opposite) = complements.get(input)
                    && opposite < input
                {
                    *input = opposite.clone();
                    code ^= 1 << i;
                }
            }
            if inputs[0] > inputs[1] {
                inputs.swap(0, 1);
                code = (code >> 1) | ((code & 1) << 1);
            }
            groups
                .entry(inputs)
                .or_default()
                .entry(code)
                .or_insert_with(|| y.clone());
        }
    }
    let banks: Vec<_> = groups
        .into_iter()
        .filter(|(_, outputs)| outputs.len() > 1)
        .collect();
    let mut rows = Vec::new();
    let mut outputs_used = BTreeSet::new();
    let ids = &part["resource"]["pins"];
    let per = ids["enable_n"].as_array()?.len();
    for chunk in banks.chunks(per) {
        let mut w = pins(part, &[("VCC", "3V3"), ("GND", "GND")])?;
        for i in 0..per {
            let bank = chunk.get(i);
            w.insert(
                ids["enable_n"][i].as_u64()?,
                rail(u32::from(bank.is_none())),
            );
            for (j, port) in ["A", "B"].iter().enumerate() {
                w.insert(
                    ids[port][i].as_u64()?,
                    bank.map_or_else(|| rail(0), |(ins, _)| ins[j].clone()),
                );
            }
            for j in 0..4 {
                let y = bank.and_then(|(_, outputs)| outputs.get(&j));
                if let Some(y) = y {
                    outputs_used.insert(y.clone());
                }
                w.insert(
                    ids["Y"][4 * i + j].as_u64()?,
                    y.cloned().unwrap_or_else(|| "NC".into()),
                );
            }
        }
        rows.push((part, w));
    }
    for lanes in plan.selectors.values_mut() {
        lanes.retain(|(_, _, y)| !outputs_used.contains(y));
    }
    plan.selectors.retain(|_, v| !v.is_empty());
    Some(rows)
}
