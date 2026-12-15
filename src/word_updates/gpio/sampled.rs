//! Compile acyclic transfers between parked Quantum waits from the decoded image.
//! Both input and output banks snap on the same integer-divider tick. Instruction
//! completion before the following tick is a separate official CPU obligation.
use super::{DATA, MASK, OE, Program, SAMPLE, Segment, WORDS, build, port, protocol, segment};
use crate::{
    project::{self, Project},
    timing::Mode,
    word_updates::{
        invariant::{self, ANY, Bits},
        mapping::{self, Result},
    },
};
use serde_json::{Value, json};
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn profile(cfg: &Project) -> std::result::Result<(), String> {
    portable_profile(cfg)?;
    if cfg.timing.bio_clock_hz.is_none() || cfg.timing.quantum_divider_raw.is_none() {
        return Err("clocked mapping, board wrappers and shared scheduling need a reference clock and Quantum period. Use -c project.toml with the actual values, for example:\nclock_hz = 25000000\ndivider = 1250".into());
    }
    Ok(())
}

pub(crate) fn portable_profile(cfg: &Project) -> std::result::Result<(), String> {
    let s = &cfg.timing;
    if !matches!(cfg.mode, Mode::TimingEquivalent | Mode::SampleEquivalent)
        || cfg.physical_support
        || !s.quantum_sampled
        || (s.sampled_divider_restart && cfg.mode != Mode::TimingEquivalent)
        || s.quantum_divider_raw
            .is_some_and(|q| q & 0xffff != 0 || q >> 16 < 2)
        || s.gpio_sync_bypass_mask != Some(0)
        || s.tolerance_ps != Some(0)
        || s.acknowledge.is_some()
        || s.cycle_gpio.is_some()
        || s.autonomous_pwm.is_some()
        || s.sample_filter.is_some()
        || !s.inputs.is_empty()
        || s.output_max_delay_ps.is_some()
        || cfg
            .io
            .iter()
            .any(|p| p.support != "auto" || p.name == cfg.clock_source)
    {
        return Err("UNSUPPORTED: sampled Quantum loops require a dedicated time reference, integer divider, two-stage GPIO sync and core-zero snapped I/O".into());
    }
    Ok(())
}

// Check constant propagation against the unrestricted decoded graph before
// specializing any state lane. The step retains arbitrary non-live words.
fn invariant_miter(
    boot: &Segment,
    step: &Segment,
    live: &std::collections::BTreeSet<usize>,
    bounds: &[Bits; 20],
    seed: &[u32; WORDS],
) -> String {
    let pins = (1..=usize::from(SAMPLE))
        .map(|i| format!("input [31:0] {}", port(i)))
        .collect::<Vec<_>>()
        .join(",");
    let mut v = format!("module constants({pins},output ok);\n");
    v += &protocol::instance(boot, "entry", |i| match i {
        DATA | OE => "32'd0".into(),
        MASK => "32'hffffffff".into(),
        _ => port(i),
    });
    // A free word projected into the known-bit box ranges over every member
    // (each member is its own preimage). Give both copies the same live bits
    // by construction; leave every non-live word arbitrary on the golden side.
    v += &protocol::instance(step, "original", |i| {
        if live.contains(&i) {
            bounds[i].restricted(&port(i))
        } else {
            port(i)
        }
    });
    v += &protocol::instance(step, "specialized", |i| {
        if i == usize::from(SAMPLE) {
            port(i)
        } else if live.contains(&i) {
            bounds[i].restricted(&port(i))
        } else {
            "32'b0".into()
        }
    });
    let equal = live
        .iter()
        .map(|&i| format!("original_next_{0}==specialized_next_{0}", port(i)))
        .collect::<Vec<_>>()
        .join(" && ");
    let all = |x: Vec<String>| x.join(" && ");
    let basis = all(live
        .iter()
        .map(|&i| format!("entry_next_{}==32'h{:08x}", port(i), seed[i]))
        .collect());
    let member = |prefix: &str| {
        all(live
            .iter()
            .map(|&i| {
                let w = format!("{prefix}{}", port(i));
                format!("({w}=={})", bounds[i].restricted(&w))
            })
            .collect())
    };
    format!(
        "{v}assign ok=({basis}) && (({}) && ({equal})); endmodule\n{}{}",
        member("original_next_"),
        boot.verilog(),
        step.verilog()
    )
}

