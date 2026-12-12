//! Expose both sides of proposed cuts in monotone order. Each original RHS
//! is still an explicit proof goal for every valuation of preceding cuts.
use super::*;
pub(super) type Cut = (usize, usize, u32);

pub(super) fn instrument(module: &str, cuts: &[Cut], physical: bool) -> Result<String> {
    let width = cuts.len() * 32;
    let (header, body) = module.split_once(");").ok_or("invalid word module")?;
    let mut v = format!(
        "{header}, input [{}:0] cut_inputs, output [{}:0] cut_outputs);\n",
        width - 1,
        width - 1
    );
    let mut pending = cuts.iter().enumerate().peekable();
    for line in body.lines() {
        if let Some(&(lane, &(raw, lowered, mask))) = pending.peek() {
            let id = if physical { lowered } else { raw };
            if let Some(rhs) = line.strip_prefix(&format!("wire [31:0] n{id} = ")) {
                let bit = lane * 32;
                writeln!(
                    v,
                    "wire [31:0] before{id} = {rhs}\nassign cut_outputs[{bit}+:32]=before{id} & 32'h{mask:08x};\nwire [31:0] n{id}=(before{id} & 32'h{:08x}) | (cut_inputs[{bit}+:32] & 32'h{mask:08x});",
                    !mask
                )?;
                pending.next();
                continue;
            }
        }
        writeln!(v, "{line}")?;
    }
    if pending.next().is_some() {
        return Err("missing or unordered word correspondence".into());
    }
    Ok(v)
}

/// Check the single Boolean output of an exported combinational miter. Accept
/// only UNSAT. Leave the exact query and solver result alongside the other
/// evidence. Missing Z3 allows the caller to use the existing Yosys SAT path.
pub(super) fn solver(yosys: &Path) -> Option<PathBuf> {
    let sibling = yosys.with_file_name("z3");
    if sibling.is_file() {
        return Some(sibling);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|p| p.join("z3"))
        .find(|p| p.is_file())
}
/// Yosys gives each combinational signal a function of the same abstract state.
/// Instantiate that state once. Equations keep the DAG shared even in solvers
/// that expand a many-use define-fun during parsing. Only the combinational
/// Bool/bit-vector fragment is accepted. The source equations determine each
/// fresh word from earlier words; every primary-input valuation has a model.
fn single_state(source: &str, top: &str) -> Result<String> {
    let sort = format!("|{top}_s|");
    let application = regex::Regex::new(r"\((\|[^|]+\|) state\)")?;
    let symbol = regex::Regex::new(r"\|[^|]+\|")?;
    let mut defined = BTreeSet::new();
    let mut out = String::from("(set-logic QF_BV)\n");
    let state_decl = format!("(declare-sort {sort} 0)");
    let transition =
        format!("(define-fun |{top}_t| ((state {sort}) (next_state {sort})) Bool true)");
    let formal = format!("((state {sort})) ");
    let domain = format!("({sort}) ");
    for line in source.lines() {
        let code = line.split_once(" ;").map_or(line, |(c, _)| c).trim();
        if code.is_empty() || code.starts_with(';') || code == state_decl || code == transition {
            continue;
        }
        let (def, rest) = if let Some(s) = code.strip_prefix("(define-fun ") {
            (true, s)
        } else if let Some(s) = code.strip_prefix("(declare-fun ") {
            (false, s)
        } else {
            return Err("unsupported statement in combinational SMT export".into());
        };
        let (id, rest) = rest
            .strip_prefix('|')
            .and_then(|s| s.split_once("| "))
            .ok_or("invalid SMT symbol")?;
        let id = format!("|{id}|");
        let rest = rest
            .strip_prefix(if def { &formal } else { &domain })
            .and_then(|s| s.strip_suffix(')'))
            .ok_or("unexpected word proof domain")?;
        let (ty, rhs) = if let Some(x) = rest.strip_prefix("Bool") {
            ("Bool", x.trim())
        } else {
            let end = rest.find(')').ok_or("missing SMT bit width")? + 1;
            let ty = &rest[..end];
            ty.strip_prefix("(_ BitVec ")
                .and_then(|n| n.strip_suffix(')'))
                .ok_or("unsupported SMT sort")?
                .parse::<usize>()?;
            (ty, rest[end..].trim())
        };
        writeln!(out, "(declare-const {id} {ty})")?;
        if def {
            let expression = application.replace_all(rhs, "$1");
            if expression.is_empty()
                || symbol
                    .find_iter(&expression)
                    .any(|x| !defined.contains(x.as_str()))
            {
                return Err("undefined or cyclic word equation".into());
            }
            writeln!(out, "(assert (= {id} {expression}))")?;
        } else if !rhs.is_empty() {
            return Err("unexpected SMT input body".into());
        }
        if !defined.insert(id) {
            return Err("duplicate word equation".into());
        }
    }
    let output = format!("|{top}_n ok|");
    if !defined.contains(&output) {
        return Err("missing combinational proof output".into());
    }
    // Eliminate the acyclic wiring equations separately for each obligation.
    // Incremental bit blasting would otherwise retain all unconstrained nets
    // from the domain-feasibility check in the counterexample query.
    let check = "(check-sat-using (then simplify solve-eqs smt))";
    writeln!(out, "{check}\n(assert (not {output}))\n{check}")?;
    Ok(out)
}

pub(super) fn query(z3: &Path, dir: &Path, name: &str, top: &str) -> Result<String> {
    let export = fs::read_to_string(dir.join(format!("{name}.smt2")))?;
    let query = format!("{name}_check.smt2");
    fs::write(dir.join(&query), single_state(&export, top)?)?;
    let run = Command::new(z3)
        .current_dir(dir)
        .args(["-T:60", &query])
        .output()?;
    fs::write(dir.join(format!("{name}.result")), &run.stdout)?;
    if !run.status.success() {
        return Err("word solver exited with an error".into());
    }
    let output = String::from_utf8(run.stdout)?;
    match output.lines().collect::<Vec<_>>().as_slice() {
        ["sat", answer @ ("unsat" | "sat" | "unknown" | "timeout")] => Ok((*answer).to_string()),
        ["timeout" | "unknown"] => Ok("unknown".into()),
        _ => Err("inconsistent word equation domain or invalid solver response".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::single_state;
    #[test]
    fn cut_equations_preserve_shared_inputs_and_reject_forward_references() {
        let valid = "(declare-sort |m_s| 0)\n(declare-fun |a| (|m_s|) Bool)\n(define-fun |m_n ok| ((state |m_s|)) Bool (= (|a| state) (|a| state)))";
        let query = single_state(valid, "m").unwrap();
        assert!(query.contains("(assert (= |m_n ok| (= |a| |a|)))"));
        assert_eq!(query.matches("(check-sat-using ").count(), 2);
        assert!(query.contains("\n(assert (not |m_n ok|))\n"));
        assert!(single_state(&valid.replace("(|a| state)", "(|m_n ok| state)"), "m").is_err());
        assert!(single_state(&format!("{valid}\n(assert false)"), "m").is_err());
    }
}
