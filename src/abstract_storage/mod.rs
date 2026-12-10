//! Apply storage reductions justified by per-register abstract domains.
pub(crate) mod analysis;
mod transition;
mod verify;
use crate::event_relation::{write_json, write_text};
use crate::semantic_json::{array, int, ints, items, name, truthy};
use crate::xschem::read_json;
use clap::Parser;
use serde_json::{Value, json};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::ffi::OsString;
use std::fmt::Write;
use std::path::PathBuf;
const MODEL: &str = "FSE_PER_REGISTER_CARTESIAN_OVERAPPROX_V1";
type Result<T> = std::result::Result<T, String>;
fn number(v: &Value, k: &str, default: i64) -> Result<i64> {
    v.get(k).map(int).transpose().map(|v| v.unwrap_or(default))
}
fn by_id<'a>(rows: &'a Value, key: &str) -> Result<Map<&'a str, &'a Value>> {
    array(rows)?
        .iter()
        .map(|v| Ok((name(&v[key])?, v)))
        .collect()
}
fn count_bits(v: i64, bit: i64) -> bool {
    let shift = u32::try_from(bit).unwrap_or(u32::MAX);
    v.checked_shr(shift).unwrap_or(if v < 0 { -1 } else { 0 }) & 1 != 0
}
#[derive(Parser)]
struct Annotate {
    #[arg(long)]
    dedicated_ir: PathBuf,
    #[arg(long)]
    analysis: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
pub(crate) fn annotate(args: &[OsString]) -> Result<String> {
    let a = Annotate::parse_from(args);
    let mut ir: Value = read_json(&a.dedicated_ir)?;
    let proof: Value = read_json(&a.analysis)?;
    let rows = by_id(&proof["state_rows"], "state")?;
    let gpio = by_id(&proof["packed_gpio_state"], "register")?;
    let mask_bits = i64::from(
        crate::event_dependencies::word(&ir["startup"]["gpio_mask_constant"])?.count_ones(),
    );
    let (mut before, mut after) = (1, 1);
    let mut registers = Vec::new();
    for reg in array(&ir["architectural_registers"])? {
        let id = name(&reg["id"])?;
        let kind = name(&reg["kind"])?;
        let width = int(&reg["width"])?;
        let mut row = json!({"register":id,"kind":kind,"semantic_width":width,"provenance":reg["provenance"]});
        if kind == "GPIO" {
            before += mask_bits;
            let g = gpio
                .get(id)
                .ok_or_else(|| format!("missing GPIO proof for {id}"))?;
            let bits = int(&g["storage_bits"])?;
            let vals = ints(&g["reachable_masked_values"])?;
            row["proof"] = json!("MATERIALIZED_GPIO_RULE_NONDETERMINISTIC_OVERAPPROX");
            row["mask"] = json!(int(&g["mask"])?);
            row["reachable_values"] = json!(vals);
            for k in [
                "constant_zero_bits",
                "constant_one_bits",
                "materialized_rules",
            ] {
                row[k] = g[k].clone();
            }
            if bits == 0 {
                row["storage_kind"] = json!("CONST");
                row["constant_value"] = json!(match vals.first() {
                    Some(v) => *v,
                    None => int(&g["reset_masked"])?,
                });
            } else {
                row["storage_kind"] = json!("PACKED_MASK_BITS");
                row["stored_bits"] = g["variable_bits"].clone();
                row["equal_bit_groups_candidate"] = json!([]);
            }
            row["storage_bits"] = json!(bits);
            after += bits;
        } else {
            before += width;
            let prov = name(&reg["provenance"])?;
            let r = rows.get(prov).ok_or_else(|| {
                format!("missing abstract storage row for {id} provenance={prov}")
            })?;
            let vals = ints(&r["reachable_values_upper_bound"])?;
            let nw = int(&r["natural_width"])?;
            row["proof"] = json!(MODEL);
            row["reachable_values_upper_bound"] = json!(vals);
            row["recurrence_classes"] = r.get("recurrence_classes").cloned().unwrap_or(json!({}));
            let (kind, bits) = if nw == 0 {
                row["constant_value"] = json!(vals.first().ok_or("empty constant storage domain")?);
                ("CONST", 0)
            } else if nw < width {
                ("NARROW_ZERO_EXTEND", nw)
            } else {
                ("DIRECT", width)
            };
            row["storage_kind"] = json!(kind);
            row["storage_bits"] = json!(bits);
            after += bits;
            let info = i64::from(usize::BITS - vals.len().saturating_sub(1).leading_zeros());
            if nw != 0 && info < nw {
                row["sparse_encoding_candidate"] = json!({"storage_bits":info,"values":vals,"automatic":false,"reason":"candidate only; encoding/decoder cost not proven area-positive"});
            }
        }
        registers.push(row);
    }
    let mut sched = Vec::new();
    for s in items(&ir["scheduler_owned_sources"]) {
        let source = name(&s["source"])?;
        let r = rows
            .get(source)
            .ok_or_else(|| format!("missing scheduler proof for {source}"))?;
        let bits = int(&r["natural_width"])?;
        let vals = ints(&r["reachable_values_upper_bound"])?;
        let cn = if bits == 0 {
            Some(*vals.first().ok_or("empty constant scheduler domain")?)
        } else {
            None
        };
        sched.push(json!({"scheduler":s["id"],"source":source,"role":s["role"],"storage_kind":if bits==0{"CONST"}else{"DIRECT"},
            "storage_bits":bits,"reachable_values_upper_bound":vals,"constant_value":cn,"proof":MODEL}));
        before += number(s, "width", 1)?;
        after += bits;
    }
    let expected = int(&proof["storage_summary"]["total_natural_bits"])?;
    if after != expected {
        return Err(format!(
            "annotation storage total {after} != analysis total {expected}"
        ));
    }
    ir["storage_optimization"] = json!({"version":3,"proof_model":MODEL,"semantic_relation_preserved":true,"safe_storage_proof":true,
        "source_transitions":int(&proof["source_transitions"])?,"analysis_iterations":int(&proof["iterations"])?,
        "final_potential_transition_rows":int(&proof["final_potential_transition_rows"])?,"expression_full_domain_fallbacks":int(&proof["expression_full_domain_fallbacks"])?,
        "preoptimization_storage_upper_bound_bits":before,"natural_storage_bits":after,"active_run_storage_bits":1,"register_storage":registers,"scheduler_storage":sched,
        "policy":{"drop_constant_state":true,"natural_width_narrowing":true,"gpio_rule_overapproximation":true,"scheduler_reachability_used_for_elimination":false,
            "exact_joint_reachability_required":false,"cross_state_guard_correlations_used_for_elimination":false,"sparse_value_encoding":false,"equal_bit_coalescing":false,
            "derived_state_elimination":false,"joint_fsm_reencoding":false},
        "notes":["The Dedicated Event architectural relation and guard-minimized rule set are not rewritten by this annotation.",
            "Non-GPIO narrowing is justified by a monotone per-register Cartesian over-approximation of all feasibility-proven source transitions.",
            "Unsupported state correlations are ignored and therefore can only widen abstract domains.",
            "GPIO packed-bit storage is justified independently by nondeterministic closure over all materialized GPIO update rules.",
            "No scheduler reachability, protocol identity, BB identity, transition ID, sparse recoding, or joint FSM recoding is used for elimination."]});
    write_json(&a.output, &ir)?;
    Ok(format!(
        "storage={before}->{after} bit\nproof_model={MODEL}\n{}\n",
        a.output.display()
    ))
}
#[derive(Parser)]
struct Pack {
    #[arg(long)]
    source_ir: PathBuf,
    #[arg(long)]
    output_ir: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
pub(crate) fn pack(args: &[OsString]) -> Result<String> {
    let a = Pack::parse_from(args);
    let mut ir: Value = read_json(&a.source_ir)?;
    let plan = &mut ir["storage_optimization"];
    if plan["proof_model"] != MODEL || !truthy(&plan["safe_storage_proof"]) {
        return Err("FAIL: packed-mask elimination requires the accepted FSE Cartesian over-approximation storage proof".into());
    }
    let mut saved = 0;
    let mut changes = Vec::new();
    let mut details = String::new();
    if let Some(rows) = plan
        .get_mut("register_storage")
        .and_then(Value::as_array_mut)
    {
        for r in rows {
            let kind = r["storage_kind"].as_str().unwrap_or_default().to_owned();
            let old = number(r, "storage_bits", 0)?;
            let sem = number(r, "semantic_width", 0)?;
            let values = items(&r["reachable_values_upper_bound"])
                .iter()
                .map(int)
                .collect::<Result<Vec<_>>>()?;
            if r["kind"] == "GPIO"
                || !matches!(kind.as_str(), "DIRECT" | "NARROW_ZERO_EXTEND")
                || old <= 0
                || values.is_empty()
            {
                continue;
            }
            let first = values[0];
            let varying = values.iter().fold(0, |mask, &v| mask | (v ^ first));
            let mut stored = Vec::new();
            let mut zeros = Vec::new();
            let mut ones = Vec::new();
            let phys = if kind == "DIRECT" { sem } else { old };
            for bit in 0..sem {
                if count_bits(varying, bit) {
                    if bit < phys {
                        stored.push(bit);
                    }
                } else if count_bits(first, bit) {
                    ones.push(bit);
                } else {
                    zeros.push(bit);
                }
            }
            let new = stored.len() as i64;
            if new >= old {
                continue;
            }
            if phys > sem {
                return Err(format!(
                    "{}: nonconstant omitted bit outside semantic width",
                    r["register"]
                ));
            }
            let id = name(&r["register"])?.to_owned();
            let change = json!({"register":id,"old_bits":old,"new_bits":new,"stored_bits":stored,"constant_zero_bits":zeros,"constant_one_bits":ones,"saved_bits":old-new,"reachable_values_upper_bound":values});
            r["storage_kind"] = json!("PACKED_MASK_BITS");
            r["storage_bits"] = json!(new);
            for k in ["stored_bits", "constant_zero_bits", "constant_one_bits"] {
                r[k] = change[k].clone();
            }
            r["packed_mask_bit_proof"] =
                json!("FSE_PER_REGISTER_CARTESIAN_OVERAPPROX_V1_CONSTANT_SEMANTIC_BITS");
            r["source_storage_kind"] = json!(kind);
            r["source_storage_bits"] = json!(old);
            writeln!(details,"{id}: {old} -> {new} bits; stored semantic bits={stored:?}; const0={zeros:?}; const1={ones:?}; values={values:?}").unwrap();
            changes.push(change);
            saved += old - new;
        }
    }
    let before = number(plan, "natural_storage_bits", -1)?;
    if before < 0 {
        return Err("FAIL: source storage total missing".into());
    }
    let after = before - saved;
    plan["natural_storage_bits"] = json!(after);
    plan["version"] = json!(number(plan, "version", 0)?.max(4));
    plan["policy"]["interior_constant_bit_elimination"] = json!(true);
    plan["policy"]["sparse_value_encoding"] = json!(false);
    plan.as_object_mut().ok_or("invalid storage plan")?.entry("notes").or_insert(json!([])).as_array_mut().ok_or("invalid storage notes")?.push(json!("Non-GPIO semantic bits proven constant over the FSE Cartesian reachable-value upper bound may be replaced by constants; remaining non-contiguous semantic bits are packed without recoding."));
    plan["packed_mask_candidate"] = json!({"source_storage_bits":before,"candidate_storage_bits":after,"saved_bits":saved,"changed_registers":changes,"semantic_recoding":false});
    write_json(&a.output_ir, &ir)?;
    let report = format!(
        "BIO2RTL INTERIOR CONSTANT-BIT PACKED STORAGE CANDIDATE\n{}\nsource storage bits    : {before}\ncandidate storage bits : {after}\nsaved physical bits    : {saved}\n\n{details}\nThis is wiring-only bit packing, not arbitrary sparse-state encoding. No value decoder is introduced.\nRESULT: {}\n",
        "=".repeat(100),
        if saved > 0 { "PASS" } else { "PASS / N_A" }
    );
    write_text(&a.report, &report)?;
    Ok(report)
}
pub(crate) use verify::verify;