pub(super) struct SampledTransfer {
    pub(super) boot_wait_sites: Vec<u64>,
    pub(super) boot: Segment,
    pub(super) step: Segment,
    pub(super) live: std::collections::BTreeSet<usize>,
    pub(super) seed: [u32; WORDS],
    pub(super) bounds: [Bits; 20],
    pub(super) certified_nodes: Option<Vec<Bits>>,
    pub(super) reductions: Vec<Value>,
    pub(super) read: u64,
    read_pcs: std::collections::BTreeSet<u64>,
    waits: std::collections::BTreeSet<u64>,
    pub(super) epochs: Option<super::epochs::Epochs>,
    pub(super) wait: u64,
}

/// Retired ordering within each snapped region, preserving branch successors.
pub(crate) fn io_sequence(dis: &crate::disassembly::Disassembly) -> Option<Value> {
    use crate::disassembly::machine::Operand;
    let mut p = Program::sampled(dis).ok()?;
    let sites = p.reads.clone();
    if p.barriers.is_empty() {
        return None;
    }
    super::epochs::boundaries(&mut p).ok()?;
    let mut starts = std::collections::BTreeSet::new();
    for pc in p.sorted(0).ok()? {
        starts.extend(
            p.code[&pc]
                .successors
                .iter()
                .filter(|to| p.reads.contains(to))
                .copied(),
        );
    }
    let first = *starts.first()?;
    let indices = dis
        .instructions
        .iter()
        .map(|i| (i.address, i))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut events = Vec::new();
    for &read in &p.reads {
        let mut ranges = std::collections::BTreeMap::from([(read, (0usize, 0usize))]);
        for pc in p.sorted(read).ok()? {
            let op = &p.code[&pc];
            let (lo, hi) = ranges[&pc];
            for target in &op.successors {
                if !p.reads.contains(target) {
                    let span = ranges.entry(*target).or_insert((lo + 1, hi + 1));
                    span.0 = span.0.min(lo + 1);
                    span.1 = span.1.max(hi + 1);
                }
            }
            let writes_rd = !matches!(
                op.code.0,
                "beq" | "bne" | "blt" | "bge" | "bltu" | "bgeu" | "sb" | "sh" | "sw"
            );
            let dest = match op.code.1.first() {
                Some(Operand::Reg(r)) if writes_rd && *r != 0 => Some(*r),
                _ => None,
            };
            events.push(
            json!({"entry_pc":read,"pc":pc,"instruction":indices[&pc].text,"min_retired_index":lo,
            "max_retired_index":hi,"successors":op.successors,"destination_register":dest,
            "reads_snapped_input":sites.contains(&pc),"pad_bank_write":crate::timing::pad_update(indices[&pc]),
            "wait_write":p.barriers.contains(&pc),"implicit_wait":p.implicit_waits.contains(&pc)}),
        );
        }
    }
    Some(
        json!({"origin":"With input and output snap enabled for this core, each wait successor starts a transfer on the new frozen input. Follow successors for branch conditions and pad staging writes. Retired indices count instructions. Only the strict composition checker establishes ACLK bounds.",
        "entry_pcs":p.reads,"quantum_wait_pcs":p.barriers,"pad_publication":"Both previous staging banks publish on the next output snap. The physical input includes externally resolved pad feedback. No progress assumption on a repeated epoch.",
        "initial_entries":starts,"read_pc":(starts.len()==1 && sites.contains(&first)).then_some(first),"operand_read_pcs":sites,"events":events}),
    )
}

