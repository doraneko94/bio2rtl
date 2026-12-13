//! Account for transfers in the generated service loop. CPU-backed cuts run
//! in word topological order and synchronously return before the next call.
use super::*;

pub(super) fn characterize(config: &Value) -> Option<Value> {
    let rows = config["assignments"].as_array()?;
    if !rows.first()?["cpu_calls_per_sample"].is_number() {
        return None;
    }
    let mut exchanges = rows
        .iter()
        .filter(|r| r["root"].is_u64())
        .collect::<Vec<_>>();
    exchanges.sort_by_key(|r| r["root"].as_u64());
    let mut fifo = 0;
    let mut mmio = 0;
    let mut steps = vec![];
    for row in exchanges {
        let bytes = |k: &str| 4 * row[k].as_u64().unwrap_or(0);
        let tx = bytes("tx_words");
        let rx = bytes("rx_words");
        let wr = bytes("mmio_writes");
        let rd = bytes("mmio_reads");
        fifo += tx + rx;
        mmio += wr + rd;
        steps.push(json!({"root":row["root"],"peripheral":row["peripheral"],"cpu_to_peripheral_bytes":tx+wr,
            "peripheral_to_cpu_bytes":rx+rd,"worker_cycles_without_stalls":row["pio_cycles_without_fifo_stalls"],
            "completion":"Synchronous return before dependent CPU nets and subsequent exchanges"}));
    }
    let paths = &config["timing"];
    let update = paths
        .get("compiled_residual")
        .or_else(|| paths.get("compiled_update"));
    Some(
        json!({"function":"PWM wrap polling, SIO snapshot, previous result publication, current sample update",
        "path":["PWM flag observed and acknowledged","read GPIO inputs","publish previously computed output","CPU and ordered cut exchanges","ready for next wrap"],
        "result_latency_sample_intervals":1,"peripheral_calls":steps,"fifo_payload_bytes_per_update":fifo,
        "interp_mmio_payload_bytes_per_update":mmio,"interprocessor_or_accelerator_payload_bytes":mmio+fifo,
        "accounting":"Payload excludes FIFO status polls, PWM flags, SIO pin access and instruction/data traffic.",
        "cpu_word_operations":rows[0]["word_operations"],"compiled_update_instructions":update.and_then(|u|u.get("static_disassembled_instructions")),
        "isolated_zero_wait_update_cycles":update.and_then(|u|u.get("zero_wait_update_cycles")),
        "complete_service_wcet_cycles":null,"guaranteed_sampling_hz":null,"guaranteed_pad_latency_ns":null,
        "unbounded":["PWM poll detection, IRQ latency and raw flag coalescing","SDK placement and flash/cache or SRAM/bus arbitration","SIO publication and external synchronization/aperture"],
        "fifo_backpressure_unbounded":fifo>0,"source":"https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=16"}),
    )
}
/// Compare only implementations of the same complete initialized sample update,
/// separately per physical device. This axis measures transport, not speed.
pub(super) fn transport_ranking(configs: &[Value]) -> Vec<Value> {
    let mut groups = BTreeMap::<String, Vec<(u64, usize)>>::new();
    for (i, c) in configs.iter().enumerate() {
        if let Some(bytes) =
            c["service_path"]["interprocessor_or_accelerator_payload_bytes"].as_u64()
        {
            groups
                .entry(c["devices"].to_string())
                .or_default()
                .push((bytes, i));
        }
    }
    groups.into_values().filter_map(|mut group|{
        group.sort_unstable();
        let (min,i)=*group.first()?;
        Some(json!({"axis":"Least CPU-to-accelerator traffic per complete logical update","devices":configs[i]["devices"],
            "bytes":min,"configurations":group.iter().take_while(|(n,_)|*n==min).map(|(_,i)|i).collect::<Vec<_>>(),
            "alternatives_compared":group.len(),"guaranteed_fastest":null}))
    }).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_bidirectional_payload_once_and_keeps_unbounded_latency() {
        let c = json!({"assignments":[{"cpu_calls_per_sample":1},{"root":19,"tx_words":1,"rx_words":1},{"root":7,"mmio_reads":1,"mmio_writes":2}]});
        let r = characterize(&c).unwrap();
        assert_eq!(r["interprocessor_or_accelerator_payload_bytes"], 20);
        assert_eq!(r["peripheral_calls"][0]["root"], 7);
        assert!(r["guaranteed_sampling_hz"].is_null());
    }
}
