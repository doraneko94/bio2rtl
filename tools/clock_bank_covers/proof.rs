use super::{Contracts, Failure, Result, Value, json, require};
use bio2rtl::boolean::{Expr, proof::Domain};
use num_bigint::BigUint;
use std::collections::{BTreeMap as Map, BTreeSet as Set, VecDeque};

fn field<'a>(row: &'a Value, key: &str) -> Result<&'a Value> {
    row.get(key)
        .ok_or_else(|| Failure::Error(format!("'{key}'")))
}
fn name<'a>(row: &'a Value, key: &str) -> Result<&'a str> {
    field(row, key)?
        .as_str()
        .ok_or_else(|| Failure::Error(format!("invalid net {key}")))
}
fn without(row: &Value, skip: &[&str]) -> Result<Value> {
    let obj = row
        .as_object()
        .ok_or_else(|| Failure::Error("expected object".into()))?;
    Ok(Value::Object(
        obj.iter()
            .filter(|(k, _)| !skip.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    ))
}
fn parse(v: &Value) -> Result<Expr> {
    Expr::parse(v).map_err(Failure::Unsupported)
}
fn recurrences(contract: &Value, ffs: &[Value], qb: &Map<String, String>) -> Result<Vec<Expr>> {
    let comb = field(contract, "combinational_outputs")?
        .as_object()
        .ok_or_else(|| Failure::Error("invalid combinational outputs".into()))?
        .iter()
        .map(|(k, v)| Ok((k.clone(), parse(v)?)))
        .collect::<Result<Map<_, _>>>()?;
    ffs.iter()
        .map(|ff| {
            parse(field(ff, "d_expr")?)?
                .expand_named(&comb)
                .and_then(|e| e.normalize_complements(qb))
                .map_err(Failure::Unsupported)
        })
        .collect()
}
fn advance(table: &[BigUint], bank: &[usize], index: usize, state: usize) -> usize {
    bank.iter().fold(state, |s, &j| {
        (s & !(1 << j)) | (usize::from(table[j].bit(index as u64)) << j)
    })
}
fn env(names: &[String], state: usize) -> Map<&str, usize> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), (state >> i) & 1))
        .collect()
}
pub(super) fn compare(a: &Contracts, b: &Contracts) -> Result<Value> {
    require(
        !a.is_empty() && a.keys().eq(b.keys()),
        "contract sets differ or are empty",
    )?;
    let changed = a.iter().filter(|(k, v)| b[*k] != **v).collect::<Vec<_>>();
    if changed.is_empty() {
        return Ok(json!({"status":"PASS","identical_contracts":a.len()}));
    }
    require(
        changed.len() == 1,
        "expected exactly one changed control contract",
    )?;
    let (key, left) = changed[0];
    let right = &b[key];
    require(
        without(left, &["derivation", "dffs"])? == without(right, &["derivation", "dffs"])?,
        "interfaces or combinational logic differ",
    )?;
    let dffs = |c: &Value| -> Result<Vec<Value>> {
        field(c, "dffs")?
            .as_array()
            .cloned()
            .ok_or_else(|| Failure::Error("invalid dffs".into()))
    };
    let ff = dffs(left)?;
    let right_ff = dffs(right)?;
    let pins = |rows: &[Value]| {
        rows.iter()
            .map(|r| without(r, &["d_expr"]))
            .collect::<Result<Vec<_>>>()
    };
    require(
        pins(&ff)? == pins(&right_ff)?,
        "state elements or pin connections differ",
    )?;
    require(
        !ff.is_empty() && ff.iter().all(|r| r["cell"] == "DFFR"),
        "requires reset-to-zero DFFR cells",
    )?;
    require(
        ff.iter().all(|r| r["reset"] == ff[0]["reset"]),
        "requires a common reset",
    )?;
    let clocks = ff
        .iter()
        .map(|r| name(r, "clock"))
        .collect::<Result<Set<_>>>()?;
    require(clocks.len() == 2, "requires two clock banks")?;
    let inv = a
        .values()
        .flat_map(|c| c["primitives"].as_array().into_iter().flatten())
        .filter(|p| {
            let (Some(i), Some(o)) = (p["input"].as_str(), p["output"].as_str()) else {
                return false;
            };
            p["kind"] == "clock_inverter"
                && i != o
                && clocks.contains(i)
                && clocks.contains(o)
                && p["input_expr"] == json!(["VAR", i])
        })
        .collect::<Vec<_>>();
    require(
        inv.len() == 1,
        "clock banks must be driven by one clock and its direct inversion",
    )?;
    let q = ff
        .iter()
        .map(|r| name(r, "q").map(str::to_owned))
        .collect::<Result<Vec<_>>>()?;
    let qb = ff
        .iter()
        .zip(&q)
        .map(|(r, q)| Ok((name(r, "qb")?.into(), q.clone())))
        .collect::<Result<Map<String, String>>>()?;
    require(
        q.iter().chain(qb.keys()).collect::<Set<_>>().len() == 2 * ff.len(),
        "ambiguous state nets",
    )?;
    let funcs = [
        recurrences(left, &ff, &qb)?,
        recurrences(right, &right_ff, &qb)?,
    ];
    let mut external = Set::new();
    for e in funcs.iter().flatten() {
        e.variables(&mut external)
    }
    for n in &q {
        external.remove(n);
    }
    let external = Vec::from_iter(external);
    let vars = q.iter().chain(&external).cloned().collect::<Vec<_>>();
    let domain = Domain::new(&vars, 20).map_err(Failure::Unsupported)?;
    let tables = funcs
        .iter()
        .map(|f| {
            f.iter()
                .map(|e| domain.table(e).map_err(Failure::Unsupported))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    let clocks = Vec::from_iter(clocks);
    let banks = clocks
        .iter()
        .map(|c| {
            ff.iter()
                .enumerate()
                .filter_map(|(i, r)| (r["clock"] == *c).then_some(i))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut work = VecDeque::from([(0usize, 0usize), (0, 1)]);
    let mut seen = work.iter().copied().collect::<Set<_>>();
    let mut checks = 0usize;
    while let Some((state, clock)) = work.pop_front() {
        for input in 0..1usize << external.len() {
            let index = state | (input << q.len());
            let next = advance(&tables[0], &banks[clock], index, state);
            let other = advance(&tables[1], &banks[clock], index, state);
            checks += 1;
            if next != other {
                return Ok(
                    json!({"status":"FAIL","state":env(&q,state),"clock":clocks[clock],"inputs":env(&external,input),
                "q_bits_lsb_first":q,"reference_next":next,"candidate_next":other}),
                );
            }
            let node = (next, 1 - clock);
            if seen.insert(node) {
                work.push_back(node)
            }
        }
    }
    let nodes = seen
        .into_iter()
        .map(|(s, i)| (s, clocks[i]))
        .collect::<Vec<_>>();
    Ok(
        json!({"status":"PASS","changed_contract":key,"identical_contracts":a.len()-1,"q_bits_lsb_first":q,
        "reset_net":field(&ff[0],"reset")?,"reset_state":0,"clock_inverter":inv[0],"free_inputs":external,"reachable_state_and_next_clock":nodes,"transition_checks":checks}),
    )
}
