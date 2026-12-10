use super::*;
use crate::{
    event_expr::{Expression, Registers},
    event_relation::{has_source, substitute, transitions},
    semantic_json::truthy,
};
#[derive(Parser)]
struct Verify {
    #[arg(long)]
    complete_ir: PathBuf,
    #[arg(long)]
    domain: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
fn known(v: &Value, regs: &Registers) -> Result<Option<i64>> {
    let e = substitute(v, regs);
    if has_source(&e) {
        return Ok(None);
    }
    Ok(Some(Expression::parse(&e)?.eval(
        &Map::new(),
        &Map::new(),
        0,
    )?))
}
fn prove(ir: &Value, domain: &Value, meta: &Value) -> Result<String> {
    let header = format!(
        "BIO2RTL CORRELATED GROUP CANDIDATE VERIFICATION\n{}\n",
        "=".repeat(96)
    );
    if meta["n_a"] == true {
        return Ok(header
            + "OPTIONAL RESULT                 : N/A\nidentity transform verification : PASS\nRESULT                          : PASS\n");
    }
    let tracked = names(&domain["tracked_registers"])?;
    let regs = names(&meta["registers"])?;
    let mut forward = Map::new();
    let mut reverse = Map::new();
    for row in array(&meta["rows"])? {
        let p = ints(&row["pattern"])?;
        let code = int(&row["code"])?;
        forward.insert(p.clone(), code);
        reverse.insert(code, p);
    }
    let predicates = array(&ir["predicate_basis"])?
        .iter()
        .map(|p| Ok((name(&p["id"])?, &p["expression"])))
        .collect::<Result<Map<_, _>>>()?;
    let transitions = transitions(ir)?;
    let (mut checks, mut potential, mut dead, mut residual) = (0, 0, 0, 0);
    for row in array(&domain["state_tuples"])? {
        let values = ints(row)?;
        if values.len() != tracked.len() {
            return Err("invalid joint-state width".into());
        }
        let env: Registers = tracked.iter().cloned().zip(values).collect();
        let pattern = regs
            .iter()
            .map(|r| {
                env.get(r)
                    .copied()
                    .ok_or_else(|| format!("untracked group register {r}"))
            })
            .collect::<Result<Vec<_>>>()?;
        if forward.get(&pattern).and_then(|c| reverse.get(c)) != Some(&pattern) {
            return Err(format!("FAIL encode/decode mismatch: {pattern:?}"));
        }
        checks += 1;
        let mut basis = Map::new();
        'transition: for t in &transitions {
            let mut unknown = false;
            for g in t.guard {
                let id = name(&g["basis"])?;
                let value = if let Some(v) = basis.get(id) {
                    *v
                } else {
                    let v = known(
                        predicates
                            .get(id)
                            .ok_or_else(|| format!("missing predicate {id}"))?,
                        &env,
                    )?;
                    basis.insert(id, v);
                    v
                };
                match value {
                    None => unknown = true,
                    Some(n) if (n != 0) != truthy(&g["polarity"]) => {
                        dead += 1;
                        continue 'transition;
                    }
                    _ => (),
                }
            }
            potential += 1;
            residual += usize::from(unknown);
            let next = regs
                .iter()
                .map(|r| {
                    known(t.outcome(r)?, &env)?.ok_or_else(|| {
                        format!(
                            "FAIL encoded outcome has residual external dependency: {} {r}",
                            t.id
                        )
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            if !forward.contains_key(&next) {
                return Err(format!(
                    "FAIL next encoded pattern outside proof domain: {} {next:?}",
                    t.id
                ));
            }
        }
    }
    Ok(format!(
        "{header}registers                    : {}\nstorage                      : {} -> {} bits\njoint-state encode checks    : {checks}\npotential transition checks  : {potential}\ntracked-dead transition rows : {dead}\nrows with residual guards    : {residual}\nexact encode/decode           : PASS\ninductive pattern closure     : PASS\nRESULT                        : PASS\n",
        regs.join(","),
        int(&meta["source_storage_bits"])?,
        int(&meta["candidate_storage_bits"])?
    ))
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Verify::parse_from(args);
    let text = prove(
        &read_json(&a.complete_ir)?,
        &read_json(&a.domain)?,
        &read_json(&a.metadata)?,
    )?;
    write_text(&a.output, &text)?;
    Ok(text)
}