/// CFG bounds between retired GPIO reads. A visit to a wait instruction
/// does not establish a release time, instruction retirement or boot reachability.
pub(crate) fn wait_profile(dis: &crate::disassembly::Disassembly) -> Option<Value> {
    let p = Program::sampled(dis).ok()?;
    let read = *p.reads.first()?;
    let order = p.sorted(read).ok()?;
    let mut bounds = std::collections::BTreeMap::new();
    for &pc in order.iter().rev() {
        let here = usize::from(p.implicit_waits.contains(&pc) || p.barriers.contains(&pc));
        let paths = p.code[&pc]
            .successors
            .iter()
            .map(|to| {
                if p.reads.contains(to) {
                    (0, 0)
                } else {
                    bounds[to]
                }
            })
            .collect::<Vec<_>>();
        bounds.insert(
            pc,
            (
                here + paths.iter().map(|x| x.0).min()?,
                here + paths.iter().map(|x| x.1).max()?,
            ),
        );
    }
    let boot = p.sorted(0).ok()?;
    let sites = |region: &[u64]| {
        region
            .iter()
            .filter(|pc| p.implicit_waits.contains(pc))
            .map(|pc| {
                let instr = dis.instructions.iter().find(|i| i.address == *pc)?;
                Some(json!({"pc":pc,"raw":instr.raw_bytes,"opcode":p.code[pc].code.0}))
            })
            .collect::<Option<Vec<_>>>()
    };
    let writes = order
        .iter()
        .filter(|pc| {
            dis.instructions
                .iter()
                .find(|i| i.address == **pc)
                .is_some_and(crate::timing::writes_pad)
        })
        .copied()
        .collect::<Vec<_>>();
    let implicit=order.iter().filter(|pc|p.implicit_waits.contains(pc)).map(|pc| {
        let i=dis.instructions.iter().find(|i|i.address==*pc)?;
        Some(json!({"pc":pc,"raw":i.raw_bytes,"decoded_opcode":p.code[pc].code.0,"successors":p.code[pc].successors}))
    }).collect::<Option<Vec<_>>>()?;
    let retired: Vec<_> = order
        .iter()
        .map(|pc| {
            let wait = p.implicit_waits.contains(pc) || p.barriers.contains(pc);
            let i=dis.instructions.iter().find(|i|i.address==*pc).expect("decoded program PC");
            json!({"pc":pc,"opcode":i.opcode,"operands":i.operands,"retired_successors":p.code[pc].successors,"wait_for_quantum":wait,
            "pad_effect_at_retirement":crate::timing::pad_update(i),
            "while_stalled":wait.then_some("self-loop: external GPIO and snapped pad state can advance before retirement"),
            "retired_gpio_read":p.reads.contains(pc),"retired_pad_write":writes.contains(pc)})
        })
        .collect();
    Some(
        json!({"registered_fetch":super::wait_phase::analysis(),"retirement_graph":retired,"wait_transition":"Without a qualifying enabled edge and completed fetch, the pending instruction can stutter at the same PC while GPIO can change.",
        "functional_update":"One abstract state transition spans two successive retired reads; follow retired_successors for conditional pad writes. A pad snapshot on Quantum can precede the next retirement.",
        "liveness":"UNKNOWN","start_gpio_read_pc":read,"explicit_wait_sites":p.barriers,
        "implicit_sites_on_recurrence":implicit,"wait_instruction_visits_between_retired_reads":bounds[&read],
        "implicit_sites_before_first_read":sites(&boot)?,"pad_write_pcs_between_reads":writes,
        "release_behavior":"An asserted operand can gate the core clock until a release. One enabled core edge need not retire the instruction; pad snaps use the divider independently.","registered_imem_fetch":{"condition":"While a gated core holds a local instruction request, the registered BIO memory responder inserts alternating dead cycles on the ungated clock. Even-spaced core enables can repeatedly see ready low; an odd divider can change the phase.","consequence":"An operand wait has no finite retirement bound from the divider period alone.","physical_board_validation":"NOT_TESTED"},"elapsed_quantum_releases":null,"elapsed_core_clocks":null,
        "scope":"Control-flow bounds over retired paths. Wait duration, pending event credits and boot-to-read reachability require a cycle-level model."}),
    )
}

