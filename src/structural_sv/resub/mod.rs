//! Recover the lowest-area one-cell replacements for a Boolean output without creating feedback.
mod candidates;
use super::{
    bdd::{Bdd, Id},
    syntax::Model,
    word::Compile,
    *,
};
use candidates::{Candidates, Signal};
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::Value;

#[derive(Parser)]
struct Args {
    sv: PathBuf,
    #[arg(long)]
    json: Option<PathBuf>,
    #[arg(long, default_value_t = 250, allow_hyphen_values = true)]
    max_sources: isize,
}
fn rank(s: &str) -> (bool, bool, bool, usize) {
    (
        s.starts_with("d_"),
        s.starts_with("act_"),
        s.starts_with("en_"),
        s.len(),
    )
}
fn base(s: &str) -> &str {
    s.split('[').next().unwrap_or(s)
}
fn function(c: &mut Compile<Bdd>, name: &str) -> Result<Id> {
    if let Some((n, i)) = name.split_once('[') {
        let i = i
            .trim_end_matches(']')
            .parse::<usize>()
            .map_err(|e| e.to_string())?;
        return c
            .signal(n)?
            .get(i)
            .copied()
            .ok_or("tuple index out of range".into());
    }
    let v = c.signal(name)?;
    if let [f] = v.as_slice() {
        Ok(*f)
    } else {
        Err(format!("{name} is vector width {}", v.len()))
    }
}
fn dependents(model: &Model) -> Map<String, Set<String>> {
    let mut refs: Map<_, Set<_>> = Map::new();
    let whole = model.whole.iter();
    let bits = model
        .bits
        .iter()
        .filter(|((n, _), _)| !model.whole.contains_key(n))
        .map(|((n, _), v)| (n, v));
    for (n, expr) in whole.chain(bits) {
        let mut inputs = Set::new();
        expr.identifiers(&mut inputs);
        for input in inputs {
            refs.entry(input).or_default().insert(n.clone());
        }
    }
    refs
}
fn feedback<'a>(target: &'a str, users: &'a Map<String, Set<String>>) -> Set<&'a str> {
    let mut found = Set::new();
    let mut todo = vec![target];
    while let Some(n) = todo.pop() {
        if found.insert(n)
            && let Some(ds) = users.get(n)
        {
            todo.extend(ds.iter().map(String::as_str));
        }
    }
    found
}
#[derive(Serialize)]
#[serde(untagged)]
enum Target<'a> {
    Match {
        support: Vec<&'a str>,
        support_n: usize,
        pool_n: usize,
        best: Vec<Vec<Value>>,
    },
    Error {
        error: String,
    },
}
#[derive(Serialize)]
struct Analysis<'a> {
    sv: &'a Path,
    primary_vars: usize,
    bdd_nodes_after_compile: usize,
    targets: IndexMap<&'a str, Target<'a>>,
}
fn analyze(model: &Model, input: &Path, targets: &[&str], limit: isize) -> Result<String> {
    let assigned = model.assigned();
    let primary: Vec<_> = model.primary_bits(&assigned).into_iter().collect();
    let mut compiler = Compile::new(model, Bdd::new(primary.iter().cloned()), false);
    let mut names = Vec::new();
    for n in assigned {
        let width = model.widths.get(&n).copied().unwrap_or(1);
        if width == 1 {
            names.push(n);
        } else {
            names.extend((0..width).map(|i| label(&n, i)));
        }
    }
    let mut reps = IndexMap::<Id, &str>::new();
    for n in names.iter().chain(&primary) {
        if let Ok(id) = function(&mut compiler, n) {
            let name = reps.entry(id).or_insert(n);
            if rank(n) < rank(name) {
                *name = n;
            }
        }
    }
    let supports: Map<_, _> = reps
        .keys()
        .map(|&f| (f, compiler.logic.support(f)))
        .collect();
    let users = dependents(model);
    let mut result = IndexMap::new();
    for &target in targets {
        let f = match function(&mut compiler, target) {
            Ok(f) => f,
            Err(error) => {
                result.insert(target, Target::Error { error });
                continue;
            }
        };
        let excluded = feedback(base(target), &users);
        let b = &mut compiler.logic;
        let support = b.support(f);
        let mut candidates = Candidates::new();
        let mut pool: Vec<Signal> = Vec::new();
        for (&id, &name) in &reps {
            if !excluded.contains(base(name)) && supports[&id].is_subset(&support) {
                candidates.direct(b, f, (id, name));
                pool.push((id, name));
            }
        }
        pool.sort_by_key(|(_, n)| rank(n));
        pool.truncate(if limit < 0 {
            pool.len().saturating_sub(limit.unsigned_abs())
        } else {
            limit as usize
        });
        candidates.search(b, f, &pool);
        result.insert(
            target,
            Target::Match {
                support_n: support.len(),
                support: support.into_iter().map(|i| primary[i].as_str()).collect(),
                pool_n: pool.len(),
                best: candidates.output(),
            },
        );
    }
    let out = Analysis {
        sv: input,
        primary_vars: primary.len(),
        bdd_nodes_after_compile: compiler.logic.len(),
        targets: result,
    };
    let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
    Ok(crate::event_relation::ascii_json(text) + "\n")
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Args::parse_from(argv);
    let model = Model::read(&fs::read_to_string(&a.sv).map_err(|e| e.to_string())?)?;
    // These are the output bits selected by the original standalone command.
    let targets = [
        "d_P00_store[0]",
        "d_P01_store[0]",
        "d_P03_store[0]",
        "d_P08[0]",
        "d_P08[1]",
    ];
    let report = analyze(&model, &a.sv, &targets, a.max_sources)?;
    if let Some(path) = a.json {
        write_text(&path, &report)?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    #[test]
    fn compare_candidate_search_and_pool_limits_with_fixed_python() {
        let model = Model::read(include_str!(
            "../../../tests/fixtures/boolean_candidates.sv"
        ))
        .unwrap();
        let targets = [
            "d_P00_store[0]",
            "d_P01_store[0]",
            "d_P03_store[0]",
            "d_P08[0]",
            "d_P08[1]",
        ];
        for (limit, expected) in [
            (
                0,
                "c2153ca619c89937deb596c49bcb003f683dfd6248c05a7d78a89e73623fa140",
            ),
            (
                4,
                "5f138b216105b6e3e66b2bb65d849caedf78e4182161cf34310f28dae59d68ff",
            ),
            (
                250,
                "2408a48e3588f0749dff6382d0d69dbb1792dc09574eb832280e6440d9695c4b",
            ),
            (
                -1,
                "bcf9ac0182afc778cf3cbfc5819e9998ebec8df3f0a6f69f62fbb1c4a1c6479c",
            ),
        ] {
            let output = analyze(&model, Path::new("input.sv"), &targets, limit).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(output.as_bytes())),
                expected,
                "candidate limit {limit}"
            );
        }
    }
}
