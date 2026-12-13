//! A common set of legal old words makes word-level sharing visible to Yosys.
//! Prove the cut including its GPIO mask before using it in the sequential miter.
use super::*;

pub(super) fn prove(
    a: &Args,
    sampled: &Value,
    plan: &Value,
    dag: &str,
    solver: &Path,
) -> Result<()> {
    let pc = sampled["sample_pc"].as_u64().ok_or("missing snap PC")?;
    let transfer = fs::read_to_string(a.published.join("gpio_transfers/transfers.v"))?
        .replace("module sample_", "module ref_sample_");
    let mut model = String::from(
        "module contract_step(input [639:0] old_and_input,output [607:0] next_state);\n",
    );
    let retained: BTreeSet<u8> = plan["roots"]
        .as_object()
        .ok_or("missing roots")?
        .keys()
        .map(|k| k.parse())
        .collect::<std::result::Result<_, _>>()?;
    let live: BTreeSet<u8> = serde_json::from_value(sampled["live"].clone())?;
    if !retained.is_subset(&live) {
        return Err("unobserved shared state word".into());
    }
    let mut legal = Vec::new();
    let mut pins = vec![".gpio_sample(old_and_input[608+:32])".to_string()];
    let mut checks = Vec::new();
    let mask = sampled["shared"]["input_mask"]
        .as_u64()
        .ok_or("missing input mask")?;
    for i in 0..19usize {
        let range: [u32; 2] = serde_json::from_value(sampled["shared"]["word_bounds"][i].clone())?;
        let seed: u32 = serde_json::from_value(sampled["seed"][i].clone())?;
        if range[0] & !range[1] != 0 || (seed & !(range[0] ^ range[1])) != range[0] {
            return Err("boot seed outside word proof domain".into());
        }
        let bit = i * 32;
        let retained = plan["roots"].get(i.to_string()).is_some();
        let prev = if retained {
            format!("old_and_input[{bit}+:32]")
        } else {
            format!("32'd{}", sampled["seed"][i].as_u64().ok_or("missing seed")?)
        };
        let word = format!(
            "((raw[{bit}+:32] & 32'h{:08x}) | 32'h{:08x})",
            range[1] ^ range[0],
            range[0]
        );
        legal.push(word);
        if i != 0 {
            let port = port(i as u8);
            pins.extend([
                format!(".{port}({prev})"),
                format!(".next_{port}(next_state[{bit}+:32])"),
            ]);
        } else {
            model.push_str("assign next_state[0+:32]=0;\n");
        }
        if retained {
            checks.push(format!("lhs[{bit}+:32]==rhs[{bit}+:32]"));
            checks.push(format!(
                "(rhs[{bit}+:32] & 32'h{:08x})==32'h{:08x}",
                !(range[0] ^ range[1]),
                range[0]
            ));
        } else if live.contains(&(i as u8)) {
            checks.push(format!("rhs[{bit}+:32]=={prev}"));
        }
    }
    writeln!(
        model,
        "ref_sample_{pc:x} reference({}); endmodule",
        pins.join(",")
    )?;
    legal.reverse();
    let words = legal.join(",");
    // The hardware sees a masked synchronizer. The decoded reference may see
    // any of the discarded raw input bits; prove they cannot affect the result.
    let miter = format!(
        "{transfer}\n{dag}\n{model}\nmodule word_contract(input [639:0] raw,output ok); wire [607:0] lhs,rhs; wire [607:0] old={{{words}}}; bio_cut_step dut({{raw[608+:32] & 32'h{mask:08x},old}},lhs); contract_step ref_impl({{raw[608+:32],old}},rhs); assign ok=({}); endmodule",
        checks.join(") && (")
    );
    let candidates: Vec<word_boundary::Cut> =
        serde_json::from_value(sampled["shared"]["boundaries"].clone())?;
    let partitioned = if candidates.len() >= 4 {
        if candidates
            .windows(2)
            .any(|w| w[0].0 >= w[1].0 || w[0].1 >= w[1].1)
        {
            return Err("non-topological word boundary".into());
        }
        let signature = format!("module ref_sample_{pc:x}(");
        let start = transfer
            .find(&signature)
            .ok_or("missing decoded transfer")?;
        let stop = transfer[start..]
            .find("endmodule")
            .ok_or("truncated transfer")?
            + start
            + "endmodule".len();
        let decoded = &transfer[start..stop];
        let width = candidates.len() * 32 - 1;
        let reference = model
            .replacen(
                ");",
                &format!(",input [{width}:0] cuts,output [{width}:0] obs);"),
                1,
            )
            .replace(
                " reference(",
                " reference(.cut_inputs(cuts),.cut_outputs(obs),",
            );
        miter
            .clone()
            .replacen(
                &transfer,
                &word_boundary::instrument(decoded, &candidates, false)?,
                1,
            )
            .replacen(dag, &word_boundary::instrument(dag, &candidates, true)?, 1)
            .replacen(&model, &reference, 1)
            .replace(
                "raw,output ok);",
                &format!("raw,input [{width}:0] cuts,output ok); wire [{width}:0] left,right;"),
            )
            .replace(",lhs);", ",lhs,cuts,left);")
            .replace(",rhs);", ",rhs,cuts,right);")
            .replace("assign ok=(", "assign ok=(left==right) && (")
    } else {
        miter.clone()
    };
    // The same sampled control split can discharge the original uncut
    // word contract. Selectors are heuristics; every assignment is proved.
    if a.output.join(format!("segment_{pc}_cases.json")).is_file() {
        let rules: Rules =
            serde_json::from_slice(&fs::read(a.cpu.join("rules/retirement_words.json"))?)?;
        let bits = input_cases::signals(&rules.sites);
        if !bits.is_empty() {
            fs::write(a.output.join("word_contract.v"), &miter)?;
            return input_cases::prove(&a.output, solver, "word_contract", &bits, 0);
        }
    }
    fs::write(a.output.join("word_contract.v"), &partitioned)?;
    // Keep the long arithmetic cones as bit-vector terms. An UNSAT result
    // discharges all boundary equalities and the transition in one query.
    if candidates.len() >= 4
        && let Some(z3) = word_boundary::solver(solver)
    {
        for (label, design) in [("cuts", &partitioned), ("uncut", &miter)] {
            fs::write(a.output.join("word_contract.v"), design)?;
            let query = format!("word_{label}.smt2");
            let export = format!(
                "read_verilog word_contract.v; hierarchy -check -top word_contract; proc; flatten; opt; check -assert; write_smt2 {query}"
            );
            if !Command::new(solver)
                .current_dir(&a.output)
                .args(["-q", "-p", &export])
                .status()?
                .success()
            {
                return Err("cannot export word transition".into());
            }
            let status =
                word_boundary::query(&z3, &a.output, &format!("word_{label}"), "word_contract")?;
            if status == "unsat" {
                return Ok(());
            }
            if label == "uncut" && status == "sat" {
                return Err("counterexample to the unpartitioned decoded word transition".into());
            }
        }
        fs::write(a.output.join("word_contract.v"), partitioned)?;
    }
    fs::write(
        a.output.join("word_contract.ys"),
        "read_verilog word_contract.v\nhierarchy -check -top word_contract\nproc\nflatten\nopt\ntechmap\nopt -full\ncheck -assert\nsat -timeout 90 -prove ok 1 -verify\n",
    )?;
    let log = fs::File::create(a.output.join("word_contract.log"))?;
    if !Command::new(solver)
        .current_dir(&a.output)
        .args(["-Q", "-s", "word_contract.ys"])
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?
        .success()
    {
        return Err(
            "shared cut differs from decoded transition or word SAT budget exhausted".into(),
        );
    }
    Ok(())
}
