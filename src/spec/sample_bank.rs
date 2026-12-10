//! Match a parallel capture only when *all* driven pins and every stored
//! bit satisfy the same enabled recurrence in the shared decision diagram.
use super::*;
use crate::word_updates::gpio::{
    cuts::{Circuits, ParallelCapture},
    functions::Sample,
};
use std::fmt::Write;

pub(super) fn recognize(
    s: &mut Sample,
    c: &mut Circuits,
    triggers: &[super::recognition::Trigger<'static>],
) {
    let Some(mask) = c.pad_enable else { return };
    for reg in c.storage.iter().filter(|reg| {
        reg.role == "internal" && reg.write_when.len() == 1 && reg.priority_clear.is_none()
    }) {
        let (id, positive) = reg.write_when[0];
        let Some(&guard) = s.guard_functions.get(&id) else {
            continue;
        };
        let enable = if positive { guard } else { s.bdd.not(guard) };
        let Some(&(_, Some((trigger, history)), edge)) = triggers
            .iter()
            .find(|(e, input, _)| enable > 1 && *e == enable && input.is_some())
        else {
            continue;
        };
        let mut bits = Vec::new();
        let mut initial = 0;
        for out in (0..32).filter(|p| mask >> p & 1 != 0) {
            let found = (0..32)
                .filter(|b| {
                    reg.variable_mask >> b & 1 != 0
                        && s.next[reg.word][*b] == s.data[out]
                        && (s.initial[reg.word] >> b ^ s.initial_data >> out) & 1 == 0
                })
                .find_map(|b| {
                    (0..32).find(|p| {
                        *p != usize::from(trigger)
                            && s.bdd.mux(enable, s.input[*p], s.current[reg.word][b]) == s.data[out]
                    })
                });
            let Some(input) = found else { break };
            initial |= ((s.initial_data >> out) & 1) << bits.len();
            bits.push((out as u8, input as u8));
        }
        let inputs: BTreeSet<_> = bits.iter().map(|(_, p)| p).collect();
        if !bits.is_empty()
            && bits.len() == mask.count_ones() as usize
            && inputs.len() == bits.len()
            && bits.iter().all(|&(_, p)| mask >> p & 1 == 0)
            && mask >> trigger & 1 == 0
        {
            c.parallel_capture = Some(ParallelCapture {
                trigger,
                edge,
                history,
                initial,
                bits,
                state_word: reg.word,
            });
            return;
        }
    }
}
pub(super) fn configuration(
    g: &FunctionGraph,
    clock: &Value,
    d: &Value,
    dir: &Path,
) -> Result<Option<Value>> {
    let Some(b) = g
        .circuits
        .as_ref()
        .and_then(|c| c.parallel_capture.as_ref())
    else {
        return Ok(None);
    };
    let n = b.bits.len();
    let r = &d["resource"];
    let pwm = &r["sample_pwm"];
    if n * 2 + 2 > d["max_gpio"].as_u64().unwrap_or(0).min(32) as usize
        || pwm["gpio"] != 0
        || r["sm_per_block"].as_u64().unwrap_or(0) == 0
        || r["blocks"].as_u64().unwrap_or(0) == 0
    {
        return Ok(None);
    }
    let mut program = String::from(".program bio_parallel_capture\n");
    for high in [false, true] {
        let label = if high { "high" } else { "low" };
        writeln!(
            program,
            "previous_{label}:\nwait 0 gpio 0\nwait 1 gpio 0\nmov osr, pins\nmov pins, x\nout y, 1"
        )
        .unwrap();
        if high {
            program.push_str("jmp !y fell\njmp previous_high\nfell:\n");
            if b.edge == "falling" {
                program.push_str("mov x, osr\n")
            }
            program.push_str("jmp previous_low\n");
        } else {
            program.push_str("jmp !y previous_low\n");
            if b.edge == "rising" {
                program.push_str("mov x, osr\n")
            }
            program.push_str("jmp previous_high\n");
        }
    }
    let words = strobe::words(&program);
    if words as u64 > r["words_per_block"].as_u64().unwrap_or(0) {
        return Ok(None);
    }
    let output_base = 2 + n;
    let entry = if b.history == 0 {
        0
    } else {
        strobe::words(program.split("previous_high:").next().unwrap())
    };
    let output_mask = ((1u32 << n) - 1) << output_base;
    let timing = strobe::timing(r["pll_clock_hz"].as_u64().unwrap(), pwm, clock);
    let mut timing = timing.as_object().unwrap().clone();
    timing.remove("input_test_to_count_update_sys_ticks");
    timing.insert("input_detection_plus_update".into(),json!("MOV OSR,PINS snapshots the synchronized trigger and data bus. MOV PINS,X publishes the previous word one SM cycle later."));
    let status = if timing["uniform_period_match"] == "UNAVAILABLE" {
        "NO MATCH"
    } else if !g.evidence["sample_entry_reachability"].is_null()
        || !clock.is_null()
            && (clock["tolerance_ps"].is_number()
                || clock["quantum_sampled"] != true
                || !g.residual.is_empty())
    {
        "PARTIAL MATCH"
    } else {
        "CONDITIONAL MATCH"
    };
    let name = pico::filename(&program);
    let mut code = format!(
        "#include \"pico/stdlib.h\"\n#include \"hardware/pio.h\"\n#include \"hardware/pwm.h\"\n#include \"hardware/clocks.h\"\n#include \"{name}.h\"\nbool start_bio_sampled(uint divider,uint counts) {{\n    if (clock_get_hz(clk_sys)!={}u || divider<1 || divider>255 || counts<32 || counts>65536) return false;\n",
        r["pll_clock_hz"]
    );
    writeln!(
        code,
        "    gpio_init(0); gpio_put(0,false); gpio_set_dir(0,true);\n    if (!pio_can_add_program(pio0,&bio_parallel_capture_program)) return false;\n    uint off=pio_add_program(pio0,&bio_parallel_capture_program); pio_sm_claim(pio0,0);\n    pio_sm_config cfg=bio_parallel_capture_program_get_default_config(off);\n    sm_config_set_in_pins(&cfg,1); sm_config_set_out_shift(&cfg,true,false,32);\n    sm_config_set_out_pins(&cfg,{output_base},{n});\n    for(uint i=1;i<{output_base};++i) gpio_init(i);\n    if(pio_sm_init(pio0,0,off+{entry},&cfg)<0)return false;\n    pio_sm_put_blocking(pio0,0,{}u); pio_sm_exec(pio0,0,pio_encode_pull(false,true));\n    pio_sm_exec(pio0,0,pio_encode_mov(pio_x,pio_osr));\n    pio_sm_set_pins_with_mask(pio0,0,{}u,{output_mask}u);\n    for(uint i={output_base};i<{};++i)pio_gpio_init(pio0,i);\n    pio_sm_set_consecutive_pindirs(pio0,0,{output_base},{n},true);\n    pio_sm_set_enabled(pio0,0,true);\n    pwm_config time=pwm_get_default_config(); pwm_config_set_clkdiv_int(&time,divider);\n    pwm_config_set_wrap(&time,counts-1); pwm_init(0,&time,false); pwm_set_chan_level(0,PWM_CHAN_A,counts/2);\n    pwm_set_counter(0,counts/2); gpio_set_function(0,GPIO_FUNC_PWM);gpio_set_input_enabled(0,true);\n    pwm_set_enabled(0,true); return true;\n}}",
        b.initial,
        b.initial << output_base,
        output_base + n
    )?;
    use sha2::{Digest, Sha256};
    let file = format!("capture-{:x}.c", Sha256::digest(code.as_bytes()));
    fs::write(dir.join(&file), code)?;
    let mut pins = BTreeMap::from([(b.trigger, 1)]);
    for (i, &(dst, src)) in b.bits.iter().enumerate() {
        pins.insert(src, 2 + i);
        pins.insert(dst, output_base + i);
    }
    Ok(Some(
        json!({"implementation":"PWM strobe and parallel capture register","devices":{d["part"].as_str().unwrap():1},"pico_sdk_startup_c":file,"assignments":[{"peripheral":"PWM0A / GP0 and PIO0 SM0","storage_word":b.state_word,"block":0,"sm":0,"program":program,"entry_offset":entry,"initial_x":b.initial,"gpio_bio_to_package":pins,"gpio_bio_to_pico":pins.values().all(|p| cpu::Kernel::exposed_on_board(*p)).then_some(&pins),"output_base":output_base,"out_count":n,"capture":b}],"timing":timing,"status":status,"unassigned":[],"used_words":words,"cpu_calls_per_sample":0,"qualification":"NOT_TESTED","scope":"Initialized settled sample sequence; host startup, precise aperture and external propagation remain open."}),
    ))
}
