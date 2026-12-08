//! Challenge each independent check on the full mapped reference circuit.
use super::{Result, load};
use regex::Regex;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

pub(super) fn check(bin: &Path, root: &Path, selection: &str) -> Result<()> {
    let strict = root.join(selection).join("structural_strict");
    let original = fs::read_to_string(strict.join("candidate.v"))?;
    let first_ff = Regex::new(r"(?m)^  DFFR [^\n]+$")?
        .find(&original)
        .ok_or("missing mapped FF")?;
    let ff = first_ff.as_str();
    let alter_ff = |pin: &str, signal: &str| -> Result<String> {
        let pattern = Regex::new(&format!(r"\.{pin}\([^)]+\)"))?;
        if !pattern.is_match(ff) {
            return Err(format!("missing {pin} pin").into());
        }
        let mut sv = original.clone();
        sv.replace_range(
            first_ff.range(),
            &pattern.replace(ff, format!(".{pin}({signal})")),
        );
        Ok(sv)
    };
    let append = |cells: &str| original.replacen("endmodule", &format!("{cells}\nendmodule"), 1);
    let gpio = Regex::new(r"(?m)^(  assign gpio_out\[0\] = )([^;]+);$")?;
    let output = gpio.replace(&original, "${1}~(${2});");
    let cases = [
        (
            "clock",
            alter_ff("CK", "reset")?,
            ["state_sequential"].as_slice(),
        ),
        ("async", alter_ff("RST", "clk")?, &["state_sequential"]),
        (
            "undriven",
            alter_ff("D", "unconnected_data")?,
            &["state_sequential", "driver_integrity"],
        ),
        ("gpio", output.into_owned(), &["output_boolean"]),
        (
            "extra_ff",
            append(
                "  DFFR u_extra (.CK(clk), .D(reset), .RST(reset), .Q(extra_q), .QB(extra_qb));",
            ),
            &["state_sequential"],
        ),
        (
            "two_drivers",
            append(
                "  INV_X1 u_first (.A(clk), .Y(extra_net));\n  INV_X1 u_second (.A(reset), .Y(extra_net));",
            ),
            &["driver_integrity"],
        ),
        (
            "cycle",
            append("  INV_X1 u_loop (.A(loop_back), .Y(loop_back));"),
            &["combinational_acyclic"],
        ),
    ];
    for (name, source, failed) in cases {
        let work = root.join("mutations").join(name);
        fs::create_dir_all(&work)?;
        fs::copy(strict.join("behavioral.sv"), work.join("behavioral.sv"))?;
        fs::write(work.join("candidate.v"), source)?;
        let run = Command::new(bin)
            .current_dir(&work)
            .env("PATH", root.join("no-executables"))
            .env("BIO2RTL_PYTHON", root.join("no-python"))
            .args([
                "verify-generic-structural",
                "--behavioral",
                "behavioral.sv",
                "--candidate",
                "candidate.v",
                "--json",
                "strict.json",
                "--txt",
                "strict.txt",
            ])
            .output()?;
        let v: Value = load(&work.join("strict.json"))?;
        if run.status.code() != Some(2)
            || v["result"] != "FAIL"
            || ![
                "state_sequential",
                "output_boolean",
                "driver_integrity",
                "combinational_acyclic",
            ]
            .iter()
            .all(|k| v["checks"][*k].as_bool() == Some(!failed.contains(k)))
        {
            return Err(
                format!("{name}: unexpected audit {} ({})", v["checks"], run.status).into(),
            );
        }
    }
    println!("Seven defective structural circuits rejected by their respective checks");
    Ok(())
}
