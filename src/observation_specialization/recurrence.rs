//! Factor a vector's common shift and clear enables after proving its single-bit update identity.
use super::*;
use num_bigint::BigUint;
use regex::Regex;
use std::{fs, ops::Range, sync::LazyLock};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    source: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    meta: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

struct Equation<'a> {
    updates: Vec<&'a str>,
    shifts: Vec<&'a str>,
    data: &'a str,
}
impl<'a> Equation<'a> {
    fn parse(r: &str, i: usize, rhs: &'a str) -> Option<Self> {
        static HOLD: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^\s*&\s*~\((.*?)\)\)\s*\|\s*\((.*)\)$").unwrap());
        static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z_$][\w$]*$").unwrap());
        static TERM: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\(\s*([a-zA-Z_$][\w$]*)\s*&\s*([^()]+?)\s*\)").unwrap());
        let tail = rhs.trim().strip_prefix(&format!("({r}[{i}]"))?;
        let hold = HOLD.captures(tail)?;
        let updates = hold
            .get(1)?
            .as_str()
            .split('|')
            .map(str::trim)
            .collect::<Vec<_>>();
        if !updates.iter().all(|u| ID.is_match(u)) {
            return None;
        }
        let body = hold.get(2)?.as_str().trim();
        let mut end = 0;
        let mut shifts = Vec::new();
        let mut common = None;
        for term in TERM.captures_iter(body) {
            let span = term.get(0)?;
            let action = term.get(1)?.as_str();
            let data = term.get(2)?.as_str().trim();
            let separator = if shifts.is_empty() { "" } else { "|" };
            if body[end..span.start()].trim() != separator
                || !updates.contains(&action)
                || common.is_some_and(|s| s != data)
            {
                return None;
            }
            common = Some(data);
            shifts.push(action);
            end = span.end();
        }
        if !body[end..].trim().is_empty() {
            return None;
        }
        Some(Self {
            updates,
            shifts,
            data: common?,
        })
    }
}

// Independent actions in each group enter the equation only through their OR.
// Check each reachable pair of OR values, weighting it by its full assignment count.
fn proof_cases(shifts: usize, clears: usize) -> Result<Value> {
    let asserted = |n| (BigUint::from(1u8) << n) - BigUint::from(1u8);
    let mut cases = BigUint::default();
    for (shift, sn) in [(false, 1u8.into()), (true, asserted(shifts))] {
        for (clear, cn) in [(false, 1u8.into()), (true, asserted(clears))] {
            let count = &sn * cn;
            for old in [false, true] {
                for data in [false, true] {
                    let original = old && !(shift || clear) || shift && data;
                    let factored = if shift {
                        data
                    } else if clear {
                        false
                    } else {
                        old
                    };
                    if original != factored && count != BigUint::default() {
                        return Err("FAIL shift/clear identity".into());
                    }
                    cases += &count;
                }
            }
        }
    }
    serde_json::from_str(&cases.to_string()).map_err(|e| e.to_string())
}

type Equations<'a> = Map<(&'a str, usize), (Range<usize>, &'a str)>;
fn factor(source: &str) -> Result<(String, Vec<Value>)> {
    static REG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^logic\s+\[(\d+):0\]\s+r_([A-Za-z0-9_$]+)\s*;\s*$").unwrap()
    });
    static WIRE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^wire\s+\[(\d+):0\]\s+d_([A-Za-z0-9_$]+)\s*;\s*$").unwrap()
    });
    static ASSIGN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^assign\s+d_([A-Za-z0-9_$]+)\[(\d+)\]\s*=\s*(.*);\s*$").unwrap()
    });
    let mut wires = Map::new();
    for c in WIRE.captures_iter(source) {
        wires
            .entry((c.get(1).unwrap().as_str(), c.get(2).unwrap().as_str()))
            .or_insert(c.get(0).unwrap().start());
    }
    let mut equations = Equations::new();
    for c in ASSIGN.captures_iter(source) {
        let Ok(bit) = c[2].parse::<usize>() else {
            continue;
        };
        equations
            .entry((c.get(1).unwrap().as_str(), bit))
            .or_insert((c.get(0).unwrap().range(), c.get(3).unwrap().as_str()));
    }
    let mut edits = Vec::new();
    let mut applied = Vec::new();
    for declaration in REG.captures_iter(source) {
        let rid = &declaration[2];
        let Some(&at) = wires.get(&(&declaration[1], rid)) else {
            continue;
        };
        let Some(width) = declaration[1]
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_add(1))
        else {
            continue;
        };
        if width < 2 || width > equations.len() {
            continue;
        }
        let reg = format!("r_{rid}");
        let d = format!("d_{rid}");
        let parse = |bit| {
            let (span, rhs) = equations.get(&(rid, bit))?;
            Some((span.clone(), Equation::parse(&reg, bit, rhs)?))
        };
        let Some((first_span, first)) = parse(0) else {
            continue;
        };
        let clear = first
            .updates
            .iter()
            .copied()
            .filter(|a| !first.shifts.contains(a))
            .collect::<Vec<_>>();
        if clear.is_empty() {
            continue;
        }
        let mut spans = vec![first_span];
        for i in 1..width {
            let Some((span, eq)) = parse(i) else { break };
            if eq.updates != first.updates
                || eq.shifts != first.shifts
                || eq.data.replace(' ', "") != format!("{reg}[{}]", i - 1)
            {
                break;
            }
            spans.push(span);
        }
        if spans.len() != width {
            continue;
        }
        let unique = |actions: &[&str]| actions.iter().collect::<Set<_>>().len();
        let cases = proof_cases(unique(&first.shifts), unique(&clear))?;
        let shift_wire = format!("obs_{}_shift", rid.to_ascii_lowercase());
        let clear_wire = format!("obs_{}_clear", rid.to_ascii_lowercase());
        let block = format!(
            "// Exact generic shift/clear recurrence factorization for {rid}.\nwire {shift_wire} = {};\nwire {clear_wire} = {};\n",
            first.shifts.join(" | "),
            clear.join(" | ")
        );
        edits.push((at..at, block));
        for (i, span) in spans.into_iter().enumerate() {
            let data = if i == 0 {
                first.data.to_owned()
            } else {
                format!("{reg}[{}]", i - 1)
            };
            edits.push((
                span,
                format!(
                    "assign {d}[{i}] = {shift_wire} ? {data} : ({clear_wire} ? 1'b0 : {reg}[{i}]);"
                ),
            ));
        }
        applied.push(json!({"rid":rid,"rname":reg,"dname":d,"width":width,"input_expr":first.data,"update_actions":first.updates,"shift_actions":first.shifts,"clear_actions":clear,"proof_cases":cases,"shift_wire":shift_wire,"clear_wire":clear_wire}));
    }
    edits.sort_by_key(|e| e.0.start);
    let mut result = String::with_capacity(source.len());
    let mut offset = 0;
    for (span, value) in edits {
        result.push_str(
            source
                .get(offset..span.start)
                .ok_or("overlapping recurrence equations")?,
        );
        result.push_str(&value);
        offset = span.end;
    }
    result.push_str(&source[offset..]);
    Ok((result, applied))
}

pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Args::parse_from(argv);
    let source = fs::read_to_string(&a.source)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (out, candidates) = factor(&source)?;
    write_text(&a.output, &out)?;
    let mut report = String::new();
    let meta = if candidates.is_empty() {
        writeln!(report,"BIO2RTL GENERIC SHIFT/CLEAR RECURRENCE\n{}\nOPTIONAL RESULT: N/A\nidentity transform: PASS","=".repeat(96)).unwrap();
        json!({"version":"generic-shift-clear-recurrence-v1","n_a":true,"source_sha256":hash(&a.source)?,"output_sha256":hash(&a.output)?,"applied":[]})
    } else {
        writeln!(report,"BIO2RTL GENERIC SHIFT/CLEAR RECURRENCE FACTOR\n{}\nsource bytes : {}\noutput bytes : {}\ncandidates   : {}","=".repeat(96),source.len(),out.len(),candidates.len()).unwrap();
        for c in &candidates {
            writeln!(
                report,
                "{}: width={} shift={} clear={} proof_cases={}",
                name(&c["rid"])?,
                c["width"],
                repr(&c["shift_actions"]),
                repr(&c["clear_actions"]),
                c["proof_cases"]
            )
            .unwrap();
        }
        report.push_str("No register ID, protocol constant, address, event ID, or action ID is selected by the pass.\n");
        json!({"version":"generic-shift-clear-recurrence-factor-v1","source_sha256":hash(&a.source)?,"output_sha256":hash(&a.output)?,"candidates":candidates,"candidate_count":candidates.len(),"proof_model":"EXHAUSTIVE_BOOLEAN_IDENTITY_OVER_INDEPENDENT_UPDATE_ACTIONS_OLD_BIT_AND_SHIFT_DATA","result":"PASS"})
    };
    report.push_str("RESULT: PASS\n");
    write_json(&a.meta, &meta)?;
    write_text(&a.report, &report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aggregated_action_assignments_have_the_same_multiplicity_as_full_enumeration() {
        for s in 0..5 {
            for c in 0..5 {
                let mut count = 0;
                for mask in 0..1 << (s + c) {
                    let shift = mask & ((1 << s) - 1) != 0;
                    let clear = mask >> s != 0;
                    for old in [false, true] {
                        for data in [false, true] {
                            assert_eq!(
                                (mask == 0 && old) || shift && data,
                                if shift {
                                    data
                                } else if clear {
                                    false
                                } else {
                                    old
                                }
                            );
                            count += 1;
                        }
                    }
                }
                assert_eq!(proof_cases(s, c).unwrap(), json!(count));
            }
        }
        assert_eq!(
            proof_cases(65, 63).unwrap().to_string(),
            (BigUint::from(1u8) << 130usize).to_string()
        );
    }
    #[test]
    fn skip_partial_or_mixed_equations() {
        for rhs in [
            "(q[1] & ~(a | b)) | ((a & x) & (b & x))",
            "(q[1] & ~(a | b)) | ((a & x) | (b & y))",
            "(q[1] & ~(a | b)) | ((unrelated & x))",
        ] {
            assert!(Equation::parse("q", 1, rhs).is_none());
        }
    }
}
