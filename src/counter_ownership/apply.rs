//! Emit one shared saturating up/down counter using the action order selected by the ownership proof.
use super::{OPS, Pair, Result, hash, model::delta, read_json, write_json, write_text};
use crate::{
    event_sv::{action_groups, physical_writes, storage_comment},
    semantic_json::{constant, int, name, names, truthy},
    semantic_literal::repr,
};
use clap::Parser;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    fmt::Write,
    fs,
    path::PathBuf,
    sync::LazyLock,
};
#[derive(Parser)]
struct Args {
    #[arg(long)]
    source_sv: PathBuf,
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    proof: PathBuf,
    #[arg(long)]
    output_sv: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
const VERSION: &str = "protocol-counter-semantic-lowering-v3-proof-driven";
fn proof_pair(proof: &Value) -> Result<(Pair, Vec<String>)> {
    let base = &proof["base"];
    if !truthy(&base["pass"]) {
        return Err("FAIL counter ownership base proof is not PASS".into());
    }
    let raw = &proof["discovered_pair"];
    if !raw.is_object() {
        return Err("FAIL proof has no discovered counter pair".into());
    }
    let p = Pair {
        inc_register: name(&raw["inc_register"])?.into(),
        dec_register: name(&raw["dec_register"])?.into(),
        inc_width: int(&raw["inc_width"])?,
        counter_width: int(&raw["counter_width"])?,
        max_value: int(&raw["max_value"])?,
        terminal_value: int(&raw["terminal_value"])?,
    };
    let terminal = u32::try_from(p.counter_width)
        .ok()
        .and_then(|w| 1i64.checked_shl(w))
        .filter(|v| *v > 0);
    if terminal != Some(p.terminal_value)
        || p.inc_width != p.counter_width.saturating_add(1)
        || p.max_value != p.terminal_value.saturating_sub(1)
    {
        return Err(format!(
            "FAIL unsupported/non-canonical discovered counter geometry {}",
            repr(raw)
        ));
    }
    let values = &base["read_values"];
    let complete = |r: &str| {
        values[r].as_array().is_some_and(|v| {
            v.len() as i64 == p.terminal_value
                && v.iter()
                    .enumerate()
                    .all(|(n, x)| x.as_i64() == Some(n as i64))
        })
    };
    let inc = &p.inc_register;
    let dec = &p.dec_register;
    if !complete(inc) || !complete(dec) {
        return Err(format!(
            "FAIL non-vacuous read-domain coverage absent: {inc}={} {dec}={}",
            repr(&values[inc]),
            repr(&values[dec])
        ));
    }
    if [inc, dec]
        .iter()
        .any(|r| !truthy(&base["read_points"][r.as_str()]))
    {
        return Err("FAIL ownership proof has vacuous read-point set".into());
    }
    if !proof["negative_selftests"].as_object().is_some_and(|s| {
        s.len() >= 4
            && s.values()
                .all(|v| v["pass"] == false && truthy(&v["violations"]))
    }) {
        return Err("FAIL counter proof negative selftests are not all rejected".into());
    }
    let priority = names(&proof["priority"])?;
    if priority.len() != OPS.len() || !OPS.iter().all(|op| priority.iter().any(|p| p == op)) {
        return Err(format!(
            "FAIL malformed proof priority {}",
            repr(&proof["priority"])
        ));
    }
    Ok((p, priority))
}

impl Pair {
    fn operation(&self, r: &Value) -> Result<&'static str> {
        let target = name(&r["target"])?;
        let out = &r["outcome"];
        let c = constant(out);
        if c == Some(0) {
            return Ok("clear");
        }
        if target == self.inc_register
            && (c == Some(self.terminal_value) || delta(out, "ADD", target))
        {
            return Ok("inc");
        }
        if target == self.dec_register {
            if c == Some(self.max_value) {
                return Ok("seed");
            }
            if delta(out, "SUB", target) {
                return Ok("dec");
            }
        }
        Err(format!(
            "unclassified counter semantic rule {} target={target} outcome={}",
            name(&r["rule_id"])?,
            repr(out)
        ))
    }
}
type Actions<'a> = Map<&'static str, Set<&'a str>>;
fn update_logic(p: &Pair, priority: &[String], actions: &Actions) -> String {
    let mut s = String::from(
        "// Proof-backed shared-counter update predicates recovered from current IR.\n",
    );
    for op in OPS {
        let signals = actions[op].iter().copied().collect::<Vec<_>>().join(" | ");
        writeln!(s, "wire pc_{op} = {signals};").unwrap();
    }
    let w = p.counter_width;
    let max = format!("{w}'d{}", p.max_value);
    let mut expr = "r_PCOUNT".to_owned();
    for op in priority.iter().rev() {
        let val = match op.as_str() {
            "seed" => max.clone(),
            "dec" => format!("(r_PCOUNT - {w}'d1)"),
            "inc" => format!("((r_PCOUNT == {max}) ? {max} : (r_PCOUNT + {w}'d1))"),
            "clear" => format!("{w}'d0"),
            _ => unreachable!("validated priority"),
        };
        expr = format!("pc_{op} ? {val} : ({expr})");
    }
    writeln!(s, "wire [{}:0] d_PCOUNT = {expr};\n", w - 1).unwrap();
    s
}
fn rewrite(source: &mut String, p: &Pair, priority: &[String], actions: &Actions) -> Result<()> {
    let inc = &p.inc_register;
    let dec = &p.dec_register;
    let w = p.counter_width;
    let iw = p.inc_width;
    let inc_decl = format!("logic [{}:0] r_{inc};", iw - 1);
    let dec_decl = format!("logic [{}:0] r_{dec};", w - 1);
    if !source.contains(&inc_decl) || !source.contains(&dec_decl) {
        return Err(format!(
            "FAIL discovered source declarations absent: '{inc_decl}', '{dec_decl}'"
        ));
    }
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\br_PCOUNT\b").unwrap());
    if NAME.is_match(source) {
        return Err("FAIL shared counter name r_PCOUNT already exists".into());
    }
    *source=source.replacen(&inc_decl,&format!("// Proof-backed shared protocol counter discovered from semantic ownership.\nlogic [{}:0] r_PCOUNT;\nwire [{}:0] r_{inc} = {{1'b0, r_PCOUNT}};",w-1,iw-1),1)
        .replacen(&dec_decl,&format!("wire [{}:0] r_{dec} = r_PCOUNT;",w-1),1);
    for (reg, width) in [(inc, iw), (dec, w)] {
        let r = regex::escape(reg);
        let cone = Regex::new(&format!(
            r"(?m)^wire \[{}:0\] d_{r};\n(?:assign d_{r}\[\d+\] = .*?;\n){{{width}}}",
            width - 1
        ))
        .map_err(|e| e.to_string())?;
        let span = cone
            .find(source)
            .ok_or_else(|| format!("FAIL could not remove d_{reg} cone"))?
            .range();
        source.replace_range(span, "");
    }
    static ASSIGN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^assign act_A\d+ = .*?;\s*$").unwrap());
    let pos = ASSIGN
        .find_iter(source)
        .last()
        .ok_or("FAIL no source action assignments found")?
        .end();
    source.insert_str(pos, &format!("\n\n{}", update_logic(p, priority, actions)));
    for (reset, error) in [
        (true, "FAIL discovered counter reset lines absent"),
        (
            false,
            "FAIL discovered counter sequential update lines absent",
        ),
    ] {
        for (reg, width, keep) in [(inc, iw, true), (dec, w, false)] {
            let rhs = if reset {
                format!("{width}'d0")
            } else {
                format!("d_{reg}")
            };
            let row = Regex::new(&format!(
                r"(?m)^(\s*)r_{} <= {};\s*$",
                regex::escape(reg),
                regex::escape(&rhs)
            ))
            .map_err(|e| e.to_string())?;
            let m = row.captures(source).ok_or(error)?;
            let replacement = if keep {
                format!(
                    "{}r_PCOUNT <= {};",
                    &m[1],
                    if reset {
                        format!("{w}'d0")
                    } else {
                        "d_PCOUNT".into()
                    }
                )
            } else {
                String::new()
            };
            source.replace_range(m.get(0).unwrap().range(), &replacement);
        }
    }
    let old = Regex::new(&format!(
        r"\bd_({}|{})\b",
        regex::escape(inc),
        regex::escape(dec)
    ))
    .map_err(|e| e.to_string())?;
    if old.is_match(source) {
        return Err("FAIL old discovered counter D-cone consumer remains".into());
    }
    Ok(())
}
fn generate(
    a: &Args,
    mut source: String,
    ir: &Value,
    proof: &Value,
) -> Result<(String, Value, String)> {
    if proof["result"] != "PASS" {
        return Err("FAIL counter ownership proof is not PASS".into());
    }
    let proof_sha = hash(&a.proof)?;
    if truthy(&proof["n_a"]) {
        let meta = json!({"version":VERSION,"n_a":true,"source_storage_bits":null,"candidate_storage_bits":null,"proof_sha256":proof_sha,"reason":proof.get("n_a_reason").cloned().unwrap_or_else(||"no counter candidate".into())});
        return Ok((
            source,
            meta,
            format!(
                "BIO2RTL PROTOCOL COUNTER SEMANTIC LOWERING\n{}\nOPTIONAL RESULT           : N/A\nidentity transform         : PASS\nRESULT                     : CANDIDATE GENERATED\n",
                "=".repeat(96)
            ),
        ));
    }
    let (pair, priority) = proof_pair(proof)?;
    let inc = &pair.inc_register;
    let dec = &pair.dec_register;
    let rules = physical_writes(ir)?;
    let groups = action_groups(&rules)?;
    let index: Map<_, _> = groups
        .iter()
        .flat_map(|g| g.members.iter().map(|&r| (r, g.name.as_str())))
        .collect();
    static DECL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^logic (act_A\d+);$").unwrap());
    let declared: Set<_> = DECL
        .captures_iter(&source)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    let expected = groups.iter().map(|g| g.name.as_str()).collect();
    let unknown: Vec<_> = declared.difference(&expected).collect();
    if !unknown.is_empty() {
        return Err(format!(
            "FAIL source action backend contains unknown actions: {}",
            repr(&json!(unknown))
        ));
    }
    let mut ops = Actions::new();
    let mut details = Vec::new();
    for rule in rules {
        let target = name(&rule["target"])?;
        if target != inc && target != dec {
            continue;
        }
        let op = pair.operation(rule)?;
        let id = name(&rule["rule_id"])?;
        let action = index[id];
        ops.entry(op).or_default().insert(action);
        details.push(json!({"rule_id":id,"target":target,"operation":op,"action":action,"event_class":rule["event_class"],"outcome":rule["outcome"]}));
    }
    for op in OPS {
        if !ops.contains_key(op) {
            return Err(format!("FAIL missing semantic counter operation {op}"));
        }
    }
    let needed: Set<_> = ops.values().flatten().copied().collect();
    let absent: Vec<_> = needed.difference(&declared).collect();
    if !absent.is_empty() {
        return Err(format!(
            "FAIL counter operation actions were removed upstream: {}",
            repr(&json!(absent))
        ));
    }
    let original = ir["storage_optimization"]
        .get("preoptimization_storage_upper_bound_bits")
        .map(int)
        .transpose()?;
    let plan = storage_comment(&source, original).ok_or("FAIL source storage comment missing")?;
    let before = plan.current;
    let after = before - pair.inc_width;
    let new_plan = format!(
        "// Physical storage plan: {} -> {after} bits via proof-backed generic protocol-counter ownership lowering.",
        plan.original
    );
    source.replace_range(plan.span, &new_plan);
    rewrite(&mut source, &pair, &priority, &ops)?;
    details.sort_by(|a, b| a["rule_id"].as_str().cmp(&b["rule_id"].as_str()));
    let base = &proof["base"];
    let meta = json!({"version":VERSION,"source_storage_bits":before,"candidate_storage_bits":after,"physical_counter_bits":pair.counter_width,"discovered_pair":proof["discovered_pair"],"shared_register":"PCOUNT",
        "source_sv_sha256":hash(&a.source_sv)?,"ir_sha256":hash(&a.ir)?,"proof_sha256":proof_sha,
        "proof_product":{"states":base.get("states").map(int).transpose()?.unwrap_or(0),"edges":base.get("edges").map(int).transpose()?.unwrap_or(0),"read_points":base["read_points"],"read_values":base["read_values"],"frame_open_event":proof["frame_open_event"],"frame_close_event":proof["frame_close_event"],"passing_policy_count":proof["passing_policy_count"]},
        "semantic_rules":details,"operation_actions":ops,"priority":priority,"old_source_D_cones_retained":false,"register_ids_hardcoded":false,"event_ids_hardcoded":false,"action_ids_hardcoded":false});
    let text = format!(
        "BIO2RTL PROOF-DRIVEN GENERIC PROTOCOL COUNTER LOWERING\n{}\ndiscovered pair          : {inc}[{}] + {dec}[{}] -> PCOUNT[{}]\nstorage                  : {before} -> {after} bits\nproof states/edges        : {}/{}\nread domain {inc:>10} : {}\nread domain {dec:>10} : {}\npriority                 : {}\nsemantic rules           : {}\nregister IDs hardcoded : NO\nevent IDs hardcoded    : NO\naction IDs hardcoded   : NO\nold source D cones     : REMOVED\nRESULT: CANDIDATE GENERATED\n",
        "=".repeat(96),
        pair.inc_width,
        pair.counter_width,
        pair.counter_width,
        repr(&base["states"]),
        repr(&base["edges"]),
        repr(&base["read_values"][inc]),
        repr(&base["read_values"][dec]),
        repr(&proof["priority"]),
        details.len()
    );
    Ok((source, meta, text))
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Args::parse_from(argv);
    let source = fs::read_to_string(&a.source_sv)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (sv, meta, report) = generate(&a, source, &read_json(&a.ir)?, &read_json(&a.proof)?)?;
    write_text(&a.output_sv, &sv)?;
    write_json(&a.metadata, &meta)?;
    write_text(&a.report, &report)?;
    Ok(report)
}
