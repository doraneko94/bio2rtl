//! Compare a mapped event sequence with an independent waveform specification.
//! The reference is constructed only after the portable design has been written.
use super::*;
use std::{fmt::Write, process::Command};
#[derive(serde::Deserialize)]
struct Sequence {
    input_gpio: u32,
    observed_gpio_mask: u32,
    driven_gpio_mask: u32,
    initial_value: u32,
    rising_values: Vec<u32>,
    repeat_from: usize,
}

pub(super) fn verify(root: &Path, spec: &Path, solver: &Path, io: &[Value]) -> Result<Value> {
    let reference: Sequence = serde_json::from_slice(&fs::read(spec)?)?;
    let bit = reference.input_gpio;
    if bit >= 32
        || reference.rising_values.is_empty()
        || reference.repeat_from >= reference.rising_values.len()
        || reference.driven_gpio_mask & !reference.observed_gpio_mask != 0
    {
        return Err("invalid independent rising-edge sequence".into());
    }
    let mut pins = 0u32;
    let mut outputs = 0u32;
    let mut clock = None;
    for pin in io {
        let gpio = pin["bio_gpio"]
            .as_u64()
            .filter(|n| *n < 32)
            .ok_or("invalid GPIO")? as u32;
        pins |= 1 << gpio;
        if pin["clock_source"] == true {
            clock = Some(gpio);
        }
        if pin["electrical_kind"] == "push_pull_output" {
            outputs |= 1 << gpio;
        }
    }
    if clock != Some(bit)
        || reference.observed_gpio_mask & pins != pins
        || outputs == 0
        || reference.driven_gpio_mask != outputs
    {
        return Err(
            "event contract must cover the clock, all configured pins and all driven bits".into(),
        );
    }
    let count = reference.rising_values.len();
    let width = (usize::BITS - (count - 1).leading_zeros()).max(1);
    let mut cases = String::new();
    for (step, value) in reference.rising_values.iter().enumerate() {
        let next = if step + 1 == count {
            reference.repeat_from
        } else {
            step + 1
        };
        writeln!(
            cases,
            "{width}'d{step}: begin pos <= {width}'d{next}; expected <= 32'h{value:08x}; end"
        )?;
    }
    let harness = format!(
        "module compare(input wire reset, input wire [31:0] gpio, output wire bad);\nwire [31:0] data, oe;\nbio2rtl_generated dut(.reset(reset),.gpio_in(gpio),.gpio_out(data),.gpio_oe(oe));\nreg [{}:0] pos; reg [31:0] expected;\nalways @(posedge gpio[{bit}] or posedge reset)\n if(reset) begin pos<=0; expected<=32'h{:08x}; end else case(pos)\n{cases}endcase\nassign bad = ((oe & 32'h{:08x}) != 32'h{:08x}) || (((data ^ expected) & 32'h{:08x}) != 0);\nendmodule\n",
        width - 1,
        reference.initial_value,
        reference.observed_gpio_mask,
        reference.driven_gpio_mask,
        reference.driven_gpio_mask
    );
    fs::write(root.join("compare.sv"), harness)?;
    fs::write(
        root.join("prove.ys"),
        "read_verilog -sv core.sv compare.sv\nprep -flatten -top compare\nclk2fflogic\nmemory_map\nopt_clean\nsat -verify -tempinduct -seq 3 -maxsteps 32 -set-at 1 reset 1 -prove bad 0\n",
    )?;
    let log = fs::File::create(root.join("formal.log"))?;
    let mut result = json!({"status":"ERROR","solver":solver,"command":["-Q","-s","prove.ys"],"contract_sha256":crate::file_hash::sha256(spec)?,"core_sha256":crate::file_hash::sha256(&root.join("core.sv"))?,"scope":"Digital induction after asserted reset; arbitrary GPIO steps including idle, edges and repeated reset. Compares OE on observed pins and data on every driven pin.","log":"formal.log"});
    result["version"] = version(solver, "-V");
    match Command::new(solver)
        .args(["-Q", "-s", "prove.ys"])
        .current_dir(root)
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()
    {
        Ok(status) => {
            let output = fs::read_to_string(root.join("formal.log"))?;
            result["solver_exit"] = json!(status.code());
            result["status"] = json!(if status.success()
                && output.contains("Induction step proven: SUCCESS!")
            {
                "PASS"
            } else if output.contains("Reached maximum number") {
                "UNKNOWN"
            } else if output.contains("proof did fail") || output.contains("model found: FAIL") {
                "FAIL"
            } else {
                "ERROR"
            });
        }
        Err(error) => result["error"] = json!(error.to_string()),
    }
    Ok(result)
}
