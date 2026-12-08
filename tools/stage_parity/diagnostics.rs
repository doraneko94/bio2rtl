//! Check the diagnostic commands' exit codes, file contents and signal traces against Python.
use super::*;
const NETLIST: &str = "verify_structural_netlist_equivalence.py";
const DIRECTED: &str = "run_dedicated_event_directed_model.py";

fn netlist(run: &Runner, reference: &Path, candidate: &Path, want: Option<i32>) -> Result<()> {
    let json = run.work.join("compare.json");
    let txt = run.work.join("compare.txt");
    let mut first = None;
    for py in [true, false] {
        let mut cmd = run.command(py, NETLIST, "compare-structural-netlists");
        let output = cmd
            .arg("--reference")
            .arg(reference)
            .arg("--candidate")
            .arg(candidate)
            .arg("--json")
            .arg(&json)
            .arg("--txt")
            .arg(&txt)
            .output()?;
        let code = output
            .status
            .code()
            .ok_or("netlist comparison was interrupted")?;
        if let Some(want) = want {
            assert_eq!(code, want, "{}", candidate.display());
        }
        let mut files = Vec::new();
        for path in [&json, &txt] {
            if path.exists() {
                files.push(fs::read(path)?);
                fs::remove_file(path)?;
            }
        }
        let rejection = if files.is_empty() {
            let text = String::from_utf8_lossy(&output.stderr);
            Some(
                [
                    "maximum recursion depth exceeded",
                    "DFF instance sets differ",
                ]
                .into_iter()
                .find(|s| text.contains(s))
                .ok_or_else(|| format!("unexpected rejection: {text}"))?,
            )
        } else {
            assert_eq!(files.len(), 2);
            assert_eq!(files[1], output.stdout);
            None
        };
        let result = (code, files, output.stdout, rejection);
        if let Some(expected) = &first {
            assert_eq!(&result, expected, "{}", candidate.display());
        } else {
            first = Some(result);
        }
    }
    Ok(())
}
pub(super) fn netlist_fixtures(run: &Runner) -> Result<()> {
    let source = concat!(
        "AND2_X1 and0 (.A(data), .B(enable), .Y(both));\n",
        "NOR2 nor0 (.A(data), .B(enable), .Y(neither));\n",
        "MUX2 mux0 (.A(both), .B(neither), .S(qb), .Y(next));\n",
        "XOR2 xor0 (.A(q), .B(1'd1), .Y(inv));\n",
        "CLKBUF_X1 clk0 (.A(strobe), .Y(ck));\n",
        "DFFR ff (.D(next), .CK(ck), .RST(reset), .Q(q), .QB(qb));\n",
        "DFFS ff2 (.D(inv), .CK(strobe), .SET(set), .Q(out));\n"
    );
    let reference = run.work.join("reference.v");
    let candidate = run.work.join("candidate.v");
    fs::write(&reference, source)?;
    for (candidate_text, code) in [
        (source.to_owned(), 0),
        (
            source
                .replace(
                    "CLKBUF_X1 clk0",
                    "INV_X1 inv1 (.A(strobe), .Y(bar));\nINV_X1 clk0",
                )
                .replace("clk0 (.A(strobe)", "clk0 (.A(bar)"),
            0,
        ),
        (source.replace(".D(next)", ".D(q)"), 1),
        (source.replace(".CK(ck)", ".CK(q)"), 1),
        (source.replace(".RST(reset)", ".RST(strobe)"), 1),
        (source.replace(", .QB(qb)", ""), 1),
        (source.replace("DFFR ff ", "DFFR different "), 1),
    ] {
        fs::write(&candidate, candidate_text)?;
        netlist(run, &reference, &candidate, Some(code))?;
    }
    Ok(())
}

