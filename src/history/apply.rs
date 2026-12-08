//! Replace two history registers with their shared data path and the union of their write enables.
use super::*;
use crate::event_sv::{Renderer, action_groups, physical_writes, storage_comment};
use regex::Regex;
use std::fs;
#[derive(Parser)]
struct Apply {
    #[arg(long)]
    source_sv: PathBuf,
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    analysis: PathBuf,
    #[arg(long)]
    output_sv: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

fn replace(source: &mut String, old: &str, new: &str, error: &str) -> Result<()> {
    let i = source.find(old).ok_or_else(|| error.to_string())?;
    source.replace_range(i..i + old.len(), new);
    Ok(())
}
fn generate(mut source: String, ir: &Value, analysis: &Value) -> Result<(String, Value, String)> {
    let mut text = format!(
        "BIO2RTL HISTORY-COALESCED SV CANDIDATE\n{}\n",
        "=".repeat(96)
    );
    let c = &analysis["recommended"];
    let store = &ir["storage_optimization"];
    let mut meta = json!({"version":"history-coalesced-sv-v2-semantic-actions","analysis_proof_model":analysis["proof_model"]});
    if !truthy(c) {
        let bits = store
            .get("natural_storage_bits")
            .map(int)
            .transpose()?
            .unwrap_or(0);
        meta["n_a"] = true.into();
        meta["registers"] = json!([]);
        meta["source_storage_bits"] = bits.into();
        meta["candidate_storage_bits"] = bits.into();
        meta["reason"] = analysis
            .get("n_a_reason")
            .cloned()
            .unwrap_or_else(|| "no candidate".into());
        text.push_str("OPTIONAL RESULT        : N/A\nidentity transform       : PASS\nRESULT                  : CANDIDATE GENERATED\n");
        return Ok((source, meta, text));
    }
    let [a, b] = items(&c["registers"]) else {
        return Err("history sharing requires two registers".into());
    };
    let (a, b) = (name(a)?, name(b)?);
    let history = format!("HIST_{a}_{b}");
    let w = int(&c["width"])?;
    let render = Renderer {
        widths: array(&ir["architectural_registers"])?
            .iter()
            .map(|r| Ok((name(&r["id"])?, int(&r["width"])?)))
            .collect::<Result<_>>()?,
        precise: true,
    };
    if w <= 0 || [a, b].iter().any(|n| render.widths.get(n) != Some(&w)) {
        return Err("FAIL history width mismatch".into());
    }
    let top = w - 1;
    let rules = physical_writes(ir)?;
    let mut by_target: Map<_, Vec<_>> = Map::new();
    for &rule in &rules {
        by_target
            .entry(name(&rule["target"])?)
            .or_default()
            .push(rule);
    }
    let groups = action_groups(&rules)?;
    let actions: Map<_, _> = groups
        .iter()
        .flat_map(|g| g.members.iter().map(|&n| (n, g.name.as_str())))
        .collect();
    let bind = |r: &str| -> Result<(&str, &str)> {
        let [rule] = by_target.get(r).map_or(&[][..], Vec::as_slice) else {
            return Err(format!(
                "FAIL expected exactly one materialized history write rule for {r}"
            ));
        };
        if rule["outcome"] != c["outcome"] || rule["event_class"] != c["event_class"] {
            return Err("history write differs from proof recommendation".into());
        }
        let id = name(&rule["rule_id"])?;
        let act = actions.get(id).copied().ok_or("missing history action")?;
        if !Regex::new(&format!(r"(?m)^logic\s+{}\s*;", regex::escape(act)))
            .unwrap()
            .is_match(&source)
        {
            return Err(format!("FAIL semantic action {act} absent from source SV"));
        }
        Ok((id, act))
    };
    let (rule_a, act_a) = bind(a)?;
    let (rule_b, act_b) = bind(b)?;
    let merged = format!("({act_a} | {act_b})");
    replace(
        &mut source,
        &format!("logic [{top}:0] r_{a};\nlogic [{top}:0] r_{b};"),
        &format!(
            "// Proof-backed coalesced ping-pong/history storage: {a}+{b} -> {history}.\nlogic [{top}:0] r_{history};\nwire [{top}:0] r_{a} = r_{history};\nwire [{top}:0] r_{b} = r_{history};"
        ),
        "FAIL declaration pair missing",
    )?;
    let d_block = |r: &str| {
        let r = regex::escape(r);
        format!(r"wire \[{top}:0\] d_{r};\n(?:assign d_{r}\[\d+\] = .*?;\n)+")
    };
    let re = Regex::new(&format!("{}\n{}", d_block(a), d_block(b))).map_err(|e| e.to_string())?;
    let found = re
        .find(&source)
        .ok_or("FAIL cannot delimit history d-vector blocks")?
        .range();
    let mut equations = format!("wire [{top}:0] d_{history};\n");
    for bit in 0..w {
        writeln!(
            equations,
            "assign d_{history}[{bit}] = (r_{history}[{bit}] & ~{merged}) | ({merged} & {});",
            render.bit(&c["outcome"], bit, true)?
        )
        .unwrap();
    }
    source.replace_range(found, &equations);
    let start = array(&ir["startup"]["register_values"])?
        .iter()
        .map(|r| Ok((name(&r["register"])?, int(&r["value"][1])?)))
        .collect::<Result<Map<_, _>>>()?;
    let initial = *start.get(a).ok_or("missing history reset value")?;
    if start.get(b) != Some(&initial) {
        return Err("FAIL reset mismatch after analysis".into());
    }
    let initial = (initial as u64)
        & 1u64
            .checked_shl(w.try_into().unwrap_or(u32::MAX))
            .map_or(u64::MAX, |v| v - 1);
    let reset = |r: &str| format!("        r_{r} <= {w}'d{initial};");
    let update = |r: &str| format!("            r_{r} <= d_{r};");
    replace(
        &mut source,
        &reset(a),
        &reset(&history),
        "FAIL reset lines missing",
    )?;
    replace(&mut source, &reset(b), "", "FAIL reset lines missing")?;
    replace(
        &mut source,
        &update(a),
        &update(&history),
        "FAIL update lines missing",
    )?;
    replace(&mut source, &update(b), "", "FAIL update lines missing")?;
    let declared = store
        .get("preoptimization_storage_upper_bound_bits")
        .map(int)
        .transpose()?;
    let plan = storage_comment(&source, declared).ok_or("FAIL physical storage comment absent")?;
    let (original, before) = (plan.original, plan.current);
    let after = before - w;
    source.replace_range(plan.span,&format!("// Physical storage plan: {original} -> {after} bits via proof-backed correlated encoding + semantic-rule history coalescing."));
    for k in ["registers", "width", "event_class", "outcome"] {
        meta[k] = c[k].clone()
    }
    meta["history_register"] = json!(history);
    meta["source_storage_bits"] = before.into();
    meta["candidate_storage_bits"] = after.into();
    meta["rules"] = json!({a:rule_a,b:rule_b});
    meta["actions"] = json!({a:[act_a],b:[act_b]});
    meta["action_recovery"] =
        "IR update_rules + generic emitter action grouping; no source-SV action-mask parsing"
            .into();
    writeln!(text,"pair                  : {a},{b}\nhistory               : {history}[{top}:0]\nstorage               : {before} -> {after} bits\nsemantic rules        : {rule_a} / {rule_b}\nwrite actions         : {act_a} / {act_b}\nevent class           : {}\nsource outcome         : identical by legal-product IR proof\naction recovery        : semantic IR, not source-SV equation parsing\nRESULT                : CANDIDATE GENERATED",name(&c["event_class"])?).unwrap();
    Ok((source, meta, text))
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Apply::parse_from(args);
    let source = fs::read_to_string(a.source_sv)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (sv, v, s) = generate(source, &read_json(&a.ir)?, &read_json(&a.analysis)?)?;
    write_text(&a.output_sv, &sv)?;
    write_json(&a.metadata, &v)?;
    write_text(&a.report, &s)?;
    Ok(s)
}
