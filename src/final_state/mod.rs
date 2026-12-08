//! Prove the width of persistent storage from its data and control dependencies.
mod counted;
use crate::{integer::json_number, loop_bound, lower::IrBlock, width_infer::Inference};
use num_bigint::{BigUint, Sign};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub(crate) struct State {
    pub family: String,
    #[serde(serialize_with = "json_number")]
    pub width: BigUint,
    pub proof: String,
}

#[derive(Serialize, Default)]
pub(crate) struct Final {
    pub states: BTreeMap<String, State>,
    #[serde(serialize_with = "json_number")]
    pub total_bits: BigUint,
    pub unproven: Vec<String>,
}

fn decreasing(info: &loop_bound::Family) -> Option<(BigUint, String)> {
    let maximum = info.initial_constants.last()?;
    let zero_guard = info
        .branch_sites
        .iter()
        .flat_map(|site| &site.args)
        .any(|s| {
            let compact = s.replace(' ', "");
            compact.contains("!=0") || compact.contains("==0")
        });
    if info.initial_constants.first()?.sign() == Sign::Minus
        || info.decrement_constants.is_empty()
        || !info.increment_constants.is_empty()
        || !info.shift_left_amounts.is_empty()
        || !info.shift_right_amounts.is_empty()
        || !zero_guard
    {
        return None;
    }
    let steps = info
        .decrement_constants
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    Some((
        maximum.bits().max(1).into(),
        format!(
            "automatic recurrence proof: unsigned down-counter, init<= {maximum}, decrement={{{steps}}}, zero-guarded"
        ),
    ))
}

pub(crate) fn prove(
    blocks: &[IrBlock],
    inferred: &Inference,
    loops: &loop_bound::Analysis,
    executable: bool,
) -> Final {
    let counted = counted::prove(blocks, loops);
    let mut result = Final::default();
    for (family, width) in &inferred.families {
        let evidence = if width.status == "PROVEN" {
            Some((width.inferred_bits.clone(), "static width inference".into()))
        } else {
            loops
                .families
                .get(family)
                .and_then(decreasing)
                .or_else(|| counted.get(family).cloned())
                .or_else(|| {
                    // Each promoted slot is the value of an RV32 word store. If
                    // a smaller recurrence bound is unavailable, keep all bits.
                    (executable && width.status == "BOUND_REQUIRED").then(|| {
                        (
                            32u8.into(),
                            "full RV32 word for a loop-carried store".into(),
                        )
                    })
                })
        };
        if let Some((width, proof)) = evidence {
            result.total_bits += &width;
            result.states.insert(
                family.clone(),
                State {
                    family: family.clone(),
                    width,
                    proof,
                },
            );
        } else {
            result.unproven.push(family.clone())
        }
    }
    result
}