fn directed(
    run: &Runner,
    ir: &Path,
    apply: bool,
    expect_failure: bool,
    succeeds: bool,
) -> Result<()> {
    let dir = run.work.join("traces");
    let code = match (expect_failure, succeeds) {
        (true, true) => 2,
        (false, false) => 1,
        _ => 0,
    };
    let mut first = None;
    for py in [true, false] {
        let mut cmd = run.command(py, DIRECTED, "directed-event-model");
        cmd.arg("--ir").arg(ir).arg("--trace-dir").arg(&dir);
        if apply {
            cmd.arg("--apply-storage-plan");
        }
        if expect_failure {
            cmd.arg("--expect-current-failure");
        }
        let output = cmd.output()?;
        assert_eq!(
            output.status.code(),
            Some(code),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut results = vec![output.stdout];
        for file in ["address_ack.csv", "gpio_write.csv", "gpio_read.csv"] {
            let path = dir.join(file);
            results.push(fs::read(&path)?);
            fs::remove_file(path)?;
        }
        if let Some(reference) = &first {
            for (a, b) in results.iter().zip(reference) {
                assert!(
                    a == b,
                    "directed output differs at {} (storage={apply}, diagnostic={expect_failure})",
                    ir.display()
                );
            }
        } else {
            first = Some(results);
        }
    }
    Ok(())
}

pub(super) fn design(run: &Runner, design: &Path) -> Result<()> {
    let name = design
        .file_name()
        .ok_or("missing design name")?
        .to_string_lossy();
    let circuit = design.join(format!("{name}.structural.v"));
    netlist(run, &circuit, &circuit, None)?;
    sampled(run, &design.join("semantic"), name == "i2c_gpio_2bit")?;
    if name == "i2c_gpio_2bit" {
        let ir = design.join("semantic/directed_reference_ir.json");
        let mut muted = load(&ir)?;
        muted["startup"]["gpio_mask_constant"] = 0.into();
        let bad = run.work.join("gpio_mask_zero.json");
        fs::write(&bad, serde_json::to_vec(&muted)?)?;
        for storage in [false, true] {
            for diagnostic in [false, true] {
                directed(run, &ir, storage, diagnostic, true)?;
                directed(run, &bad, storage, diagnostic, false)?;
            }
        }
    }
    Ok(())
}

fn sampled(run: &Runner, dir: &Path, framed: bool) -> Result<()> {
    let mut inputs = Paths::from([
        ("--ir".into(), dir.join("phase40.ir.json")),
        ("--quotient".into(), dir.join("behavioral_quotient.json")),
        ("--direct-table".into(), dir.join("directfsm_table.json")),
    ]);
    let mut outputs = Map::from([("--output".into(), "proof.json".into())]);
    run.check_diagnostic(
        "analyze_phase_local_state_elision.py",
        "inspect-sampled-phase-elision",
        &inputs,
        &outputs,
        Some(0),
        None,
    )?;

    outputs.insert("--report".into(), "sampled.txt".into());
    outputs.insert("--edge-cache".into(), "edges.json".into());
    let counter = |inputs: &Paths, outputs: &Map<_, _>, code, why| {
        run.check_diagnostic(
            "analyze_protocol_counter_ownership.py",
            "inspect-sampled-counter",
            inputs,
            outputs,
            Some(code),
            why,
        )
    };
    let why = (!framed).then_some("FAIL ownership source registers absent");
    counter(&inputs, &outputs, i32::from(why.is_some()), why)?;
    if framed {
        let mut table = load(&inputs["--direct-table"])?;
        for events in table["rows"].as_object_mut().unwrap().values_mut() {
            for rows in events.as_object_mut().unwrap().values_mut() {
                for branch in rows.as_array_mut().unwrap() {
                    let inc = &mut branch["preserved_outcomes"]["P06"];
                    if inc[0] == "OP" && inc[1] == "ADD" {
                        *inc = serde_json::json!(["CONST", 2]);
                    }
                }
            }
        }
        let mut faulty = inputs.clone();
        let path = run.work.join("invalid_counter.json");
        fs::write(&path, serde_json::to_vec(&table)?)?;
        faulty.insert("--direct-table".into(), path);
        let files = counter(&faulty, &outputs, 1, None)?;
        let proof: Value = serde_json::from_slice(&files["--output"])?;
        assert_eq!(proof["result"], "FAIL");
    }
    outputs.remove("--edge-cache");
    let legal = dir.join("legal_product.json");
    inputs.insert("--legal-product".into(), legal.clone());
    let packed = |inputs: &Paths, why: Option<&str>| {
        run.check_diagnostic(
            "analyze_observation_local_packed_bit_specialization.py",
            "inspect-packed-observation",
            inputs,
            &outputs,
            Some(i32::from(why.is_some())),
            why,
        )
    };
    packed(
        &inputs,
        (!framed).then_some(
            "not applicable: no structurally discovered framed polling observation product",
        ),
    )?;
    if framed {
        let mut model = load(&legal)?;
        let path = run.work.join("legacy_product.json");
        inputs.insert("--legal-product".into(), path.clone());
        model.as_object_mut().unwrap().remove("topology");
        for column in ["state_tuple", "edge_tuple"] {
            for name in model[column].as_array_mut().unwrap() {
                if let Some(legacy) = match name.as_str() {
                    Some("data") => Some("sda"),
                    Some("next_data") => Some("next_sda"),
                    Some("shared_counter") => Some("PCOUNT"),
                    _ => None,
                } {
                    *name = legacy.into();
                }
            }
        }
        fs::write(&path, serde_json::to_vec(&model)?)?;
        packed(&inputs, None)?;
        model["edge_tuple"] = serde_json::json!([]);
        fs::write(&path, serde_json::to_vec(&model)?)?;
        packed(
            &inputs,
            Some("not applicable: legal product has no class/event/next_class edge schema"),
        )?;
        model["proof_result"] = "FAIL".into();
        fs::write(&path, serde_json::to_vec(&model)?)?;
        packed(&inputs, Some("FAIL fresh legal product is not PASS"))?;
    }
    Ok(())
}
