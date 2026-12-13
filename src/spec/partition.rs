//! Bind cut nodes to RP hardware. A PIO worker owns a register and accepts
//! transactions over its FIFOs. The CPU evaluates only the residual word DAG.
use super::{FunctionGraph, Result, cpu::Kernel, pico};
use crate::word_updates::gpio::cuts::{Circuits, Replacement, Storage};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::Path,
};

pub(super) const METHOD: &str = "Sampled circuit partition";
const LATCH: &str = ".program bio_hold\n.wrap_target\npull block\nmov y, osr\npull block\njmp !y held\nmov x, osr\nheld:\nmov isr, x\npush block\n.wrap\n";

const PACKED: &str = ".program bio_packed\n.wrap_target\npull block\nout y, 1\njmp !y held\nmov x, osr\nheld:\nmov isr, x\npush block\n.wrap\n";

/// For a fixed left shift followed by a right shift, bits shifted out of the
/// intermediate 32-bit word cannot reappear. The resulting field is unsigned.
fn field(c: &Circuits, id: usize) -> Option<(usize, u32, u32)> {
    let lit = |i: usize| {
        let n = &c.nets[&i];
        (n.op == "literal").then_some(n.value).flatten()
    };
    let n = &c.nets[&id];
    let [a, b] = *n.inputs.as_slice() else {
        return None;
    };
    if n.op == "shr" {
        let r = lit(b)? & 31;
        let inner = &c.nets[&a];
        if inner.op == "shl" {
            let l = lit(inner.inputs[1])? & 31;
            if r >= l && l != 0 {
                return Some((inner.inputs[0], r - l, 32 - r));
            }
        }
    }
    if n.op == "and" {
        for (v, k) in [(a, b), (b, a)] {
            let inner = &c.nets[&v];
            if inner.op != "shr" {
                continue;
            }
            if let Some(m) = lit(k)
                && m != 0
                && m & m.wrapping_add(1) == 0
                && let Some(shift) = lit(inner.inputs[1])
            {
                return Some((inner.inputs[0], shift & 31, m.count_ones()));
            }
        }
    }
    None
}
const UP: &str = ".program bio_up
.wrap_target
pull block
mov y, osr
pull block
jmp x-- result
result:
mov isr, ~x
push block
.wrap
";
const DOWN: &str = ".program bio_down
.wrap_target
pull block
mov y, osr
pull block
jmp x-- result
result:
mov isr, x
push block
.wrap
";
const RELOAD: &str = ".program bio_reload
.wrap_target
pull block
mov y, osr
pull block
jmp !y run
mov x, osr
jmp result
run:
jmp !x result
jmp x-- result
result:
mov isr, x
push block
.wrap
";

fn recurrence(c: &Circuits, s: &Storage) -> Option<&'static str> {
    if s.role != "internal" {
        return None;
    }
    if s.reload.is_some() {
        return Some(RELOAD);
    }
    if !s.write_when.is_empty()
        || s.priority_clear.is_some()
        || c.nets[&s.d].variable_mask & !s.variable_mask != 0
    {
        return None;
    }
    match s.feedback? {
        "wrapping_up" => Some(UP),
        "wrapping_down" => Some(DOWN),
        _ => None,
    }
}
fn workers<'a>(
    c: &'a Circuits,
    device: &Value,
    counters: bool,
    packed: bool,
) -> Vec<(usize, &'a Storage, &'static str)> {
    let r = &device["resource"];
    let lanes = r["sm_per_block"].as_u64().unwrap_or(0) as usize;
    let blocks = r["blocks"].as_u64().unwrap_or(0) as usize;
    let capacity = r["words_per_block"].as_u64().unwrap_or(0) as usize;
    let mut seen = BTreeSet::new();
    let mut offers = c
        .storage
        .iter()
        .filter_map(|s| {
            let text = if counters {
                recurrence(c, s)?
            } else {
                if s.write_when.is_empty() {
                    return None;
                }
                if packed {
                    let n = &c.nets[&s.d];
                    if (n.variable_mask | n.fixed_ones | s.initial) >> 31 != 0 {
                        return None;
                    }
                    PACKED
                } else {
                    LATCH
                }
            };
            (s.variable_mask != 0 && seen.insert(s.d)).then_some((s, text))
        })
        .collect::<Vec<_>>();
    offers.sort_by_key(|(s, _)| std::cmp::Reverse(s.variable_mask.count_ones()));
    type Slot<'a> = (usize, &'a Storage, &'static str);
    // Search alternative placements before falling back to the CPU for the
    // narrowest banks. The residual compiler always covers the omitted roots.
    offers.truncate(blocks * lanes);
    for keep in (1..=offers.len()).rev() {
        let mut found = None;
        let mut search = super::search::Search::new(256);
        search.visit(
            &offers[..keep],
            Vec::new(),
            &|&(s, text), occupied: &Vec<Slot<'a>>| {
                let mut states = vec![];
                let mut equivalent = BTreeSet::new();
                for block in 0..blocks {
                    let local: Vec<_> = occupied
                        .iter()
                        .filter(|(slot, _, _)| slot / lanes == block)
                        .collect();
                    let mut progs: BTreeSet<_> = local.iter().map(|row| row.2).collect();
                    if local.len() == lanes || !equivalent.insert((local.len(), progs.clone())) {
                        continue;
                    }
                    progs.insert(text);
                    if progs.iter().map(|p| super::strobe::words(p)).sum::<usize>() > capacity {
                        continue;
                    }
                    let mut next = occupied.clone();
                    next.push((block * lanes + local.len(), s, text));
                    states.push(next);
                }
                states
            },
            &mut |state| {
                found = Some(state);
                true
            },
        );
        if let Some(state) = found {
            return state;
        }
    }
    vec![]
}

