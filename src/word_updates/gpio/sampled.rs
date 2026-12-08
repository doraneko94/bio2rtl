//! Compile an acyclic, single-sample Quantum loop from its decoded transfers.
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
    let s = &cfg.timing;
    if cfg.mode != Mode::TimingEquivalent
        || cfg.physical_support
        || s.bio_clock_hz.is_none()
        || s.quantum_divider_raw
            .is_none_or(|q| q & 0xffff != 0 || q >> 16 < 2)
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
    v += &protocol::instance(step, "original", port);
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
        "{v}assign ok=({basis}) && (!({}) || (({}) && ({equal}))); endmodule\n{}{}",
        member(""),
        member("original_next_"),
        boot.verilog(),
        step.verilog()
    )
}

pub(crate) fn compile(root: &Path, cfg: &Project) -> Result<()> {
    profile(cfg)?;
    let path = project::workspace_dis(root)?;
    let dis = crate::disassembly::parse(&fs::read_to_string(&path)?)?;
    let p = Program::sampled(&dis)?;
    let (Some(&read), Some(wait)) = (p.reads.first(), p.barriers.first()) else {
        return Err("UNSUPPORTED: expected a reachable Quantum wait and GPIO read".into());
    };
    if p.barriers.len() != 1 {
        return Err("UNSUPPORTED: expected a single reachable Quantum wait".into());
    }
    if read == 0
        || p.reads.len() != 1
        || p.code
            .iter()
            .any(|(pc, b)| pc != wait && b.successors.contains(&read))
        || p.code[wait].successors != [read]
        || !p.sorted(read)?.contains(wait)
        || !p.sorted(0)?.contains(wait)
    {
        return Err(
            "UNSUPPORTED: each path to the single sample must execute the same wait".into(),
        );
    }
    let boot = segment(&p, 0)?;
    let step = segment(&p, read)?;
    let period = cfg.timing.quantum_divider_raw.unwrap() >> 16;
    if step.end.longest >= period as usize {
        return Err(
            "UNSUPPORTED: the sample period cannot accommodate the retired instructions".into(),
        );
    }
    let mut live = protocol::live_at_reads(&p)[&read].clone();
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
    let output_mask = input[OE].possible;
    let variable_direction = input[OE].ones != output_mask;
    let width = u32::BITS - (period - 1).leading_zeros();
    let mut v = format!(
        "module sampled_loop(input reset,time_ref,input [31:0] gpio_sample,output [31:0] data,oe);\nreg [{}:0] phase; wire tick=(phase=={}'d{});\nreg [31:0] sync1,sync2,published;\n",
        width - 1,
        width,
        period - 1
    );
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
    let direction = if variable_direction {
        writeln!(
            v,
            "reg [31:0] published_oe; always @(posedge time_ref or posedge reset) begin if(reset) published_oe<=32'h{:08x}; else if(tick) published_oe<=pad_oe; end",
            seed[OE]
        )?;
        "published_oe".to_owned()
    } else {
        format!("32'h{output_mask:08x}")
    };
    writeln!(
        v,
        "assign data=published & 32'h{output_mask:08x}; assign oe=reset ? 32'b0 : {direction};\nalways @(posedge time_ref or posedge reset) begin if(reset) begin phase<=0; sync1<=0; sync2<=0; published<=32'h{:08x};",
        seed[DATA] & output_mask
    )?;
    for &i in &live {
        writeln!(v, "stored_{}<=32'h{:08x};", port(i), seed[i])?;
    }
    writeln!(
        v,
        "end else begin phase<=tick ? 0 : phase+1'b1; sync1<=gpio_sample; sync2<=sync1; if(tick) begin published<=pad_data & 32'h{:08x};",
        output_mask
    )?;
    for &i in &live {
        writeln!(v, "stored_{}<=sampled_next_{};", port(i), port(i))?;
    }
    v.push_str("end end end\nendmodule\n");
    v.push_str(&step.verilog());
    let dir = root.join("build");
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
            &json!({"program_sha256":crate::file_hash::sha256(&path)?,"read_pcs":p.reads,"quantum_waits":p.barriers,"initial_target":boot.targets}),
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
    let mapped = mapping::yosys(
        &exe,
        &map,
        "map",
        "read_json observed.json\nrename sampled_loop golden\nwrite_verilog -noattr golden.v\ndesign -reset\nread_json observed.json\nread_verilog -lib cells.v\ntechmap -map map.v\nclean\ncheck -assert\nwrite_verilog -noattr observed.v\nwrite_json technology.json\n",
    )?;
    let mut net: Value = serde_json::from_slice(&fs::read(map.join("technology.json"))?)?;
    let top = &mut net["modules"]["sampled_loop"];
    let cells = top["cells"].as_object().ok_or("missing technology cells")?;
    let (counts, area) = mapping::inventory(cells)?;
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
    let proof = mapping::yosys(
        &exe,
        &map,
        "induction",
        "read_verilog golden.v cells.v observed.v relation.v\nhierarchy -check -top relation\nproc\nflatten\nasync2sync\nopt\ncheck -assert\nsat -seq 2 -set-at 1 reset 1 -prove-skip 1 -prove ok 1 -verify\nsat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -verify\n",
    )?;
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
    let rec = json!({"status":"PASS","mode":"timing-equivalent","firmware_sha256":crate::file_hash::sha256(&firmware)?,"primitive_sha256":crate::file_hash::sha256(&map.join("primitive.json"))?,"transfer_sha256":crate::file_hash::sha256(&transfers.join("transfers.v"))?,"scope":"All retained flip-flops and pad bits of the synthesized sampled model and mapped TR-1um circuit, reset base and arbitrary one-clock induction step. Independent official CPU timing remains open.","reset_interface":"Active-high external reset. On release divider phase, input synchronizers, pending output and live register values start at the specified initialized boundary.","official_bio":"NOT_PROVED","wait_pc":wait,"sample_pc":read,"retired_per_period":step.end.longest,"period_clocks":period,"reference_clock_hz":cfg.timing.bio_clock_hz,"seed":seed,"live":live,"sampled_output_enable":if variable_direction {None} else {Some(seed[OE])},"may_drive_mask":output_mask,"initial_drive_mask":seed[OE],"stored_bits":q.len(),"total_cells":n,"by_type":counts,"area_um2":area,"known_bit_proof_seconds":invariant_time,"synthesis_seconds":synth,"map_seconds":mapped,"mapped_proof_seconds":proof,"physical_verilog_sha256":crate::file_hash::sha256(&path)?,"mapped_verilog_sha256":crate::file_hash::sha256(&map.join("mapped.v"))?});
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
