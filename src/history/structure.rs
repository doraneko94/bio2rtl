//! Audit the specialized RTL against the history sharing metadata.
use super::*;
#[derive(Parser)]
struct Check {
    #[arg(long)]
    sv: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
fn verify(s: &str, m: &Value) -> Result<(bool, String)> {
    let mut text = format!(
        "BIO2RTL HISTORY-COALESCED SV STRUCTURE CHECK\n{}\n",
        "=".repeat(96)
    );
    if m["n_a"] == true {
        text.push_str("OPTIONAL RESULT: N/A\nidentity transform: PASS\nRESULT: PASS\n");
        return Ok((true, text));
    }
    let [a, b] = items(&m["registers"]) else {
        return Err("expected two history registers".into());
    };
    let (a, b, h) = (name(a)?, name(b)?, name(&m["history_register"])?);
    let top = int(&m["width"])? - 1;
    let decl = |r: &str| s.contains(&format!("logic [{top}:0] r_{r};"));
    let next = |r: &str| s.contains(&format!("wire [{top}:0] d_{r};"));
    let alias = |r: &str| s.contains(&format!("wire [{top}:0] r_{r} = r_{h};"));
    let mut ok = true;
    for (check, passed) in [
        ("history_storage_decl", decl(h)),
        ("first_alias", alias(a)),
        ("second_alias", alias(b)),
        ("old_storage_removed", !decl(a) && !decl(b)),
        ("merged_next_decl", next(h)),
        ("old_next_removed", !next(a) && !next(b)),
        ("single_reset", s.matches(&format!("r_{h} <=")).count() == 2),
        (
            "storage_comment",
            s.contains(&format!("-> {} bits", int(&m["candidate_storage_bits"])?)),
        ),
        (
            "balanced_braces",
            s.matches('{').count() == s.matches('}').count(),
        ),
        (
            "balanced_parens",
            s.matches('(').count() == s.matches(')').count(),
        ),
    ] {
        writeln!(text, "{check:32}: {}", if passed { "PASS" } else { "FAIL" }).unwrap();
        ok &= passed;
    }
    writeln!(text, "\nRESULT: {}", if ok { "PASS" } else { "FAIL" }).unwrap();
    Ok((ok, text))
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Check::parse_from(args);
    let (ok, s) = verify(
        &std::fs::read_to_string(a.sv).map_err(|e| e.to_string())?,
        &read_json(&a.metadata)?,
    )?;
    write_text(&a.output, &s)?;
    if ok { Ok(s) } else { Err(s) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_alias_and_duplicate_history_driver_fail_the_audit() {
        let meta = json!({"registers":["left","right"],"history_register":"shared",
                          "width":2,"candidate_storage_bits":7});
        let good = "\
// Physical storage plan: 9 -> 7 bits
logic [1:0] r_shared;
wire [1:0] r_left = r_shared;
wire [1:0] r_right = r_shared;
wire [1:0] d_shared;
always_ff @(posedge clk)
    if (reset) r_shared <= 0;
    else r_shared <= d_shared;
";
        assert!(verify(good, &meta).unwrap().0);
        for (source, check) in [
            (
                good.replace("r_right = r_shared", "r_right = 0"),
                "second_alias",
            ),
            (
                format!("{good}always_ff @(posedge clk) r_shared <= 0;"),
                "single_reset",
            ),
        ] {
            let (ok, report) = verify(&source, &meta).unwrap();
            assert!(!ok);
            assert!(report.contains(&format!("{check:32}: FAIL")));
        }
    }
}