/// A retired-read summary preserves value semantics when a second wait occurs.
/// Only the strict path supplies the one-Quantum clock contract to synthesis.
pub(super) fn transfer_at_reads(
    dis: &crate::disassembly::Disassembly,
    single_tick: bool,
    bounded_loops: bool,
) -> Result<SampledTransfer> {
    let mut timer = super::profile::Profile::start();
    let mut p = Program::sampled(dis)?;
    if p.barriers.is_empty() || p.reads.is_empty() {
        return Err("UNSUPPORTED: expected a reachable Quantum wait and GPIO read".into());
    }
    let read_pcs = p.reads.clone();
    let multi = p.barriers.len() > 1;
    if !single_tick && (multi || read_pcs.len() != 1) {
        return Err("UNSUPPORTED: independent retired reads require separate transfers".into());
    }
    super::epochs::boundaries(&mut p)?;
    if !single_tick && !p.reads.is_subset(&read_pcs) {
        return Err("UNSUPPORTED: expected a GPIO operand at the sampled entry".into());
    }
    if bounded_loops && !multi && p.reads.iter().any(|&pc| p.sorted(pc).is_err()) {
        super::bounded::expand(&mut p);
    }
    let boot_order = p.sorted(0)?;
    if boot_order.iter().any(|pc| read_pcs.contains(pc)) {
        return Err("UNSUPPORTED: GPIO acquisition before the first parked boundary".into());
    }
    let boot_wait_sites = boot_order
        .iter()
        .filter(|pc| p.implicit_waits.contains(pc))
        .copied()
        .collect();
    let mut boot = segment(&p, 0)?;
    let mut initial = boot.targets.iter().copied();
    let read = initial.next().ok_or("missing first snapshot")?;
    if initial.next().is_some() {
        return Err("UNSUPPORTED: input-dependent initial snapshot selector".into());
    }
    let wait = *p
        .barriers
        .iter()
        .find(|pc| p.code[pc].successors == [read])
        .ok_or("missing initial wait")?;
    if single_tick {
        for &entry in &p.reads {
            if let Some(pc) = p
                .sorted(entry)?
                .iter()
                .find(|pc| p.implicit_waits.contains(pc))
            {
                return Err(format!(
                    "UNSUPPORTED: implicit Quantum wait in sampled recurrence at {pc:#x}"
                )
                .into());
            }
        }
    }
    timer.mark("retirement_cfg", p.code.len());
    let (step, epochs) = if multi {
        let (step, epochs) = super::epochs::controller(&p, &mut boot, read)?;
        (step, Some(epochs))
    } else {
        (segment(&p, read)?, None)
    };
    timer.mark(
        "boot_and_step_dags",
        boot.graph.nodes.len() + step.graph.nodes.len(),
    );

    let mut live = protocol::live_at_reads(&p)[&read].clone();
    if let Some(controller) = &epochs {
        live.extend(controller.live.values().flatten().copied());
        live.insert(controller.phase);
    }
    live.extend([DATA, OE, MASK]);
    let mut input = [ANY; 20];
    input[DATA] = Bits::exact(0);
    input[OE] = Bits::exact(0);
    input[MASK] = Bits::exact(u32::MAX);
    let values = invariant::evaluate(&boot.graph, &input);
    let mut seed = [0u32; WORDS];
    for &i in &live {
        let v = values[boot.end.words[i]];
        if v.ones != v.possible {
            return Err(format!("UNSUPPORTED: boot leaves {} unspecified", port(i)).into());
        }
        seed[i] = v.ones;
    }
    // A scalar pin may be exported as output-only only if its direction is
    // invariant; fixed-point propagation includes an arbitrary GPIO sample.
    input = [ANY; 20];
    for &i in &live {
        input[i] = Bits::exact(seed[i]);
    }
    loop {
        let old = input;
        let nodes = invariant::evaluate(&step.graph, &old);
        for &i in &live {
            input[i] = old[i].join(nodes[step.end.words[i]]);
        }
        if input == old {
            break;
        }
    }
    timer.mark("live_state_and_bit_closure", live.len());
    Ok(SampledTransfer {
        boot_wait_sites,
        boot,
        step,
        live,
        seed,
        bounds: input,
        certified_nodes: None,
        reductions: Vec::new(),
        read,
        wait,
        read_pcs,
        epochs,
        waits: p.barriers,
    })
}

