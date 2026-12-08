//! Enumerate the external input bits that determine each successor control class.
use crate::event_expr::{Expression, Registers};
use crate::event_relation::{has_source, substitute, transitions, write_json, write_text};
use crate::semantic_json::{array, int, ints, name, names};
use crate::xschem::read_json;
use clap::Parser;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, String>;
type Atom = (&'static str, String, u32);

#[derive(Parser)]
struct Arguments {
    #[arg(long)]
    complete_ir: PathBuf,
    #[arg(long)]
    storage_ir: PathBuf,
    #[arg(long)]
    domain: PathBuf,
    #[arg(long)]
    quotient: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

fn tag(v: &Value) -> Option<&str> {
    v.as_array()?.first()?.as_str()
}

fn source(v: &Value) -> Result<Option<(&'static str, String)>> {
    Ok(match tag(v) {
        Some("REG") => Some(("REG", name(&v[1])?.into())),
        Some("SCHED_REG") => Some(("SCHED", name(&v[1])?.into())),
        Some("GPIO_INPUT") => Some(("GPIO", "GPIO_INPUT".into())),
        _ => None,
    })
}

// Tracked register reads have already been substituted with constants.
fn atoms(expr: &Value, widths: &BTreeMap<&str, u32>, out: &mut BTreeSet<Atom>) -> Result<()> {
    if let Some((kind, n)) = source(expr)? {
        let width = match kind {
            "GPIO" => {
                return Err(
                    "direct full GPIO_INPUT dependency in tracked next-state is unsupported".into(),
                );
            }
            "REG" => *widths
                .get(n.as_str())
                .ok_or_else(|| format!("unknown register {n}"))?,
            _ => 1,
        };
        for b in 0..width {
            out.insert((kind, n.clone(), b));
        }
        return Ok(());
    }
    if tag(expr) == Some("BIT_VALUE")
        && let Some((kind, n)) = source(&expr[1])?
    {
        out.insert((
            kind,
            n,
            u32::try_from(int(&expr[2])?).map_err(|e| e.to_string())?,
        ));
        return Ok(());
    }
    if tag(expr) == Some("OP")
        && expr[1]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("AND"))
    {
        let args = array(&expr[2])?;
        if args.iter().any(|v| tag(v) == Some("GPIO_INPUT"))
            && let Some(constant) = args.iter().find(|v| tag(v) == Some("CONST"))
        {
            let mask = u64::try_from(int(&constant[1])?)
                .map_err(|_| "negative GPIO_INPUT mask is unsupported")?;
            for b in 0..u64::BITS {
                if (mask >> b) & 1 != 0 {
                    out.insert(("GPIO", "GPIO_INPUT".into(), b));
                }
            }
            for arg in args.iter().filter(|v| tag(v) != Some("GPIO_INPUT")) {
                atoms(arg, widths, out)?;
            }
            return Ok(());
        }
    }
    if let Some(children) = expr.as_array() {
        // OP operand vectors have no leading tag.
        for child in children.iter().skip(usize::from(tag(expr).is_some())) {
            atoms(child, widths, out)?;
        }
    }
    Ok(())
}

fn next_map(
    exprs: &[Value],
    widths: &BTreeMap<&str, u32>,
    codes: &BTreeMap<Vec<i64>, i64>,
    transition: &str,
    code: i64,
) -> Result<(Vec<Atom>, Vec<Value>, bool)> {
    let mut all = BTreeSet::new();
    for expr in exprs {
        atoms(expr, widths, &mut all)?;
    }
    if all.len() > 8 {
        return Err(format!("too many direct next-state atoms in {transition}"));
    }
    let all: Vec<_> = all.into_iter().collect();
    let exprs = exprs
        .iter()
        .map(Expression::parse)
        .collect::<Result<Vec<_>>>()?;
    let mut mappings = Vec::new();
    let mut successors = BTreeSet::new();
    for v in 0..1usize << all.len() {
        let mut regs = Registers::new();
        let mut sched = Registers::new();
        let mut gpio = 0;
        let mut bits = Vec::new();
        for (i, (kind, n, b)) in all.iter().enumerate() {
            let bit = ((v >> (all.len() - i - 1)) & 1) as i64;
            bits.push(bit);
            let dst = match *kind {
                "REG" => regs.entry(n.clone()).or_default(),
                "SCHED" => sched.entry(n.clone()).or_default(),
                _ => &mut gpio,
            };
            *dst |= bit
                .checked_shl(*b)
                .ok_or("input bit exceeds event word width")?;
        }
        let state = exprs
            .iter()
            .map(|e| e.eval(&regs, &sched, gpio))
            .collect::<Result<Vec<_>>>()?;
        let dest = codes.get(&state).ok_or_else(|| {
            format!("next tuple outside quotient domain {state:?} tr={transition} class={code}")
        })?;
        mappings.push(json!({"bits":bits,"code":dest}));
        successors.insert(*dest);
    }
    Ok((all, mappings, successors.len() > 1))
}

fn table(ir: &Value, sir: &Value, dom: &Value, quo: &Value) -> Result<Value> {
    let tracked = names(&dom["tracked_registers"])?;
    let mut classes = array(&quo["classes"])?
        .iter()
        .map(|c| Ok((int(&c["code"])?, c)))
        .collect::<Result<Vec<_>>>()?;
    classes.sort_by_key(|(code, _)| *code);
    let mut codes = BTreeMap::new();
    for (code, c) in &classes {
        for s in array(&c["states"])? {
            codes.insert(ints(s)?, *code);
        }
    }
    let mut widths = BTreeMap::new();
    let mut preserved = Vec::new();
    let storage = &sir["storage_optimization"];
    let plans = array(&storage["register_storage"])?
        .iter()
        .map(|r| Ok((name(&r["register"])?, r)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    for r in array(&ir["architectural_registers"])? {
        let n = name(&r["id"])?;
        widths.insert(
            n,
            u32::try_from(int(&r["width"])?).map_err(|e| e.to_string())?,
        );
        if !tracked.iter().any(|t| t == n)
            && !plans
                .get(n)
                .is_some_and(|p| p["storage_kind"] == "DERIVED_EXPR")
        {
            preserved.push(n);
        }
    }
    let predicates = array(&ir["predicate_basis"])?
        .iter()
        .map(|p| Ok((name(&p["id"])?, &p["expression"])))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let trs = transitions(ir)?;
    let startup = array(&ir["startup"]["register_values"])?
        .iter()
        .map(|r| Ok((name(&r["register"])?, int(&r["value"][1])?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let reset = tracked
        .iter()
        .map(|r| {
            startup
                .get(r.as_str())
                .copied()
                .ok_or_else(|| format!("missing reset for {r}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let reset_code = codes
        .get(&reset)
        .ok_or_else(|| format!("reset tuple outside quotient domain: {reset:?}"))?;
    let codew = (usize::BITS - classes.len().saturating_sub(1).leading_zeros()).max(1);
    let (mut branches, mut dynamic, mut max_atoms) = (0usize, 0usize, 0usize);
    let mut rows = BTreeMap::new();
    for (code, c) in &classes {
        let env: Registers = tracked
            .iter()
            .cloned()
            .zip(ints(&c["representative"])?)
            .collect();
        let mut by_event = BTreeMap::new();
        'transition: for tr in &trs {
            let mut residual = Vec::new();
            for g in tr.guard {
                let ex = substitute(
                    predicates
                        .get(name(&g["basis"])?)
                        .ok_or("missing guard predicate")?,
                    &env,
                );
                let polarity = int(&g["polarity"])? != 0;
                if !has_source(&ex)
                    && (Expression::parse(&ex)?.eval(&env, &Registers::new(), 0)? != 0) != polarity
                {
                    continue 'transition;
                }
                residual.push(json!({"expression":ex,"polarity":polarity}));
            }
            let po = preserved
                .iter()
                .map(|r| Ok((*r, substitute(tr.outcome(r)?, &env))))
                .collect::<Result<BTreeMap<_, _>>>()?;
            let next = tracked
                .iter()
                .map(|r| Ok(substitute(tr.outcome(r)?, &env)))
                .collect::<Result<Vec<_>>>()?;
            let (atoms, mapping, varies) = next_map(&next, &widths, &codes, tr.id, *code)?;
            max_atoms = max_atoms.max(atoms.len());
            branches += 1;
            dynamic += usize::from(varies);
            by_event.entry(tr.event).or_insert_with(Vec::new).push(json!({"transition_id":tr.id,"guard":residual,"preserved_outcomes":po,"next_atoms":atoms,"next_map":mapping}));
        }
        rows.insert(code.to_string(), by_event);
    }
    let mut old_bits = 0;
    for r in &tracked {
        old_bits += int(&plans
            .get(r.as_str())
            .ok_or_else(|| format!("missing storage for {r}"))?["storage_bits"])?;
    }
    Ok(
        json!({"version":"behavioral-direct-fsm-v1","tracked_registers":tracked,"preserved_registers":preserved,"classes":classes.len(),"code_bits":codew,"reset_code":reset_code,"rows":rows,
        "stats":{"specialized_branches":branches,"dynamic_next_branches":dynamic,"max_next_atoms":max_atoms,"source_control_storage_bits":old_bits,"new_control_storage_bits":codew,"candidate_total_storage_bits":int(&storage["natural_storage_bits"])?-old_bits+i64::from(codew)}}),
    )
}

pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Arguments::parse_from(args);
    let t = table(
        &read_json(&a.complete_ir)?,
        &read_json(&a.storage_ir)?,
        &read_json(&a.domain)?,
        &read_json(&a.quotient)?,
    )?;
    let s = &t["stats"];
    let report = format!(
        "BIO2RTL GENERIC BEHAVIORAL DIRECT TABLE\n{}\ntracked registers       : {}\npreserved registers     : {}\nbehavioral classes      : {}\ncode bits               : {}\nbranches                : {}\ndynamic next branches   : {}\nmax direct atoms        : {}\ncandidate RTL emitted   : NO\nbinary-specific fixture: NO\nRESULT                  : PASS\n",
        "=".repeat(88),
        array(&t["tracked_registers"])?.len(),
        array(&t["preserved_registers"])?.len(),
        t["classes"],
        t["code_bits"],
        s["specialized_branches"],
        s["dynamic_next_branches"],
        s["max_next_atoms"]
    );
    write_json(&a.output, &t)?;
    write_text(&a.report, &report)?;
    Ok(report)
}