struct Binding {
    calls: BTreeMap<usize, Replacement>,
    hardware: Vec<Value>,
    preamble: String,
    init: String,
}
fn bind(c: &Circuits, d: &Value, mode: &str) -> Option<Binding> {
    let mut result = Binding {
        calls: BTreeMap::new(),
        hardware: vec![],
        preamble: String::new(),
        init: String::new(),
    };
    if mode.contains("PIO") {
        let workers = workers(c, d, mode.contains("counter"), mode.contains("packed"));
        if workers.is_empty() {
            return None;
        }
        let sm = d["resource"]["sm_per_block"].as_u64()? as usize;
        let mut programs = BTreeSet::new();
        let mut headers = BTreeSet::new();
        result.preamble += "#ifdef BIO_HOST_TEST
extern uint32_t cut_hold(unsigned,unsigned,unsigned,uint32_t);
#else
#include \"hardware/pio.h\"
static inline uint32_t cut_hold(unsigned block,unsigned sm,unsigned enable,uint32_t value) {
    PIO p=pio_get_instance(block);
    pio_sm_put_blocking(p,sm,enable);
    pio_sm_put_blocking(p,sm,value);
    return pio_sm_get_blocking(p,sm);
}
#endif
";
        if mode.contains("packed") {
            result.preamble.push_str("#ifdef BIO_HOST_TEST\nextern uint32_t cut_packet(unsigned,unsigned,uint32_t);\n#else\nstatic inline uint32_t cut_packet(unsigned b,unsigned sm,uint32_t packet){PIO p=pio_get_instance(b);pio_sm_put_blocking(p,sm,packet);return pio_sm_get_blocking(p,sm);}\n#endif\n");
        }
        for (idx, s, program) in workers {
            let block = idx / sm;
            let lane = idx % sm;
            let symbol = program.lines().next()?.strip_prefix(".program ")?;
            if headers.insert(program) {
                writeln!(
                    result.preamble,
                    "#ifndef BIO_HOST_TEST\n#include \"{}.h\"\n#endif",
                    pico::filename(program)
                )
                .ok()?;
            }
            let offset = format!("offset_{block}_{symbol}");
            if programs.insert((block, program)) {
                writeln!(result.init,"    if (!pio_can_add_program(pio{block},&{symbol}_program)) return false;\n    uint {offset}=pio_add_program(pio{block},&{symbol}_program);").ok()?;
            }
            let initial_x = if program == UP { !s.initial } else { s.initial };
            writeln!(result.init,"    {{ PIO p=pio{block}; uint sm={lane};\n      pio_sm_claim(p,sm);\n      pio_sm_config c={symbol}_program_get_default_config({offset});\n      if (pio_sm_init(p,sm,{offset},&c)<0) return false;\n      pio_sm_put_blocking(p,sm,{initial_x}u);\n      pio_sm_exec(p,sm,pio_encode_pull(false,true));\n      pio_sm_exec(p,sm,pio_encode_mov(pio_x,pio_osr));\n      pio_sm_set_enabled(p,sm,true); }}").ok()?;
            let mut sources = vec![s.write_data];
            let mut enable = s
                .write_when
                .iter()
                .map(|&(id, on)| {
                    sources.push(id);
                    format!("{}n{id}", if on { "!!" } else { "!" })
                })
                .collect::<Vec<_>>()
                .join(" && ");
            let mut data = format!("n{}", s.write_data);
            if let Some((id, on)) = s.priority_clear {
                let clear = format!("{}n{id}", if on { "!!" } else { "!" });
                sources.push(id);
                enable = format!("({clear}) || ({enable})");
                data = format!("({clear}) ? 0u : {data}");
            }
            if program != LATCH && program != PACKED {
                sources.clear();
                if let Some((guard, level, load, _)) = s.reload {
                    sources.extend([guard, load]);
                    enable = format!("{}n{guard}", if level { "!!" } else { "!" });
                    data = format!("n{load}");
                } else {
                    enable = "0".into();
                    data = "0".into();
                }
            }
            result.calls.insert(
                s.d,
                Replacement {
                    sources,
                    expression: if program == PACKED {
                        format!(
                            "cut_packet({block},{lane},((uint32_t)({data}) << 1) | !!({enable}))"
                        )
                    } else {
                        format!("cut_hold({block},{lane},{enable},{data})")
                    },
                },
            );
            result.hardware.push(json!({"root":s.d,"storage_word":s.word,"bits":s.variable_mask.count_ones(),"initial":s.initial,"peripheral":if program==LATCH || program==PACKED {"PIO conditional register"}else{"PIO counter"},"initial_x":initial_x,"action":symbol,"block":block,"sm":lane,"register":"X","program":program,"tx_words":if program==PACKED{1}else{2},"rx_words":1,"pio_cycles_without_fifo_stalls":match program {PACKED=>[5,6],UP|DOWN=>[6,6],RELOAD=>[7,8],_=>[6,7]}}));
        }
    }
    if mode.contains("INTERP") {
        if d["resource"]["unsigned_field_lane"] != true {
            return None;
        }
        let mut fields = 0;
        for &id in c.nets.keys().rev() {
            if result.calls.contains_key(&id) {
                continue;
            }
            if let Some((src, shift, width)) = field(c, id) {
                result.calls.insert(
                    id,
                    Replacement {
                        sources: vec![src],
                        expression: format!("cut_field(n{src},{shift},{width})"),
                    },
                );
                result.hardware.push(json!({"root":id,"source_net":src,"peripheral":"INTERP0 lane 0","shift_right":shift,"bits":width,"mmio_writes":2,"mmio_reads":1}));
                fields += 1;
            }
        }
        if fields == 0 {
            return None;
        }
        result.preamble.push_str("#ifdef BIO_HOST_TEST\nextern uint32_t cut_field(uint32_t,unsigned,unsigned);\n#else\n#include \"hardware/interp.h\"\nstatic inline uint32_t cut_field(uint32_t v,unsigned shift,unsigned width) {\n    interp_config cfg=interp_default_config();\n    interp_config_set_shift(&cfg,shift);\n    interp_config_set_mask(&cfg,0,width-1);\n    interp_set_config(interp0,0,&cfg);\n    interp0->accum[0]=v;\n    return interp0->peek[0];\n}\n#endif\n");
        result
            .init
            .push_str("    interp_claim_lane_mask(interp0,3);\n    interp0->base[0]=0;\n");
    }
    let live = c.needed(&result.calls);
    result.calls.retain(|id, _| live.contains(id));
    result
        .hardware
        .retain(|a| live.contains(&(a["root"].as_u64().unwrap() as usize)));
    Some(result)
}
fn configuration(
    g: &FunctionGraph,
    d: &Value,
    mode: &str,
) -> Option<(Value, Kernel, String, String)> {
    let c = g.circuits.as_ref()?;
    let b = bind(c, d, mode)?;
    let all = c.needed(&BTreeMap::new());
    let effective = c.needed(&b.calls);
    let operations = |set: &BTreeSet<usize>| {
        set.iter()
            .filter(|id| !c.nets[id].inputs.is_empty())
            .count()
    };
    let w = c.kernel(&b.calls)?;
    let residual = w.operators;
    let kernel = Kernel::from_words(w);
    let mut setup = kernel.configuration(g, d)?;
    setup["implementation"] = METHOD.into();
    setup["partition_mode"] = mode.into();
    setup["placement_scope"] = "First feasible placement per width-prioritized subset, at most 256 search nodes per subset. CPU retains uncovered roots. Package count and speed optimality unproved.".into();
    setup["timing"]["mmio_in_service_path"] = true.into();
    setup["assignments"][0]["scope"]="Residual DAG, GPIO snapshot, ordered peripheral transactions and publication of the previous sample".into();
    setup["assignments"][0]["cpu_net_ids"] = json!(
        effective
            .iter()
            .filter(|id| !c.nets[id].inputs.is_empty() && !b.calls.contains_key(id))
            .collect::<Vec<_>>()
    );
    let pins =
        serde_json::from_value(setup["assignments"][0]["gpio_bio_to_package"].clone()).ok()?;
    setup["partition_estimate"] = json!(super::workload::partition(
        g,
        d,
        &pins,
        &b.calls,
        &b.hardware
    ));
    setup["assignments"].as_array_mut()?.extend(b.hardware);
    setup["work"] = json!({"unpartitioned_word_operators":operations(&all),"residual_word_operators":residual,"peripheral_calls":b.calls.len(),"software_guard_and_packing_cost":"Additional, compiler dependent","logical_sample_coverage":"All retained pad data, direction and feedback"});
    Some((setup, kernel, b.preamble, b.init))
}
pub(super) fn offers(g: &FunctionGraph, d: &Value, dir: &Path) -> Result<Vec<Value>> {
    [
        "INTERP",
        "PIO",
        "INTERP + PIO",
        "packed PIO",
        "PIO counter",
        "INTERP + PIO counter",
    ]
    .into_iter()
    .filter_map(|mode| configuration(g, d, mode))
    .map(|(mut setup, kernel, preamble, init)| {
        setup["pico_sdk_startup_c"] = json!(kernel.write_partition(dir, &setup, &preamble, &init)?);
        Ok(setup)
    })
    .collect()
}
