//! Compiler-free estimate of a deliberately simple scheduled implementation.
//! Units are target instructions, narrowed byte lanes on AVR and 32-bit words
//! on Thumb. SRAM temporaries preserve sharing and simultaneous state updates.
use super::*;
use crate::word_updates::gpio::cuts::{Circuits, Net};

struct Machine {
    bits: usize,
    hz: u64,
    alu: usize,
    read: usize,
    write: usize,
    branch: usize,
    max_counts: usize,
    max_div: usize,
    backend: &'static str,
}
impl Machine {
    fn for_device(d: &Value) -> Option<Self> {
        use cpu_paths::Cost;
        let port = &d["sample_port"];
        let (cost, hz, backend) =
            match (d["resource"]["cpu_core"].as_str(), port["backend"].as_str()) {
                (Some("cortex-m0plus"), _) => {
                    (Cost::M0, d["resource"]["pll_clock_hz"].as_u64()?, "rp_pwm")
                }
                (Some("cortex-m33"), _) => {
                    (Cost::M33, d["resource"]["pll_clock_hz"].as_u64()?, "rp_pwm")
                }
                (_, Some("stm32_tim3")) => (Cost::Stm32, port["clock_hz"].as_u64()?, "stm32_tim3"),
                (_, Some("avr_tca")) => {
                    let cycles = super::port_service::avr_weight;
                    return Some(Self {
                        bits: 8,
                        hz: port["clock_hz"].as_u64()?,
                        alu: cycles("adc").ok()?,
                        read: cycles("lds").ok()?,
                        write: cycles("sts").ok()?,
                        branch: cycles("rjmp").ok()?,
                        max_counts: port["period_counts_max"].as_u64()? as usize,
                        max_div: 1,
                        backend: "avr_tca",
                    });
                }
                _ => return None,
            };
        let issue = |op, conditional| cost.clocks(op, "", conditional, true).ok();
        Some(Self {
            bits: 32,
            hz,
            alu: issue("adds", false)?,
            read: issue("ldr", false)?,
            write: issue("str", false)?,
            branch: issue("b", true)?,
            max_counts: if backend == "rp_pwm" {
                d["resource"]["sample_pwm"]["period_counts_max"].as_u64()?
            } else {
                port["period_counts_max"].as_u64()?
            } as usize,
            max_div: if backend == "rp_pwm" {
                d["resource"]["sample_pwm"]["integer_div_max"].as_u64()? as usize
            } else {
                1
            },
            backend,
        })
    }
    fn lanes(&self, width: u32) -> usize {
        (width as usize).max(1).div_ceil(self.bits)
    }
    // Budget an address load for each Thumb access. AVR LDS/STS encode the address.
    fn memory(&self, loads: usize, stores: usize) -> usize {
        loads * self.read
            + stores * self.write
            + if self.bits == 32 {
                (loads + stores) * self.read
            } else {
                0
            }
    }
    fn shift(&self, lanes: usize, count: usize, dynamic: bool) -> usize {
        if self.bits == 32 {
            self.alu * (1 + usize::from(dynamic))
        } else {
            count * (lanes * self.alu + if dynamic { self.alu + self.branch } else { 0 })
                + usize::from(dynamic) * (2 * self.alu + self.branch)
        }
    }
    fn operation(&self, n: &Net, shift: Option<u32>) -> Option<usize> {
        let out = self.lanes(32 - (n.variable_mask | n.fixed_ones).leading_zeros());
        let width = n.operand_widths.iter().copied().max().unwrap_or(1);
        let lanes = self.lanes(width).max(out);
        let alu = self.alu;
        Some(match n.op {
            "literal" | "previous" | "sample" => 0,
            "add" | "sub" | "and" | "or" | "xor" => lanes * alu,
            "eq" | "ne" | "ltu" | "lts" => (lanes + 2) * alu + self.branch,
            "select" => (self.lanes(n.operand_widths[0]) + out) * alu + self.branch,
            "both" | "either" => (2 * lanes + 3) * alu + 2 * self.branch,
            "shl" | "shr" | "sar" => {
                self.shift(lanes, (shift.unwrap_or(31) & 31) as usize, shift.is_none())
            }
            _ => return None,
        })
    }
}

