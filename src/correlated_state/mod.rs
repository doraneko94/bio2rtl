//! Encode groups of one-bit registers over the reachable joint-control domain.
pub(crate) mod apply;
mod encoding;
pub(crate) mod verify;
use crate::{
    combinations::combinations,
    event_relation::{write_json, write_text},
    semantic_json::{array, int, ints, name, names},
    semantic_literal::repr,
    xschem::read_json,
};
use clap::Parser;
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    path::PathBuf,
};
type Result<T> = std::result::Result<T, String>;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    storage_ir: PathBuf,
    #[arg(long)]
    domain: PathBuf,
    #[arg(long)]
    output_json: PathBuf,
    #[arg(long)]
    report: PathBuf,
    #[arg(long, default_value_t = 4)]
    min_group_size: i64,
    #[arg(long, default_value_t = 2)]
    min_savings: i64,
}

struct Candidate {
    regs: Vec<String>,
    width: usize,
    bits: usize,
    patterns: usize,
    cost: usize,
    features: Value,
    rows: Value,
}
impl Candidate {
    fn saved(&self) -> usize {
        self.width - self.bits
    }
    fn data(&self) -> Value {
        json!({"registers":self.regs,"source_bits":self.width,"code_bits":self.bits,"saved_bits":self.saved(),"patterns":self.patterns,
            "encoder_or_cost":self.cost,"encoder_inputs":self.cost+self.bits,"features":self.features,"rows":self.rows})
    }
}
fn analyze(
    ir: &Value,
    domain: &Value,
    min_group: i64,
    min_savings: i64,
) -> Result<(Value, String)> {
    use std::fmt::Write;
    let tracked = names(&domain["tracked_registers"])?;
    let states = array(&domain["state_tuples"])?
        .iter()
        .map(ints)
        .collect::<Result<Vec<_>>>()?;
    if states.iter().any(|s| s.len() != tracked.len()) {
        return Err("joint-state tuple width differs from tracked register count".into());
    }
    let plans = array(&ir["storage_optimization"]["register_storage"])?
        .iter()
        .map(|p| Ok((name(&p["register"])?, p)))
        .collect::<Result<Map<_, _>>>()?;
    let mut eligible = Vec::new();
    for (i, n) in tracked.iter().enumerate() {
        let p = plans
            .get(n.as_str())
            .ok_or_else(|| format!("no storage plan for {n}"))?;
        if p.get("storage_bits").map(int).transpose()?.unwrap_or(0) == 1
            && matches!(
                p["storage_kind"].as_str(),
                Some("DIRECT" | "NARROW_ZERO_EXTEND")
            )
            && !states.is_empty()
            && states.iter().all(|s| matches!(s[i], 0 | 1))
        {
            eligible.push(i)
        }
    }
    let mut candidates = Vec::new();
    let mut cache = Map::new();
    for width in min_group.max(2) as usize..=eligible.len().min(6) {
        combinations::<()>(eligible.len(), width, |ids| {
            let indices: Vec<_> = ids.iter().map(|&i| eligible[i]).collect();
            let mut patterns = Set::new();
            for state in &states {
                let p = indices.iter().fold(0u8, |p, &i| (p << 1) | state[i] as u8);
                patterns.insert(p);
                if patterns.len() > 8 {
                    return None;
                }
            }
            let patterns: Vec<_> = patterns.into_iter().collect();
            let bits = (usize::BITS - (patterns.len() - 1).leading_zeros()).max(1) as usize;
            if ((width - bits) as i64) < min_savings {
                return None;
            }
            let encoded = cache
                .entry((width, patterns.clone()))
                .or_insert_with(|| encoding::best(width, bits, &patterns))
                .as_ref()?;
            let regs: Vec<_> = indices.iter().map(|&i| tracked[i].clone()).collect();
            let mut rows = Vec::new();
            for (i, p) in patterns.iter().enumerate() {
                let values: Vec<_> = (0..width).rev().map(|j| (p >> j) & 1).collect();
                let digits: Vec<_> = encoded.iter().map(|f| (f.values >> i) & 1).collect();
                let code = digits.iter().fold(0, |a, b| (a << 1) | b);
                rows.push(json!({"pattern":values,"code":code,"code_bits":digits}));
            }
            let features:Vec<_>=encoded.iter().map(|f|json!({"inputs":f.inputs,"registers":f.inputs.iter().map(|&i| &regs[i]).collect::<Vec<_>>()})).collect();
            candidates.push(Candidate {
                regs,
                width,
                bits,
                patterns: patterns.len(),
                cost: encoded.iter().map(|f| f.inputs.len() - 1).sum(),
                features: json!(features),
                rows: json!(rows),
            });
            None
        });
    }
    candidates.sort_by(|a, b| {
        (
            Reverse(a.saved()),
            a.cost,
            a.cost + a.bits,
            a.patterns,
            &a.regs,
        )
            .cmp(&(
                Reverse(b.saved()),
                b.cost,
                b.cost + b.bits,
                b.patterns,
                &b.regs,
            ))
    });
    let mut data = json!({"version":"correlated-state-group-analysis-v1","proof_model":"JOINT_CONTROL_DOMAIN_EXACT_TUPLE_SET",
       "eligible_one_bit_registers":eligible.iter().map(|&i|&tracked[i]).collect::<Vec<_>>(),"candidates":candidates.iter().map(Candidate::data).collect::<Vec<_>>(),"recommendations":{}});
    let mut text = format!(
        "BIO2RTL CORRELATED STATE-GROUP ANALYSIS\n{}\njoint tuples              : {}\neligible one-bit controls : {}\ncandidate groups          : {}\n",
        "=".repeat(96),
        states.len(),
        eligible.len(),
        candidates.len()
    );
    if let Some(first) = candidates.first() {
        let efficient = candidates
            .iter()
            .min_by(|a, b| {
                (b.saved() * (a.cost + 1))
                    .cmp(&(a.saved() * (b.cost + 1)))
                    .then_with(|| {
                        (Reverse(a.saved()), a.cost, a.patterns, &a.regs).cmp(&(
                            Reverse(b.saved()),
                            b.cost,
                            b.patterns,
                            &b.regs,
                        ))
                    })
            })
            .unwrap();
        text.push('\n');
        for (key, c) in [("max_savings", first), ("best_efficiency", efficient)] {
            data["recommendations"][key] = c.data();
            writeln!(text,"{key}:\n  registers   : {}\n  storage     : {} -> {} bits (save {})\n  patterns    : {}\n  encoder OR cost: {}\n  features    : {}\n",c.regs.join(","),c.width,c.bits,c.saved(),c.patterns,c.cost,repr(&c.features)).unwrap();
        }
        text.push_str("Selection is derived only from the proof-backed joint-control domain; no protocol/state name is hard-coded.\n");
    } else {
        data["n_a"] = true.into();
        data["n_a_reason"] =
            "no proof-backed correlated group meets the configured savings threshold".into();
        text.push_str("OPTIONAL RESULT           : N/A\n");
    }
    text.push_str("RESULT: PASS\n");
    Ok((data, text))
}

pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let (data, text) = analyze(
        &read_json(&a.storage_ir)?,
        &read_json(&a.domain)?,
        a.min_group_size,
        a.min_savings,
    )?;
    write_json(&a.output_json, &data)?;
    write_text(&a.report, &text)?;
    Ok(text)
}