pub(crate) fn compile(root: &Path, cfg: &Project) -> Result<()> {
    profile(cfg)?;
    let path = project::workspace_dis(root)?;
    let dis = crate::disassembly::parse(&fs::read_to_string(&path)?)?;
    // Sample equivalence admits the same bounded ALU loops as portable RTL.
    // Timing evidence is indexed by physical retirement PCs, not unrolled nodes.
    let transfer = transfer_at_reads(&dis, true, cfg.mode == Mode::SampleEquivalent)?;
    // A mapper may retain scratch registers containing irrelevant GPIO bits.
    // Tie physically absent inputs low only after checking the transitive
    // DATA/OE cone, including feedback across future enabled samples.
    let sampled_input = if cfg.mode == Mode::SampleEquivalent {
        let declared = cfg.io.iter().fold(0, |m, pin| m | (1u32 << pin.gpio));
        let needed = super::cuts::Circuits::extract(&transfer).sample_mask();
        if needed & !declared != 0 {
            return Err(format!(
                "missing sampled input GPIO mask {:#010x}",
                needed & !declared
            )
            .into());
        }
        format!("gpio_sample & 32'h{declared:08x}")
    } else {
        "gpio_sample".to_owned()
    };
    let SampledTransfer {
        boot_wait_sites,
        boot,
        step,
        live,
        seed,
        bounds: input,
        read,
        wait,
        read_pcs,
        epochs,
        waits,
        ..
    } = transfer;
    if !boot_wait_sites.is_empty() {
        return Err("UNSUPPORTED: initial Quantum stalls require a startup timing proof".into());
    }
    let period = cfg.timing.quantum_divider_raw.unwrap() >> 16;
    if step.end.longest >= period as usize {
        return Err(
            "UNSUPPORTED: the sample period cannot accommodate the retired instructions".into(),
        );
    }
    let cold = cfg.timing.sampled_divider_restart;
    if cold && (cfg.mode != Mode::TimingEquivalent || period < 4) {
        return Err("UNSUPPORTED: divider-restart prefix requires strict timing and Q >= 4".into());
    }
    let output_mask = input[OE].possible;
    let variable_direction = input[OE].ones != output_mask;
    let width = u32::BITS - (period - 1).leading_zeros();
    let dir = root.join("build");
    let wrap = if cold { "wrap" } else { "tick" };
    let bank_decl = if cfg.timing.word_implementation.is_default() {
        ",published"
    } else {
        ""
    };
    let mut prologue = format!(
        "module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);\nreg [{}:0] phase; wire {wrap}=(phase=={}'d{});\nreg [31:0] sync1,sync2{bank_decl};\n",
        width - 1,
        width,
        period - 1
    );
    if cold {
        // The reset divider emits an empty early strobe. After one wrap its
        // registered enable is sampled at index two (pio_divider.v).
        prologue.push_str("reg elapsed; always @(posedge time_ref or posedge reset) begin if(reset) elapsed<=0; else if(wrap) elapsed<=1; end\nwire tick=elapsed && phase==2;\n");
    }
    let mut shared_proof = Value::Null;
    let v = if !cfg.timing.word_implementation.is_default() {
        let (cuts, _, _) =
            super::functions::deployment_cuts(&dis, cfg.mode == Mode::TimingEquivalent)?;
        let core = if cfg.timing.word_implementation == crate::timing::WordImplementation::Shared {
            let (core, schedule) = cuts.scheduled_rtl(period, true, cold)?;
            if cfg.mode == Mode::TimingEquivalent {
                let golden = dir.join("sampled_reference.v");
                fs::write(&golden, cuts.reference_rtl(true, cold))?;
                // These are matching hints only. Each port equality is checked
                // on the two independently emitted designs before composition.
                let (_, normalized) = step.graph.normalized();
                let (_, lowered, _) = cuts.circuit_graph();
                let mut boundaries = Vec::new();
                let mut last = (0, 0);
                // A word at a control-flow join is a common dataflow boundary
                // on both implementations. Cutting inside sibling alternatives
                // independently can lose the correlation used by a later MUX.
                let joins: std::collections::BTreeSet<_> =
                    step.retirement_cuts.iter().map(|entry| entry.2).collect();
                for (raw, id) in normalized.into_iter().enumerate() {
                    if raw < last.0 + 12 || (joins.len() >= 4 && !joins.contains(&raw)) {
                        continue;
                    }
                    if let (Some(&physical), Some(net)) = (lowered.get(&id), cuts.nets.get(&id))
                        && physical > last.1
                        && net.variable_mask != 0
                        && !net.inputs.is_empty()
                    {
                        boundaries.push((raw, physical, net.variable_mask));
                        last = (raw, physical);
                    }
                }
                shared_proof = json!({"clocks":schedule["operator_clocks"], "boundaries":boundaries, "retirement_cuts":step.retirement_cuts,
                    "input_mask":cuts.sample_mask(),"reference_sha256":crate::file_hash::sha256(&golden)?,
                    "word_bounds":input.iter().map(|b| [b.ones,b.possible]).collect::<Vec<_>>()});
            }
            fs::write(
                dir.join("schedule.json"),
                serde_json::to_vec_pretty(&schedule)?,
            )?;
            core
        } else {
            cuts.simplified_rtl(true)
        };
        let reads = cuts.sample_mask();
        // A disabled GPIO can still have a visible DATA-bank value. The
        // portable strict interface exports DATA and OE as independent buses.
        let data_mask = if cfg.mode == Mode::TimingEquivalent {
            u32::MAX
        } else {
            output_mask
        };
        format!(
            "{prologue}wire [31:0] d,en;\nalways @(posedge time_ref or posedge reset) if(reset) begin phase<=0; sync1<=0; sync2<=0; end else begin phase<={wrap} ? 0 : phase+1'b1; sync1<=gpio_sample & 32'h{reads:08x}; sync2<=sync1; end\nbio_sampled core(time_ref,reset,tick,sync2,d,en); assign data=d & 32'h{data_mask:08x}; assign oe=reset ? 32'b0 : en; endmodule\n{core}"
        )
    } else {
        let mut v = prologue;
        for &i in &live {
            let name = port(i);
            let raw = format!("stored_{name}");
            writeln!(
                v,
                "reg [31:0] {raw}; wire [31:0] {name}={};",
                input[i].restricted(&raw)
            )?;
        }
        v.push_str(&protocol::instance(&step, "sampled", |i| {
            if i == usize::from(SAMPLE) {
                "sync2".into()
            } else if live.contains(&i) {
                port(i)
            } else {
                "32'b0".into()
            }
        }));
        let direction = if variable_direction || cold {
            writeln!(
                v,
                "reg [31:0] published_oe; always @(posedge time_ref or posedge reset) begin if(reset) published_oe<=32'h{:08x}; else if(tick) published_oe<=pad_oe; end",
                if cold { 0 } else { seed[OE] }
            )?;
            "published_oe".to_owned()
        } else {
            format!("32'h{output_mask:08x}")
        };
        writeln!(
            v,
            "assign data=published & 32'h{output_mask:08x}; assign oe=reset ? 32'b0 : {direction};\nalways @(posedge time_ref or posedge reset) begin if(reset) begin phase<=0; sync1<=0; sync2<=0; published<=32'h{:08x};",
            if cold { 0 } else { seed[DATA] & output_mask }
        )?;
        for &i in &live {
            writeln!(v, "stored_{}<=32'h{:08x};", port(i), seed[i])?;
        }
        writeln!(
            v,
            "end else begin phase<={wrap} ? 0 : phase+1'b1; sync1<={sampled_input}; sync2<=sync1; if(tick) begin published<=pad_data & 32'h{:08x};",
            output_mask
        )?;
        for &i in &live {
            writeln!(v, "stored_{}<=sampled_next_{};", port(i), port(i))?;
        }
        v.push_str("end end end\nendmodule\n");
        v.push_str(&step.verilog());
        v
    };
    let firmware = dir.join("bio_program.bin");
    fs::write(
        &firmware,
        crate::disassembly::image_from_listing(&path)?.bytes,
    )?;
    let transfers = dir.join("gpio_transfers");
    fs::create_dir_all(&transfers)?;
    fs::write(
        transfers.join("transfers.v"),
        boot.verilog() + &step.verilog(),
    )?;
    fs::write(
        transfers.join("gpio_write_rules.v"),
        super::gpio_write_rules()?,
    )?;
    fs::write(
        transfers.join("transfers.json"),
        serde_json::to_vec_pretty(
            &json!({"program_sha256":crate::file_hash::sha256(&path)?,"read_pcs":read_pcs,"quantum_waits":waits,"initial_target":boot.targets}),
        )?,
    )?;
    let map = dir.join("sampled_logic/map");
    fs::create_dir_all(&map)?;
    let exe = std::env::var_os("BIO2RTL_PROOF_YOSYS")
        .map_or_else(|| PathBuf::from("yosys"), PathBuf::from);
    let exe = if exe.components().count() > 1 {
        exe.canonicalize()?
    } else {
        exe
    };
    fs::write(
        map.join("constants.v"),
        invariant_miter(&boot, &step, &live, &input, &seed),
    )?;
    let invariant_time = mapping::yosys(
        &exe,
        &map,
        "constants",
        "read_verilog constants.v\nhierarchy -check -top constants\nproc\nflatten\nopt\ncheck -assert\nsat -verify -prove ok 1\n",
    )?;
    fs::write(map.join("source.v"), v)?;
    fs::write(
        map.join("cells.v"),
        include_str!("../../../tools/bio_reference/tr1um_functional.sv"),
    )?;
    fs::write(
        map.join("map.v"),
        format!(
            "{}\n{}",
            include_str!("../map.v"),
            include_str!("sampled_ff.v")
        ),
    )?;
    let synth = mapping::yosys(
        &exe,
        &map,
        "synthesize",
        "read_verilog source.v\nsynth -flatten -noabc -top sampled_loop\ncheck -assert\nwrite_json primitive.json\n",
    )?;
    let mut pre: Value = serde_json::from_slice(&fs::read(map.join("primitive.json"))?)?;
    let top = &mut pre["modules"]["sampled_loop"];
    let mut q = Vec::new();
    for cell in top["cells"].as_object().ok_or("missing logic")?.values() {
        if cell["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("$_DFF"))
        {
            q.push(
                cell["connections"]["Q"][0]
                    .as_u64()
                    .ok_or("invalid storage Q")?,
            );
        }
    }
    if q.is_empty() {
        return Err("missing sampled storage".into());
    }
    top["ports"]["proof_state"] = json!({"bits":q,"direction":"output"});
    fs::write(map.join("observed.json"), serde_json::to_vec(&pre)?)?;
    // Enable extraction can leave a don't-care on an inactive mux arm.
    // Simplify it only on the physical side; the proof keeps the golden choice free.
    let mapped = mapping::yosys(
        &exe,
        &map,
        "map",
        "read_json observed.json\nrename sampled_loop golden\nwrite_verilog -noattr golden.v\ndesign -reset\nread_json observed.json\nopt_expr -mux_undef t:$_MUX_\nread_verilog -lib cells.v\ntechmap -map map.v\nclean\ncheck -assert\nwrite_verilog -noattr observed.v\nwrite_json technology.json\n",
    )?;
    let mut net: Value = serde_json::from_slice(&fs::read(map.join("technology.json"))?)?;
    let top = &mut net["modules"]["sampled_loop"];
    let cells = top["cells"].as_object().ok_or("missing technology cells")?;
    let (counts, area) = mapping::inventory(cells)?;
    let n_cells = cells.len();
    if counts.get("DFFR") != Some(&q.len()) {
        return Err("storage inventory changed during lowering".into());
    }
    top["ports"]
        .as_object_mut()
        .ok_or("missing ports")?
        .remove("proof_state")
        .ok_or("lost proof observation")?;
    fs::write(map.join("production.json"), serde_json::to_vec(&net)?)?;
    mapping::yosys(
        &exe,
        &map,
        "emit",
        "read_json production.json\nwrite_verilog -noattr mapped.v\ndesign -reset\nread_verilog -lib cells.v\nread_verilog mapped.v\nhierarchy -check -top sampled_loop\nwrite_json mapped.json\n",
    )?;
    let relation = format!(
        "module relation(input time_ref,reset,input [31:0] gpio_sample,output ok); wire [{}:0] a,b; golden g(.reset(reset),.time_ref(time_ref),.gpio_sample(gpio_sample),.data(a[31:0]),.oe(a[63:32]),.proof_state(a[{}:64])); sampled_loop m(.reset(reset),.time_ref(time_ref),.gpio_sample(gpio_sample),.data(b[31:0]),.oe(b[63:32]),.proof_state(b[{}:64])); assign ok=a==b; endmodule\n",
        q.len() + 63,
        q.len() + 63,
        q.len() + 63
    );
    fs::write(map.join("relation.v"), relation)?;
    // Large networks can discharge the same reset/step obligations by
    // exposing corresponding FF rails and comparing their unsliced D cones.
    let factored_proof = if n_cells >= 4096 {
        super::mapped_step::prove(
            &exe,
            &map,
            pre,
            serde_json::from_slice(&fs::read(map.join("technology.json"))?)?,
        )?
    } else {
        None
    };
    let factored = factored_proof.is_some();
    let proof = if let Some(proof) = factored_proof {
        proof
    } else {
        mapping::yosys(
            &exe,
            &map,
            "induction",
            "read_verilog golden.v\nsetundef -anyseq golden\nread_verilog cells.v observed.v relation.v\nhierarchy -check -top relation\nproc\nflatten\nasync2sync\nopt\ncheck -assert\nsat -seq 2 -set-at 1 reset 1 -prove-skip 1 -prove ok 1 -verify\nsat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -verify\n",
        )?
    };
    let net: Value = serde_json::from_slice(&fs::read(map.join("mapped.json"))?)?;
    let (n, path) = build::publish(
        root,
        cfg,
        &map,
        &net["modules"]["sampled_loop"],
        output_mask,
        &exe,
        "quantum_sampled",
    )?;
    let rec = json!({"source_sha256":crate::file_hash::sha256(&map.join("source.v"))?,"shared":shared_proof,"status":"PASS","mode":cfg.mode.name(),"firmware_sha256":crate::file_hash::sha256(&firmware)?,"primitive_sha256":crate::file_hash::sha256(&map.join("primitive.json"))?,"transfer_sha256":crate::file_hash::sha256(&transfers.join("transfers.v"))?,"scope":"All retained flip-flops and pad bits of the synthesized sampled model and mapped TR-1um circuit, reset base and arbitrary one-clock induction step. Independent official CPU timing remains open.","sampled_divider_restart":cold,"reset_interface":if cold {"Last active reset edge coincides with the official integer divider restart. Previously released/zero pads, sync enabled, core zero selected and zero staged pads at the empty early snap. First functional snap Q+3 rising edges later. Initial live words are the decoded boot projection. Host reachability is a separate obligation."} else {"Active-high external reset. On release divider phase, input synchronizers, pending output and live register values start at the specified initialized boundary."},"official_bio":"NOT_PROVED","wait_pc":wait,"quantum_wait_pcs":waits,"epochs":epochs.as_ref().map(|e|e.record()),"sample_pc":read,"retired_per_period":step.end.longest,"period_clocks":period,"reference_clock_hz":cfg.timing.bio_clock_hz,"seed":seed,"live":live,"sampled_output_enable":if variable_direction {None} else {Some(seed[OE])},"may_drive_mask":output_mask,"initial_drive_mask":seed[OE],"stored_bits":q.len(),"total_cells":n,"by_type":counts,"area_um2":area,"known_bit_proof_seconds":invariant_time,"synthesis_seconds":synth,"map_seconds":mapped,"mapped_proof_seconds":proof,"mapped_induction":if factored {"all FF rails, verified async reset and positive clock, arbitrary-state D/enable and pad SAT"}else{"two-edge SAT"},"physical_verilog_sha256":crate::file_hash::sha256(&path)?,"mapped_verilog_sha256":crate::file_hash::sha256(&map.join("mapped.v"))?});
    for name in ["sampled_proof.json", "SELECTED_PHYSICAL_MAP_PROOF.json"] {
        fs::write(dir.join(name), serde_json::to_vec_pretty(&rec)?)?;
    }
    fs::write(
        dir.join("stage7_declarative_mapper_report.json"),
        serde_json::to_vec_pretty(
            &json!({"status":"PASS","total_cells":n,"area_um2":area,"dffr":q.len()}),
        )?,
    )?;
    Ok(())
}
