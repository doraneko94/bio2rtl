//! Compare every non-merged register and observable pin in the two cycle models.
use super::*;
use crate::event_sim::{Program, Simulator, random::Random, scenarios};
use num_bigint::BigInt;
fn seed(s: &str) -> Result<BigInt> {
    crate::integer::literal(s).ok_or_else(|| format!("invalid integer seed {s}"))
}
#[derive(Parser)]
struct Check {
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long, default_value_t = 100000, allow_hyphen_values = true)]
    cycles: i64,
    #[arg(long,default_value="0xC011EA5E",value_parser=seed,allow_hyphen_values=true)]
    seed: BigInt,
    #[arg(long)]
    trace_dir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
// The fixture's live bank is selected by two tests of one phase register.
// Recover the selector from the two writes, independently of register numbering.
fn selector<'a>(ir: &'a Value, meta: &Value, pair: [&str; 2]) -> Option<(&'a str, [i64; 2])> {
    let guard = |n: &str| {
        let id = meta["rules"].get(n)?.as_str()?;
        let r = items(&ir["update_rules"])
            .iter()
            .find(|r| r["rule_id"] == id)?;
        items(&r["enable"])
            .iter()
            .map(|g| Some((g["basis"].as_str()?, g["polarity"].as_bool()?)))
            .collect::<Option<Set<_>>>()
    };
    let [a, b] = pair.map(guard);
    let (a, b) = (a?, b?);
    let eq = |g: &Set<(&str, bool)>, common: &Set<(&str, bool)>| {
        let mut diff = g.difference(common);
        let &(id, pol) = diff.next()?;
        if diff.next().is_some() {
            return None;
        }
        let e = &items(&ir["predicate_basis"])
            .iter()
            .find(|p| p["id"] == id)?["expression"];
        if !(e[0] == "EQ" && pol || e[0] == "NE" && !pol) {
            return None;
        }
        [(&e[1], &e[2]), (&e[2], &e[1])]
            .into_iter()
            .find_map(|(r, v)| {
                (r[0] == "REG" && v[0] == "CONST").then_some(())?;
                Some((r[1].as_str()?, int(&v[1]).ok()?))
            })
    };
    let (r, l) = eq(&a, &b)?;
    let (s, h) = eq(&b, &a)?;
    (r == s && l != h).then_some((r, [l, h]))
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Check::parse_from(args);
    let ir: Value = read_json(&a.ir)?;
    let meta: Value = read_json(&a.metadata)?;
    let mut report = format!(
        "BIO2RTL HISTORY-COALESCING MODEL EQUIVALENCE\n{}\n",
        "=".repeat(96)
    );
    if meta["n_a"] == true {
        report.push_str("OPTIONAL RESULT             : N/A\nidentity semantic candidate : PASS\nRESULT                      : PASS\n");
    } else {
        let [x, y] = items(&meta["registers"]) else {
            return Err("expected two history registers".into());
        };
        let pair = [name(x)?, name(y)?];
        let p = Program::read(&ir, true)?;
        let mut base = Simulator::new(&p, None)?;
        let mut cand = Simulator::new(&p, Some(pair))?;
        let phase = selector(&ir, &meta, pair);
        let mut rng = Random::new(&a.seed);
        let mut live = 0;
        for i in 0..a.cycles {
            let reset = i < 2 || rng.below(8192) == 0;
            let ext = rng.word();
            base.step(ext, reset, false)?;
            cand.step(ext, reset, false)?;
            if base.active != cand.active
                || base.sched != cand.sched
                || base.output() != cand.output()
                || base.oe() != cand.oe()
            {
                return Err(format!("FAIL external/scheduler mismatch cycle={i}"));
            }
            for (n, v) in &base.regs {
                if !pair.contains(&n.as_str()) && cand.regs.get(n) != Some(v) {
                    return Err(format!("FAIL register mismatch cycle={i} {n}"));
                }
            }
            if let Some((reg, levels)) = phase
                && let Some(j) = levels.iter().position(|v| Some(v) == base.regs.get(reg))
            {
                if base.regs[pair[j]] != cand.regs[pair[j]] {
                    return Err(format!("FAIL live-bank invariant cycle={i}"));
                }
                live += 1;
            }
        }
        let (_, value) = scenarios::run(&p, Some(pair), &a.trace_dir, false)?;
        writeln!(report,"pair                       : {},{}\nrandom cycles              : {}\nseed                       : {:#x}\ncycles compared            : {}\nlive-bank invariant checks : {live}\nall non-pair state         : PASS\nscheduler / GPIO OUT/OE    : PASS\ndirected address/write/read: PASS\ndirected read value        : 0x{value:02x}\nRESULT                     : PASS",pair[0],pair[1],a.cycles,a.seed,a.cycles.max(0)).unwrap();
    }
    write_text(&a.output, &report)?;
    Ok(report)
}
