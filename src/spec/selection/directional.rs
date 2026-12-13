//! Sampled DATA and OE are separate initialized word banks. A zero bit in
//! DATA's may-mask is sufficient to implement that pad as sink/release.
use super::*;

pub(super) fn interface(r: &Value, inputs: &BTreeSet<u64>) -> Option<(BTreeSet<u64>, Vec<Value>)> {
    let c = &r["functions"]["circuits"];
    let bank = |role: &str| {
        let word = rows(&c["storage"]).find(|s| s["role"] == role)?["word"].as_u64()?;
        r["functions"]["evidence"]["word_transfer"]["invariant"].get(word as usize)
    };
    let oe = bank("pad_enable")?;
    let fixed = oe["ones"].as_u64()?;
    let possible = oe["possible"].as_u64()?;
    if fixed == possible {
        return None;
    }
    let data = bank("pad_data")?["possible"].as_u64()?;
    let outputs = (0..32)
        .filter(|b| possible & (1 << b) != 0)
        .collect::<BTreeSet<_>>();
    let pads = inputs
        .union(&outputs)
        .map(|&bit| {
            let mask = 1 << bit;
            let mode = if possible & mask == 0 {
                "input"
            } else if fixed & mask != 0 {
                "fixed_output"
            } else if data & mask == 0 {
                "open_drain"
            } else {
                "dynamic_data_and_enable"
            };
            json!({"bit":bit,"mode":mode,"sample_physical_pad":inputs.contains(&bit)})
        })
        .collect();
    Some((outputs, pads))
}

pub(super) fn candidate(req: &Value, d: &Value) -> Option<Value> {
    let modes = req["directional_pads"].as_array()?;
    let (pads, input, data, enable): (Vec<String>, _, _, _) = match d["part"].as_str()? {
        "RP2040" | "RP2350A" => (
            (0..d["max_gpio"].as_u64()?)
                .map(|i| format!("GP{i}"))
                .collect(),
            "SIO GPIO_IN (pad IE enabled)",
            "SIO GPIO_OUT_SET/CLR",
            "SIO GPIO_OE_SET/CLR",
        ),
        "STM32G031K8" | "AVR32DA28" => {
            let pins = (0..d["modeled_gpio_port_pins"].as_array()?.len())
                .map(|i| format!("PA{i}"))
                .chain(
                    d["gpio_banks"]
                        .as_object()?
                        .iter()
                        .flat_map(|(bank, bits)| {
                            rows(bits)
                                .filter_map(Value::as_u64)
                                .map(move |i| format!("{bank}{i}"))
                        }),
                )
                .collect();
            if d["part"] == "STM32G031K8" {
                (
                    pins,
                    "GPIOx_IDR",
                    "GPIOx_BSRR",
                    "GPIOx_MODER input/output, OTYPER open-drain for sink-only pads",
                )
            } else {
                (
                    pins,
                    "PORTx.IN (digital input enabled)",
                    "PORTx.OUTSET/OUTCLR",
                    "PORTx.DIRSET/DIRCLR",
                )
            }
        }
        "ATtiny402" => (
            ["PA1", "PA2", "PA3", "PA6", "PA7"]
                .map(String::from)
                .to_vec(),
            "PORTA.IN",
            "PORTA.OUTSET/OUTCLR",
            "PORTA.DIRSET/DIRCLR (PA0 reserved for UPDI)",
        ),
        _ => return None,
    };
    if modes.len() > pads.len() {
        return None;
    }
    let assignment=modes.iter().zip(pads).map(|(v,p)|json!({"bio":v["bit"],"pad":p,"mode":v["mode"],"read":v["sample_physical_pad"]})).collect::<Vec<_>>();
    let banks = assignment
        .iter()
        .filter_map(|v| v["pad"].as_str())
        .map(|p| p.trim_end_matches(|c: char| c.is_ascii_digit()))
        .collect::<BTreeSet<_>>()
        .len();
    Some(
        json!({"method":"CPU sampled GPIO with independent direction and physical readback","design_candidate":true,"conditional":false,
        "execution":"CPU_DATAPATH","pin_assignment":assignment,"input_register":input,"output_register":data,"direction_register":enable,
        "cpu_role":"Take one pad snapshot per bank and evaluate the complete sampled state transfer; release outgoing drivers, preload DATA, then enable new drivers. Preserve other pads with owned masks.",
        "reason":"GPIO resources identified. Service deadline, memory for the worker and startup remain unverified.",
        "conditions":"Select digital GPIO and enable input buffers. External pull-ups for sink/release; keep their DATA latch zero. Push-pull peers must release before drive. Validate synchronizer latency, rise time and skew across writes and banks.",
        "gpio_banks_used":banks,"budget":{"snapshot_bank_reads":banks,"upper_sample_cycles":null,"operations":req["operations"],"source_period":req["timebase"]},
        "sample_ceiling_hz":null,"source":d["source"]}),
    )
}
