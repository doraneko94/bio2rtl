//! Test the reset-to-instruction handoff directly on the sequential RTL cone.
use super::*;
use std::collections::BTreeSet;
pub(super) fn prove(cpu: &Path, out: &Path, solver: &Path, proof: &Proof) -> Result<Value> {
    let dir = out.join("reset-entry");
    fs::create_dir_all(&dir)?;
    let mut net = read(&cpu.join("scalar.json"))?;
    let module = &mut net["modules"]["control"];
    let sampled = module["ports"].get("parked_dead").is_some();
    let cube = proof
        .cutpoints
        .get(&0)
        .ok_or("missing first instruction invariant")?;
    let cells = module["cells"].as_object().ok_or("missing CPU cells")?;
    let actual: BTreeSet<_> = cells
        .values()
        .filter(|c| c["type"] == "$_DFF_P_")
        .map(|c| c["connections"]["Q"][0].as_u64().ok_or("invalid Q"))
        .collect::<std::result::Result<_, _>>()?;
    if actual.len() != cube.len()
        || cube.len() != proof.cutpoint_q_order.len()
        || actual != proof.cutpoint_q_order.iter().copied().collect()
    {
        return Err("CPU flop inventory differs from cutpoint".into());
    }
    // The no-store invariant is checked at each advancing microcycle. For a
    // stopped CPU it extends across arbitrarily many ACLKs only when the
    // signals sampled by the bank cannot change on combinational inputs.
    for (port, width) in [("valid", 1), ("wstrb", 4)] {
        let pins = module["ports"][port]["bits"]
            .as_array()
            .ok_or("missing CPU store pins")?;
        if pins.len() != width
            || !pins
                .iter()
                .all(|p| p.as_u64().is_some_and(|q| actual.contains(&q)))
        {
            return Err("CPU store outputs are not all positive-edge storage".into());
        }
    }
    let mut bits = Vec::new();
    let mut digits = Vec::new();
    for (&q, &bit) in proof.cutpoint_q_order.iter().zip(cube) {
        match bit {
            0 | 1 => {
                bits.push(q);
                digits.push(if bit == 0 { '0' } else { '1' });
            }
            2 => (),
            _ => return Err("invalid cutpoint bit".into()),
        }
    }
    if bits.is_empty() {
        return Err("empty entry cube".into());
    }
    let width = bits.len();
    module["ports"]["entry_bits"] = json!({"direction":"output","bits":bits});
    let q = module["netnames"]["memory_data"]["bits"]
        .as_array()
        .filter(|bits| bits.len() == 32)
        .ok_or("missing registered instruction RAM output")?;
    module["ports"]["last_ram_word"] = json!({"direction":"output","bits":q});
    let bank = fs::read(cpu.join("imem.bin"))?;
    let (words, tail) = bank.as_chunks::<4>();
    if !tail.is_empty() || !matches!(words.len(), 960 | 1024) {
        return Err("unknown verified RAM extent".into());
    }
    let values: BTreeSet<_> = words.iter().copied().map(u32::from_le_bytes).collect();
    let member = values
        .iter()
        .map(|w| format!("(ram_word==32'h{w:08x})"))
        .collect::<Vec<_>>()
        .join(" || ");
    fs::write(dir.join("entry.json"), serde_json::to_vec(&net)?)?;
    let value: String = digits.into_iter().rev().collect();
    fs::write(
        dir.join("entry.v"),
        format!(
            "{}
`define ENTRY_WIDTH {width}\n`define ENTRY_VALUE {width}'b{value}\n`define IMAGE_MEMBER ({member})\n{}",
            if sampled { "`define SAMPLED" } else { "" },
            include_str!("reset.v")
        ),
    )?;
    let mut script = String::from(
        "read_json entry.json\nread_verilog entry.v\nhierarchy -check -top reset_entry\nproc\nflatten\nopt\ncheck -assert\n",
    );
    for (premise, signal, required) in [
        ("-set-at 2 idle 1", "joined", true),
        ("", "prefix_ok", true),
        ("-set-at 2 drained 1", "joined", false),
        ("", "joined", false),
    ] {
        let flag = if required { "-verify" } else { "" };
        writeln!(
            script,
            "sat -seq 12 -set rst 0 -set-at 1 rst 1 {premise} -prove-skip 11 -prove {signal} 1 -show prefix_ok,joined {flag}"
        )?;
    }
    // The separate APB contract can deliver consecutive effective reset edges.
    // Check what the edge count alone buys, retaining arbitrary prior RAM data
    // and pending responses and the original first-instruction invariant.
    script.push_str("sat -seq 13 -set rst 0 -set-at 1 rst 1 -set-at 2 rst 1 -prove-skip 12 -prove joined 1 -show prefix_ok,joined\n");
    script.push_str("sat -seq 1 -prove image_response 0 -falsify -show image_response\n");
    script.push_str("sat -seq 12 -set rst 0 -set-at 1 rst 1 -set-at 1 image_response 1 -prove-skip 11 -prove joined 1 -show prefix_ok,joined\n");
    if sampled {
        // The CPU and the instruction RAM must both see these reset edges.
        // Demonstrate the entry premise is satisfiable, then check its origin.
        script.push_str(
            "sat -seq 2 -set rst 1 -set-at 2 idle 1 -prove-skip 1 -prove idle 0 -falsify\n",
        );
        script.push_str(
            "sat -seq 4 -set rst 1 -prove-skip 3 -prove idle 1 -dump_json retained-response.json\n",
        );
        script.push_str(
            "sat -seq 4 -set rst 1 -set-at 3 dut.halt 0 -prove-skip 3 -prove idle 1 -verify\n",
        );
    }
    fs::write(dir.join("entry.ys"), script)?;
    let log = fs::File::create(dir.join("proof.log"))?;
    if !Command::new(solver)
        .current_dir(&dir)
        .args(["-Q", "-s", "entry.ys"])
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?
        .success()
    {
        return Err("reset/first-instruction proof failed".into());
    }
    let output = fs::read_to_string(dir.join("proof.log"))?;
    let results: Vec<_> = output
        .lines()
        .filter_map(|s| match s {
            "SAT proof finished - no model found: SUCCESS!" => Some("PASS"),
            "SAT proof finished - model found: FAIL!" => Some("FAIL"),
            _ => None,
        })
        .collect();
    if results.len() != (if sampled { 10 } else { 7 })
        || (sampled && (results[7] != "FAIL" || results[9] != "PASS"))
        || results[..2] != ["PASS", "PASS"]
        || results[5] != "FAIL"
    {
        return Err("missing reset SAT verdict".into());
    }
    let mut result = json!({"fixed_flop_bits":width,"model_steps":12,"no_store_extends_over_frozen_core":"PASS: valid and every write strobe are positive-edge CPU flip-flop outputs. A state reached within the proved store-free execution remains store-free while its CPU clock is frozen, through the first resuming edge (pre-edge RAM observation). Further advancing execution on a replaced image needs separate proof.","idle_response_to_entry_cube":results[0],
        "arbitrary_response_reaches_first_pc_with_clean_prefix":results[1],
        "pending_clear_dead_arbitrary_to_entry_cube":results[2],"arbitrary_response_to_entry_cube":results[3],
        "two_reset_edges_arbitrary_response_to_entry_cube":results[4],
        "readback_word_at_reset":{"distinct_loaded_words":values.len(),"eligible_values_nonempty":true,"to_entry_cube":results[6],"scope":"At the effective reset the registered RAM output has a value from the checked image. A completed read and no subsequent writes establish this for a full bank. The short bank also needs the last enabled read to be in its loaded prefix. No host-to-reset no-write or read-address restriction is assumed in the whole-system verdict."},
        "scope":"Initial CPU flops, RAM output and response bits free before a clocked reset; advancing common clock and retained ROM. Checks PC zero and exactly one stack initialization before first instruction, no trap, store, external request or FIFO/event strobe on this prefix. Fixed Q bits are compared to the independently closed invariant. A cube mismatch is not a whole-circuit pin counterexample."});
    if sampled {
        result["effective_reset"] = json!({"idle_premise_satisfiable":true,
            "three_consecutive_effective_resets_to_idle":results[8],
            "three_with_last_hold_clear_to_idle":results[9],
            "scope":"Three consecutive common CPU and RAM clock edges with reset asserted, last pre-edge halt low. Idle after the third edge supplies the reset-to-PC-zero proof premise. Host configuration and unused-core isolation are separate."});
    }
    Ok(result)
}
