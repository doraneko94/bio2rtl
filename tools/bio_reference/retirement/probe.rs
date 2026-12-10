// Resolve a control observation on the actual Boolean execution prefix. SAT
// projects only the bits fixed for *every* valuation in an admitted path.
use super::*;
use sha2::{Digest, Sha256};
type Prefix = (Logic, usize, Vec<usize>, Vec<usize>);
fn prefix(n: &Network, start: &[u8], p: &PathState) -> Prefix {
    let mut g = Logic::default();
    let mut q = start
        .iter()
        .map(|&b| if b == X { g.var() } else { usize::from(b) })
        .collect::<Vec<_>>();
    let mut guard = 1;
    for t in 0..=p.cycles {
        let take = p.choices.get(t).copied().unwrap_or(p.take);
        let hold = p.memory.get(t).copied().unwrap_or(p.hold.unwrap_or(X));
        let v = g.tick(n, &q, take, hold);
        for (&(clock, signal), &value) in &p.conditions {
            if clock == t {
                guard = g.constrain(guard, 1, v[signal], value);
            }
        }
        if t == p.cycles {
            return (g, guard, q, v);
        }
        guard = g.constrain(
            guard,
            v[n.ports["cmp_active"][0]],
            v[n.ports["predicate"][0]],
            take,
        );
        if let Some(req) = n.ports.get("hold_required") {
            guard = g.constrain(guard, v[req[0]], v[n.ports["halt"][0]], hold);
        }
        q = n.ff.iter().map(|(_, i)| bit(&mut g, &v, *i)).collect();
    }
    unreachable!()
}
// Return the SAT domain of each requested Boolean. A missing path is distinct
// from an unconstrained bit. Every solver query and response is reproducible.
fn domains(
    n: &Network,
    g: &Logic,
    guard: usize,
    terms: &[usize],
) -> Result<Option<BTreeMap<usize, u8>>> {
    if guard == 0 {
        return Ok(None);
    }
    let targets = terms
        .iter()
        .copied()
        .filter(|&id| id > 1)
        .collect::<BTreeSet<_>>();
    let mut marked = BTreeSet::new();
    let mut todo = targets.iter().copied().chain([guard]).collect::<Vec<_>>();
    while let Some(id) = todo.pop() {
        if id < 2 || !marked.insert(id) {
            continue;
        }
        if let Node::Gate(Expr(_, a, b, s)) = g.nodes[id - 2] {
            todo.extend([a, b, s]);
        }
    }
    let mut script = String::from(
        "(set-logic QF_UF)\n(define-fun n0 () Bool false)\n(define-fun n1 () Bool true)\n",
    );
    for id in marked {
        writeln!(script, "(declare-const n{id} Bool)")?;
        if let Node::Gate(Expr(op, a, b, s)) = g.nodes[id - 2] {
            let expr = match op {
                Op::And => format!("and n{a} n{b}"),
                Op::Or => format!("or n{a} n{b}"),
                Op::Xor => format!("xor n{a} n{b}"),
                Op::Not => format!("not n{a}"),
                Op::Mux => format!("ite n{s} n{b} n{a}"),
            };
            writeln!(script, "(assert (= n{id} ({expr})))")?;
        }
    }
    writeln!(script, "(assert n{guard})\n(check-sat)")?;
    for id in &targets {
        for lit in [format!("(not n{id})"), format!("n{id}")] {
            writeln!(script, "(push)\n(assert {lit})\n(check-sat)\n(pop)")?;
        }
    }
    let path = n.probes.join(format!("{:x}", Sha256::digest(&script)));
    fs::create_dir_all(&path)?;
    fs::write(path.join("domain.smt2"), &script)?;
    let adjacent = n.solver.with_file_name("z3");
    let z3 = env::var_os("BIO2RTL_PROOF_Z3")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if adjacent.is_file() {
                adjacent
            } else {
                PathBuf::from("z3")
            }
        });
    let output = Command::new(z3)
        .current_dir(&path)
        .arg("domain.smt2")
        .output()?;
    fs::write(path.join("proof.log"), &output.stdout)?;
    let results = std::str::from_utf8(&output.stdout)?
        .split_whitespace()
        .map(|s| match s {
            "sat" => Ok(true),
            "unsat" => Ok(false),
            _ => Err("missing Boolean SAT verdict".into()),
        })
        .collect::<Result<Vec<_>>>()?;
    if !output.status.success() || results.len() != 2 * targets.len() + 1 {
        return Err("incomplete prefix proof".into());
    }
    if !results[0] {
        return Ok(None);
    }
    let mut values = BTreeMap::from([(0, 0), (1, 1)]);
    for (id, pair) in targets.into_iter().zip(results[1..].as_chunks::<2>().0) {
        let v = match pair {
            [true, false] => 0,
            [false, true] => 1,
            [true, true] => X,
            _ => return Err("inconsistent prefix projection".into()),
        };
        values.insert(id, v);
    }
    Ok(Some(values))
}
pub(crate) fn observation(n: &Network, start: &[u8], p: &PathState, name: &str) -> Result<Vec<u8>> {
    let (mut g, guard, _, v) = prefix(n, start, p);
    let observed = bit(&mut g, &v, n.ports[name][0]);
    Ok(match domains(n, &g, guard, &[observed])? {
        None => vec![],
        Some(d) if d[&observed] == X => vec![0, 1],
        Some(d) => vec![d[&observed]],
    })
}
pub(crate) enum WordDomain {
    Empty,
    Constant(u32),
    Varies,
}
pub(crate) fn word_domain(
    n: &Network,
    start: &[u8],
    p: &PathState,
    name: &str,
) -> Result<WordDomain> {
    let (mut g, guard, _, v) = prefix(n, start, p);
    let terms: Vec<_> = n.ports[name].iter().map(|&i| bit(&mut g, &v, i)).collect();
    let Some(domain) = domains(n, &g, guard, &terms)? else {
        return Ok(WordDomain::Empty);
    };
    let mut word = 0;
    for (i, id) in terms.iter().enumerate() {
        if domain[id] == X {
            return Ok(WordDomain::Varies);
        }
        word |= u32::from(domain[id]) << i;
    }
    Ok(WordDomain::Constant(word))
}
pub(crate) fn project(n: &Network, start: &[u8], p: &PathState) -> Result<Option<Vec<u8>>> {
    let (g, guard, qs, _) = prefix(n, start, p);
    let terms = qs
        .iter()
        .zip(&p.q)
        .filter(|(_, old)| **old == X)
        .map(|(&v, _)| v)
        .collect::<Vec<_>>();
    Ok(domains(n, &g, guard, &terms)?.map(|d| {
        qs.iter()
            .zip(&p.q)
            .map(|(i, &old)| if old == X { d[i] } else { old })
            .collect()
    }))
}
