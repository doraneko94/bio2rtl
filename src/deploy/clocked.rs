//! Portable cores backed by a projected, closed official half-clock machine.
use super::*;
use crate::{file_hash::sha256, physical::Circuit, project::Project};
use std::{collections::BTreeSet, process::Command};

/// The product checker observes every retained storage bit at its recurrence boundary.
/// Re-read the actual portable file and require exactly those bits to be its state.
fn check_state(module: &Value, circuit: &Circuit) -> Result<()> {
    let bit = |bits: &Value| -> Result<u64> {
        let [v] = list(bits)?.as_slice() else {
            return Err("expected scalar storage".into());
        };
        v.as_u64()
            .ok_or_else(|| "expected a driven state net".into())
    };
    let expected: BTreeSet<_> = circuit
        .cells
        .iter()
        .filter(|c| c.kind == "DFFR")
        .map(|c| bit(&module["netnames"][&c.ports["Q"]]["bits"]))
        .collect::<Result<_>>()?;
    let mut actual = BTreeSet::new();
    for cell in module["cells"]
        .as_object()
        .ok_or("missing synthesized cells")?
        .values()
    {
        match text(&cell["type"])? {
            "$adff" => {
                actual.insert(bit(&cell["connections"]["Q"])?);
            }
            "$and" | "$or" | "$xor" | "$xnor" | "$not" | "$mux" => (),
            kind => return Err(format!("unsupported portable clocked cell {kind}").into()),
        }
    }
    if actual != expected
        || actual.len() != circuit.cells.iter().filter(|c| c.kind == "DFFR").count()
    {
        return Err(
            "portable state differs from the official product checker's observation".into(),
        );
    }
    Ok(())
}

pub(super) fn deploy(
    a: &Args,
    cfg: &Project,
    dis: &Path,
    config: &Path,
    out: &Path,
    provenance: &Value,
) -> Result<String> {
    if a.timing_evidence.is_some()
        || !a.board.is_empty()
        || a.verify_events.is_some()
        || a.requirements.is_some()
        || a.device_db.is_some()
        || a.max_pins.is_some()
        || !a.hardware_record.is_empty()
    {
        return Err("UNSUPPORTED: checkpoint-based deployment exports a portable core; snapped proofs, board wrappers and product qualification require separate contracts".into());
    }
    let build = out.join("tr1um");
    timed::build_clocked(dis, config, &build)?;
    let mut report = read(&build.join("clocked_pad_proof.json"))?;
    let mapped = build.join(format!("{}.structural.v", cfg.name));
    let fw = build.join("bio_program.bin");
    if report["status"] != "PASS"
        || report["verilog_sha256"] != sha256(&mapped)?
        || report["firmware_sha256"] != sha256(&fw)?
    {
        return Err("Official proof differs from emitted design".into());
    }
    let circuit: Circuit =
        serde_json::from_slice(&fs::read(build.join("physical_dhir_v18_stage7.json"))?)?;
    // Delay cells in asynchronous event detectors cannot be lowered to ideal wires.
    if circuit.cells.iter().any(|c| c.kind == "DEL4") {
        return Err("UNSUPPORTED: clocked FPGA export cannot implement a delay cell".into());
    }
    let periodic = cfg.timing.autonomous_pwm.is_some();
    let proof_dir = if periodic {
        "clocked_verification"
    } else {
        "cycle_verification"
    };
    let work = out.join("portable_verification");
    fs::create_dir(&work)?;
    let replay_inputs: &[&str] = if periodic {
        &["tr1um.sv", "timed_check.sv", "reference.hex"]
    } else {
        &[
            "cells.sv",
            "cycle_check.sv",
            "cycle_netlist.cpp",
            "half_clock.txt",
        ]
    };
    for file in replay_inputs {
        fs::copy(build.join(proof_dir).join(file), work.join(file))?;
    }
    fs::copy(mapped, work.join("mapped.v"))?;
    let library = if periodic { "tr1um.sv" } else { "cells.sv" };
    fs::write(
        work.join("portable.ys"),
        format!(
            "read_verilog {library} mapped.v\nhierarchy -check -top {top}\nproc\nflatten\nopt_clean\ncheck -assert\nwrite_verilog -noattr portable.sv\ndesign -reset\nread_verilog -sv portable.sv\nhierarchy -check -top {top}\nproc\nopt_clean\ncheck -assert\nwrite_json portable.json\n",
            top = cfg.name
        ),
    )?;
    let yosys = Command::new(&a.formal_yosys)
        .current_dir(&work)
        .args(["-Q", "-s", "portable.ys"])
        .output()?;
    fs::write(
        work.join("synthesis.log"),
        [yosys.stdout, yosys.stderr].concat(),
    )?;
    if !yosys.status.success() {
        return Err(format!(
            "portable export failed; see {}/synthesis.log",
            work.display()
        )
        .into());
    }
    let synthesized = read(&work.join("portable.json"))?;
    check_state(&synthesized["modules"][&cfg.name], &circuit)?;
    let sv = work.join("portable.sv");
    if periodic {
        crate::timing::periodic::replay(&work, &sv)?;
    } else {
        let classes = report["observable_half_clock_classes"]
            .as_u64()
            .ok_or("missing official half-clock classes")? as usize;
        let (states, edges) =
            crate::timing::cycle::replay(&work, &sv, cfg.timing.cycle_gpio.is_some(), classes)?;
        report["portable_product"] =
            json!({"states":states,"transitions":edges,"reference_classes":classes});
    }
    let hash = sha256(&sv)?;
    fs::copy(sv, out.join("core.sv"))?;
    fs::copy(fw, out.join("program.bin"))?;
    report["portable_rtl"] = json!({"path":"core.sv","module":cfg.name,"clock":cfg.clock_source,"sha256":hash,
        "proof":"All retained storage observed; serialized portable RTL replayed against the independently derived official half-clock relation."});
    report["config_sha256"] = json!(sha256(config)?);
    report["settings"] = provenance.clone();
    report["hardware"] = json!("NOT_TESTED");
    write_json(&out.join("report.json"), &report)?;
    Ok(format!("{}\n", out.join("report.json").display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_requires_observation_of_every_portable_storage_bit() {
        let circuit: Circuit = serde_json::from_value(json!({
            "version":"bio2rtl-physical-dhir-v1", "module":"core", "ports":[],
            "cells":[{"name":"f0","type":"DFFR","ports":{"Q":"q"}}]
        }))
        .unwrap();
        let reference = json!({"netnames":{"q":{"bits":[4]}},"cells":{
            "ff":{"type":"$adff","connections":{"Q":[4]}}
        }});
        assert!(check_state(&reference, &circuit).is_ok());
        let mut extra = reference.clone();
        extra["cells"]["extra"] = json!({"type":"$adff","connections":{"Q":[6]}});
        assert!(check_state(&extra, &circuit).is_err());
        for altered in [json!([]), json!([7]), json!([4, 5])] {
            let mut candidate = reference.clone();
            candidate["netnames"]["q"]["bits"] = altered;
            assert!(check_state(&candidate, &circuit).is_err());
        }
        let mut latch = reference;
        latch["cells"]["ff"]["type"] = json!("$dlatch");
        assert!(check_state(&latch, &circuit).is_err());
    }
}