/// In the word kernel, IDs are evaluated in dependency order. Results feeding
/// a state write survive until the simultaneous commit. Source values live in
/// the input snapshot, literal pool and old state bank accounted for separately.
fn live_workspace(c: &Circuits) -> Option<usize> {
    let ids = c.needed(&BTreeMap::new());
    let temporary = |n: usize| !matches!(c.nets[&n].op, "previous" | "sample" | "literal");
    let mut uses = BTreeMap::<usize, usize>::new();
    for &id in &ids {
        for &input in &c.nets[&id].inputs {
            if input >= id {
                return None;
            }
            *uses.entry(input).or_default() += 1;
        }
    }
    for s in &c.storage {
        *uses.entry(s.d).or_default() += 1;
    }
    let (mut live, mut peak) = (0, 0);
    for id in ids {
        if temporary(id) {
            live += 1;
            peak = peak.max(live);
        }
        for &input in &c.nets[&id].inputs {
            let count = uses.get_mut(&input)?;
            *count -= 1;
            if *count == 0 && temporary(input) {
                live -= 1;
            }
        }
    }
    Some(4 * peak)
}

pub(super) fn byte_service(d: &Value) -> Value {
    let Some(m) = Machine::for_device(d) else {
        return Value::Null;
    };
    // Cost one illustrative branch through a byte handler. Entry, preemption,
    // hardware delays and START/STOP IRQs are outside this budget.
    let body = m.memory(4, 3) + 8 * m.alu + 3 * m.branch;
    json!({"clock_hz":m.hz,"body_cycles":body,"assumptions":"One interrupt per address/data byte. Four status, byte or state loads; three stores; eight ALU operations; three branches. ISR entry, exit, START/STOP, arbitration and preemption are extra.",
          "scenarios":([100_000u64,400_000]).map(|hz|json!({"scl_hz":hz,"byte_period_ns":9_000_000_000u64/hz,
             "cycles_per_nine_clocks":9*m.hz/hz,"body_load_fraction":body as f64*hz as f64/(9*m.hz) as f64,
             "byte_interrupts_per_second":hz as f64/9.0})),
          "scope":"Offered traffic examples. A target may have to ACK or fill its data register before the end of a byte. Interrupt entry, stretch tolerance and pad timings remain open."})
}

