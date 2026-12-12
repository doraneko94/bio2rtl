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
pub(super) fn query(z3: &Path, dir: &Path, name: &str, top: &str) -> Result<String> {
    use std::io::Write as _;
    let query = format!("{name}.smt2");
    let mut file = fs::OpenOptions::new().append(true).open(dir.join(&query))?;
    writeln!(
        file,
        "(declare-const state |{top}_s|)\n(assert (not (|{top}_n ok| state)))\n(check-sat)"
    )?;
    let run = Command::new(z3)
        .current_dir(dir)
        .args(["-T:60", &query])
        .output()?;
    fs::write(dir.join(format!("{name}.result")), &run.stdout)?;
    if !run.status.success() {
        return Err("word solver exited with an error".into());
    }
    Ok(String::from_utf8(run.stdout)?.trim().to_string())
}