pub(super) fn estimate(g: &FunctionGraph, d: &Value, pins: &BTreeMap<usize, usize>) -> Value {
    match scheduled(g, d, pins) {
        Ok(v) => v,
        Err(reason) => {
            json!({"evidence":"UNEVALUATED","reason":reason,"guaranteed_sample_hz":null})
        }
    }
}
fn scheduled(
    g: &FunctionGraph,
    d: &Value,
    pins: &BTreeMap<usize, usize>,
) -> std::result::Result<Value, &'static str> {
    let m = Machine::for_device(d).ok_or("Unknown execution or timer model")?;
    let k = g
        .kernel
        .as_ref()
        .ok_or("Missing complete fixed-direction kernel")?;
    let circuits = g
        .circuits
        .as_ref()
        .ok_or("Missing initialized observable state")?;
    let mut operations = BTreeMap::<&str, usize>::new();
    let (mut compute, mut memory) = (0, 0);
    let scratch;
    let lowering;
    if let Some(nodes) = k.decisions {
        // Evaluate each shared BDD decision once. Read condition and the chosen
        // child, spill its bit, then gather the next-state bits into the old bank.
        lowering = "shared Boolean decisions";
        operations.insert("decision", nodes);
        operations.insert("pack_bit", k.packed_state_bits);
        // AVR uses a byte load and immediate mask, followed by the child branch;
        // BST/BLD (or shift/OR on Thumb) inserts the result at its bit index.
        compute = nodes * (2 * m.alu + m.branch) + k.packed_state_bits * (3 * m.alu);
        memory = nodes * m.memory(2, 1)
            + k.packed_state_bits * m.memory(1, 0)
            + m.memory(0, k.packed_state_words * m.lanes(32));
        scratch = nodes + k.packed_state_words * 8;
    } else {
        lowering = "shared word DAG";
        let ids = circuits.needed(&BTreeMap::new());
        // Allocate four bytes per net. Read operands before overwriting the state bank.
        scratch = 4 * ids.len() + 4 * circuits.storage.len();
        for id in ids {
            let n = &circuits.nets[&id];
            let shift = n
                .inputs
                .get(1)
                .and_then(|i| circuits.nets.get(i))
                .filter(|x| x.op == "literal")
                .and_then(|x| x.value);
            let lanes = m.lanes(32 - (n.variable_mask | n.fixed_ones).leading_zeros());
            compute += m.operation(n, shift).ok_or("Unsupported word operator")?;
            *operations.entry(n.op).or_default() += 1;
            let loads = n.operand_widths.iter().map(|&w| m.lanes(w)).sum::<usize>();
            // Read old words, literal pool and sample from slots. Short
            // operands are zero extended in scratch registers before use.
            let work_width = n.operand_widths.iter().copied().max().unwrap_or(1);
            let working = m.lanes(work_width).max(lanes);
            compute += (n.operand_widths.len() * working - loads) * m.alu;
            let masks = usize::from(n.variable_mask != u32::MAX && n.op != "literal")
                + usize::from(n.fixed_ones != 0 && n.op != "literal");
            compute += masks * lanes * m.alu;
            memory += m.memory(
                loads + usize::from(n.inputs.is_empty()) * lanes + masks * lanes,
                lanes,
            );
        }
        for s in &circuits.storage {
            let n = &circuits.nets[&s.d];
            let lanes = m.lanes(32 - (n.variable_mask | n.fixed_ones).leading_zeros());
            memory += m.memory(lanes, lanes);
        }
    }
    let wire_cost = |bits: &BTreeSet<usize>, output| {
        let groups = cpu::Kernel::wire_groups(pins, bits, output);
        groups
            .iter()
            .map(|(&shift, mask)| {
                let width = 32 - mask.leading_zeros();
                let lanes = m.lanes(width.max((width as isize + shift) as u32));
                m.memory(lanes, 0)
                    + 2 * lanes * m.alu
                    + if shift == 0 {
                        0
                    } else {
                        m.shift(lanes, shift.unsigned_abs(), false)
                    }
            })
            .sum::<usize>()
    };
    let wiring = wire_cost(&k.inputs, false) + wire_cost(&k.outputs, true);
    // Failed poll + successful poll, flag acknowledge, loop return and a
    // one-cycle separation from the next flag. GPIO includes old-state reads.
    let polling = m.memory(2, 1) + 3 * m.alu + 3 * m.branch + 1;
    let gpio = match m.backend {
        "avr_tca" => 3 * m.alu + m.memory(m.lanes(32), 1) + 4 * m.alu, // VPORT IN/OUT/OUT, DIRSET
        "stm32_tim3" => m.memory(1 + m.lanes(32), 2) + 5 * m.alu,      // IDR, BSRR, MODER
        _ => m.memory(2 + m.lanes(32), 1) + 3 * m.alu, // SIO IN, OUT latch, masked XOR
    };
    let total = compute + memory + wiring + polling + gpio;
    // Every modeled instruction takes at least one cycle and at most four
    // bytes. This is a conservative reservation for the worker, not a linked image.
    let worker_bytes = total * 4;
    let ram = d["silicon"]["sram_bytes"]
        .as_u64()
        .ok_or("Unknown SRAM capacity")?;
    let flash = d["silicon"]["internal_flash_bytes"]
        .as_u64()
        .ok_or("Unknown program storage")?;
    let ram_reservation = scratch
        + if m.backend == "rp_pwm" {
            worker_bytes
        } else {
            0
        };
    let memory_fit =
        ram_reservation < ram as usize && (flash == 0 || worker_bytes < flash as usize);
    let fetch = match m.backend {
        "avr_tca" => {
            "AVRxt flash fetch without NVM stalls; byte-lane arithmetic, three cycles per SRAM data access."
        }
        "stm32_tim3" => {
            "HSI16 and zero flash waits; Thumb M0+ instruction costs with two extra clocks per memory access."
        }
        _ => {
            "Aligned SRAM instruction fetch and data, no XIP or competing bus master; target-specific Thumb instruction costs."
        }
    };
    let alternate = &d["alternate_service_clock"];
    let alternate = alternate["hz"].as_u64().filter(|_|memory_fit).map(|hz|json!({"clock_hz":hz,"setting":alternate["setting"],
        "source":d["source"],"estimated_sample_ceiling_hz":hz / total as u64,
        "scope":"Alternate CPU and timer clock with the same service schedule and memory wait assumptions. Recompute the integer timer reload for each requested rate; pad timing remains open."}));
    Ok(
        json!({"alternate_clock_scenario":alternate,"live_word_temporary_bytes":live_workspace(circuits),"native_word_bank_bytes":4*circuits.storage.len(),
        "memory_access_costs":{"read":m.read,"write":m.write,"alu":m.alu,"branch":m.branch,"operand_state_temporary_cycles":memory},
        "external_flash_execution":(m.backend=="rp_pwm").then(||json!({"code_reservation_in_external_flash_bytes":worker_bytes,
            "data_reservation_bytes":scratch,"sample_ceiling_hz":null,"scope":"Alternative XIP fetch. Requires compatible boot storage; cache misses and contention have not been costed."})),
        "evidence":"OPERATION_ESTIMATE","instruction_fetch_scenario":fetch,"source":d["source"],"lowering":lowering,"operations":operations,"native_bits":m.bits,"workspace_bytes":scratch,"worker_code_reservation_bytes":worker_bytes,"worker_ram_reservation_bytes":ram_reservation,"worker_memory_fits":memory_fit,"memory_scope":"Excludes startup, stack and interrupts. RP executes the worker in SRAM and requires external boot storage.","clock_hz":m.hz,
        "cycles":{"operators_and_masks":compute,"operand_state_and_temporary_access":memory,"pin_mapping":wiring,"gpio_and_publication":gpio,"timer_poll_clear_and_rearm":polling},
        "estimated_period_cycles":total,"maximum_estimated_sampling_hz":memory_fit.then_some(m.hz/(total as u64)),"counts_range":[2,m.max_counts],"divider_range":[1,m.max_div],
        "conditions":"Straight-line SRAM-slot schedule. Each shared net is computed once; the prior sample is published first. Includes one missed poll, flag acknowledge and loop return. Dedicated core, interrupts disabled, no competing masters, modeled single-access waits only. Instruction scheduling, flag loss, clock phase, initial reachability and pad delays require separate checks.",
        "guaranteed_sample_hz":null,"measured_sample_hz":null}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_lanes_variable_shift_and_missing_operators() {
        let avr =
            Machine::for_device(&json!({"sample_port":{"backend":"avr_tca","clock_hz":4000000,"period_counts_max":65536}}))
                .unwrap();
        let arm = Machine::for_device(
            &json!({"resource":{"cpu_core":"cortex-m0plus","pll_clock_hz":120000000,"sample_pwm":{"period_counts_max":65536,"integer_div_max":255}}}),
        )
        .unwrap();
        let mut n = Net {
            op: "add",
            inputs: vec![0, 1],
            value: None,
            variable_mask: u32::MAX,
            fixed_ones: 0,
            kind: "",
            operand_widths: vec![32, 32],
        };
        assert_eq!(avr.operation(&n, None), Some(4 * avr.alu));
        assert_eq!(arm.operation(&n, None), Some(arm.alu));
        n.op = "shr";
        assert!(avr.operation(&n, None) > avr.operation(&n, Some(3)));
        n.op = "unmodeled";
        assert_eq!(avr.operation(&n, None), None);
        assert!(Machine::for_device(&Value::Null).is_none());
    }
}
