//! Compose the instruction transformers checked against the official CPU up to
//! the next physical GPIO read, then compare with the production segment.
mod input_cases;
mod portable;
mod reset;
mod sampled;
mod schedule;
mod shared;
mod transfer_cut;
mod word_boundary;
use bio2rtl::{disassembly::image_from_listing, file_hash::sha256};
use clap::Parser;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
struct Args {
    cpu: PathBuf,
    published: PathBuf,
    listing: PathBuf,
    firmware: PathBuf,
    output: PathBuf,
    /// Output directory of the pinned GPIO input and output cone proofs.
    #[arg(long)]
    peripherals: PathBuf,
    /// Independent all-bit checker result for the physical netlist.
    #[arg(long)]
    pin_proof: Option<PathBuf>,
    /// Prove the portable clocked RTL against decoded transfers and the pad schedule.
    #[arg(long, conflicts_with = "pin_proof")]
    portable_pins: bool,
    /// Final scalar TR-1um Verilog exported by the normal CLI.
    #[arg(long)]
    physical: PathBuf,
    #[arg(long, default_value = "yosys")]
    yosys: PathBuf,
}
#[derive(Deserialize)]
struct Rule {
    word: u32,
    bytes: usize,
    rule: String,
}
#[derive(Deserialize)]
struct Site {
    word: u32,
    rd: u8,
    source1: u8,
    source2: u8,
}
#[derive(Deserialize)]
struct Rules {
    included: Vec<Rule>,
    sites: BTreeMap<u32, Site>,
}
#[derive(Deserialize)]
struct Exit {
    to: u32,
    clocks: usize,
    #[serde(default)]
    write_clocks: Vec<usize>,
}
#[derive(Deserialize)]
struct Proof {
    status: String,
    evidence: Value,
    image_access: Value,
    data_refinement: Value,
    gpio_sampling: Value,
    cutpoints: BTreeMap<u32, Vec<u8>>,
    cutpoint_q_order: Vec<u64>,
    edges: BTreeMap<u32, Vec<Exit>>,
}
type Edges = BTreeMap<u32, BTreeSet<u32>>;

fn visit(
    pc: u32,
    reads: &BTreeSet<u32>,
    edges: &Edges,
    order: &mut Vec<u32>,
    active: &mut BTreeSet<u32>,
    done: &mut BTreeSet<u32>,
) -> Result<()> {
    if done.contains(&pc) {
        return Ok(());
    }
    if !active.insert(pc) {
        return Err("loop without a new sample".into());
    }
    for next in edges.get(&pc).ok_or("unproved CPU entry")? {
        if !reads.contains(next) {
            visit(*next, reads, edges, order, active, done)?;
        }
    }
    active.remove(&pc);
    done.insert(pc);
    order.push(pc);
    Ok(())
}

fn port(i: u8) -> String {
    match i {
        16 => "pad_data".into(),
        17 => "pad_oe".into(),
        18 => "gpio_mask".into(),
        _ => format!("x{i}"),
    }
}
// Slots are the 15 real GPRs, GPIO data, OE and mask in that order.
fn slot(state: &str, i: u8) -> String {
    format!("{state}[{}+:32]", (usize::from(i) - 1) * 32)
}
fn operand(state: &str, r: u8) -> Result<String> {
    match r {
        0 | 63 => Ok("32'b0".into()),
        1..=15 => Ok(slot(state, r)),
        21 => Ok("sampled".into()),
        26 => Ok(slot(state, 18)),
        _ => Err(format!("unsupported physical operand x{r}").into()),
    }
}
struct Incoming {
    guard: String,
    state: String,
    changes: String,
}
// A disabled instruction cannot contribute a terminal or successor guard.
// Its data is a don't-care. Preserve unconditionally known word identities
// down straight-line paths instead of gating all 576 bits at every PC.
fn select(incoming: &[Incoming], f: impl Fn(&Incoming) -> &String) -> Result<String> {
    let (last, rest) = incoming.split_last().ok_or("missing predecessor")?;
    Ok(rest.iter().rev().fold(f(last).clone(), |tail, i| {
        format!("{} ? {} : {tail}", i.guard, f(i))
    }))
}
#[derive(Deserialize)]
struct EpochRelation {
    phase_word: u8,
    live_by_entry: BTreeMap<u32, BTreeSet<u8>>,
}

fn segment(
    start: u32,
    cuts: &[(u32, usize, usize)],
    reads: &BTreeSet<u32>,
    edges: &Edges,
    sites: &BTreeMap<u32, Site>,
    controller: Option<(&EpochRelation, u32)>,
) -> Result<String> {
    let mut topo = Vec::new();
    visit(
        start,
        reads,
        edges,
        &mut topo,
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )?;
    let mut v = format!(
        "module segment_{start}(input [575:0] initial_words,unrelated_words,input [31:0] sampled,output ok);\n"
    );
    let mut pending = cuts.iter().enumerate().peekable();
    let width = cuts.len() * 32;
    if width > 0 {
        v = v.replace(
            "output ok);",
            &format!(
                "input [{}:0] cut_inputs,output ok); wire [{}:0] compared;",
                width - 1,
                width - 1
            ),
        );
    }
    let mut arrivals = BTreeMap::from([(
        start,
        vec![Incoming {
            guard: "1'b1".into(),
            state: "initial_words".into(),
            changes: "32'd0".into(),
        }],
    )]);
    let mut checks = Vec::new();
    let mut terminals = Vec::new();
    for pc in topo.into_iter().rev() {
        let at = sites.get(&pc).ok_or("missing instruction rule")?;
        let incoming = arrivals.remove(&pc).ok_or("disconnected PC")?;
        let s = format!("s{pc}");
        let enabled = incoming
            .iter()
            .map(|i| i.guard.as_str())
            .collect::<Vec<_>>()
            .join(" | ");
        let incoming_state = select(&incoming, |i| &i.state)?;
        let state = if let Some(&(lane, &(at, r, _))) = pending.peek()
            && at == pc
        {
            if !(1..=15).contains(&r) {
                return Err("invalid word correspondence".into());
            }
            let lo = (r - 1) * 32;
            let bit = lane * 32;
            writeln!(v, "wire [575:0] before{pc}={incoming_state};")?;
            // A bypassed instruction has no architectural input register at
            // this PC. Instantiate each fresh cut with its uncut DAG value:
            // reached PCs prove the same value, and all terminal states,
            // guards and pad changes are still checked for arbitrary cuts.
            checks.push(format!(
                "(!use{pc} || before{pc}[{lo}+:32]==compared[{bit}+:32])"
            ));
            pending.next();
            let low = if lo > 0 {
                format!(",before{pc}[{}:0]", lo - 1)
            } else {
                String::new()
            };
            format!("{{before{pc}[575:{}],cut_inputs[{bit}+:32]{low}}}", lo + 32)
        } else {
            incoming_state
        };
        writeln!(
            v,
            "wire use{pc}={enabled}; wire [575:0] {s}={},t{pc}; wire [31:0] old_count{pc}={};",
            state,
            select(&incoming, |i| &i.changes)?
        )?;
        writeln!(
            v,
            "wire [31:0] d{pc},offset{pc},data{pc},oe{pc},mask{pc}; wire [5:0] rd{pc},a{pc},b{pc};"
        )?;
        writeln!(
            v,
            "word_{:08x} insn{pc}({}, {},rd{pc},a{pc},b{pc},d{pc},offset{pc});",
            at.word,
            operand(&s, at.source1)?,
            operand(&s, at.source2)?
        )?;
        // The separate pad_hold lemma proves the identity for every data word
        // and every non-pad destination. The per-site rule still checks rd.
        let pad_write = (21..=26).contains(&at.rd);
        if pad_write {
            writeln!(
                v,
                "gpio_write_rules pad{pc}({}, {}, {},d{pc},rd{pc},1'b1,data{pc},oe{pc},mask{pc});",
                slot(&s, 16),
                slot(&s, 17),
                slot(&s, 18)
            )?;
        } else {
            writeln!(
                v,
                "assign {{mask{pc},oe{pc},data{pc}}}={{{},{},{}}};",
                slot(&s, 18),
                slot(&s, 17),
                slot(&s, 16)
            )?;
        }
        if !matches!(at.rd,0..=15|21..=26)
            && !(at.rd == 20 && bio2rtl::disassembly::is_quantum_write(at.word, 4))
        {
            return Err("unsupported destination".into());
        }
        let mut next = vec![format!("mask{pc}"), format!("oe{pc}"), format!("data{pc}")];
        for r in (1..=15).rev() {
            next.push(if r == at.rd {
                format!("d{pc}")
            } else {
                slot(&s, r)
            });
        }
        writeln!(v, "assign t{pc}={{{}}};", next.join(","))?;
        if pad_write {
            writeln!(
                v,
                "wire changed{pc}=(oe{pc}!={oe}) || (|( (data{pc}^{data}) & {oe} )); wire [31:0] count{pc}=old_count{pc}+changed{pc};",
                oe = slot(&s, 17),
                data = slot(&s, 16)
            )?;
        } else {
            writeln!(v, "wire [31:0] count{pc}=old_count{pc};")?;
        }
        let mut covered = Vec::new();
        for to in &edges[&pc] {
            let guard = format!("via_{pc}_{to}");
            writeln!(
                v,
                "wire {guard}=use{pc} && (32'd{pc}+offset{pc}==32'd{to});"
            )?;
            covered.push(guard.clone());
            let next = Incoming {
                guard: if edges[&pc].len() == 1 {
                    format!("use{pc}")
                } else {
                    guard
                },
                state: format!("t{pc}"),
                changes: format!("count{pc}"),
            };
            if reads.contains(to) {
                terminals.push((*to, next))
            } else {
                arrivals.entry(*to).or_default().push(next)
            }
        }
        if covered.is_empty() {
            return Err("missing CPU exit".into());
        }
        checks.push(format!(
            "(!use{pc} || (({}) && rd{pc}==6'd{} && a{pc}==6'd{} && b{pc}==6'd{}))",
            covered.join(" | "),
            at.rd,
            at.source1,
            at.source2
        ));
    }
    if terminals.is_empty() || !arrivals.is_empty() {
        return Err("no complete cutpoint path".into());
    }
    if pending.next().is_some() {
        return Err("non-topological retirement cut".into());
    }
    let mut pins = vec![
        ".gpio_sample(sampled)".into(),
        ".changes(changes)".into(),
        ".covered(covered)".into(),
        ".next_pc(next_pc)".into(),
    ];
    if width > 0 {
        pins.extend([
            ".cut_inputs(cut_inputs)".into(),
            ".cut_outputs(compared)".into(),
        ]);
    }
    for i in 1..=18 {
        let arg = match controller {
            Some((relation, _)) if start != 0 && i == relation.phase_word => format!("32'd{start}"),
            Some((relation, _))
                if start != 0 && i < 16 && !relation.live_by_entry[&start].contains(&i) =>
            {
                slot("unrelated_words", i)
            }
            _ => slot("initial_words", i),
        };
        pins.extend([
            format!(".{}({arg})", port(i)),
            format!(".next_{}({})", port(i), slot("observed", i)),
        ]);
    }
    let module = controller
        .filter(|_| start != 0)
        .map_or(start, |(_, first)| first);
    writeln!(
        v,
        "wire [575:0] observed; wire [31:0] changes,covered,next_pc; sample_{module:x} compiled({});",
        pins.join(",")
    )?;
    let guards = terminals
        .iter()
        .map(|(_, i)| i.guard.as_str())
        .collect::<Vec<_>>();
    writeln!(
        v,
        "wire [{}:0] exits={{{}}};",
        guards.len() - 1,
        guards.join(",")
    )?;
    checks.push("(exits!=0 && (exits & (exits-1'b1))==0 && covered==32'd1)".into());
    for (to, i) in terminals {
        if let Some((_, first)) = controller
            && start == 0
            && to != first
        {
            return Err("boot may enter a different epoch".into());
        }
        let state_match = if let Some((relation, _)) = controller {
            let mut terms = vec![format!(
                "{}==32'd{to}",
                slot("observed", relation.phase_word)
            )];
            for r in relation.live_by_entry[&to].iter().copied().chain(16..=18) {
                terms.push(format!("{}=={}", slot("observed", r), slot(&i.state, r)));
            }
            terms.join(" && ")
        } else {
            format!("observed=={}", i.state)
        };
        checks.push(format!(
            "(!{} || (next_pc==32'd{to} && ({state_match}) && changes=={}))",
            i.guard, i.changes
        ));
    }
    writeln!(v, "assign ok={}; endmodule", checks.join(" && "))?;
    Ok(v)
}
fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn prove_segments(
    a: &Args,
    mut verilog: String,
    reads: &BTreeSet<u32>,
    edges: &Edges,
    sites: &BTreeMap<u32, Site>,
) -> Result<(PathBuf, Vec<u32>)> {
    verilog.push_str("module pad_hold(input [31:0] d,oe,mask,value,input [5:0] rd,output ok); wire [31:0] nd,ne,nm; gpio_write_rules rule(d,oe,mask,value,rd,1'b1,nd,ne,nm); assign ok=(rd>=21 && rd<=26) || {d,oe,mask}=={nd,ne,nm}; endmodule\n");
    let mut ys = String::from(
        "read_verilog composed.v\nhierarchy -check -top pad_hold\nproc\nflatten\nopt\nsat -verify -prove ok 1\n",
    );
    let stages = std::iter::once(0)
        .chain(reads.iter().copied())
        .collect::<Vec<_>>();
    let mut word_queries = Vec::new();
    let mut case_queries = Vec::new();
    let split = input_cases::signals(sites);
    let record = a.published.join("sampled_proof.json");
    let record = if record.is_file() {
        read(&record)?
    } else {
        Value::Null
    };
    let controller: Option<EpochRelation> = serde_json::from_value(record["epochs"].clone())?;
    let first = record["sample_pc"].as_u64().unwrap_or(0) as u32;
    if let Some(rel) = &controller
        && (!(1..=15).contains(&rel.phase_word)
            || rel.live_by_entry.keys().copied().collect::<BTreeSet<_>>() != *reads
            || !reads.contains(&first)
            || rel
                .live_by_entry
                .values()
                .flatten()
                .any(|r| *r == rel.phase_word || !(1..=15).contains(r)))
    {
        return Err("invalid epoch state relation".into());
    }
    let solver_z3 = word_boundary::solver(&a.yosys);
    for start in &stages {
        let mut cuts: Vec<(u32, usize, usize)> = Vec::new();
        if record["sample_pc"] == *start
            && let Some(hints) = record["shared"]["retirement_cuts"].as_array()
            && hints.len() >= 4
        {
            cuts = serde_json::from_value(Value::Array(hints.clone()))?;
            let signature = format!("module sample_{start:x}(");
            let begin = verilog
                .find(&signature)
                .ok_or("missing transfer for retirement cuts")?;
            let end = begin
                + verilog[begin..]
                    .find("endmodule")
                    .ok_or("truncated word transfer")?
                + 9;
            let nodes: Vec<_> = cuts.iter().map(|&(_, _, n)| (n, n, u32::MAX)).collect();
            let modified = word_boundary::instrument(&verilog[begin..end], &nodes, false)?;
            verilog.replace_range(begin..end, &modified);
        }
        verilog += &segment(
            *start,
            &cuts,
            reads,
            edges,
            sites,
            controller.as_ref().map(|rel| (rel, first)),
        )?;
        let goal = if !cuts.is_empty()
            && !split.is_empty()
            && cuts
                .iter()
                .any(|&(pc, _, _)| input_cases::bypassed(*start, reads, edges, pc))
        {
            case_queries.push((format!("segment_{start}"), cuts.len() * 32));
            String::new()
        } else if !cuts.is_empty() && solver_z3.is_some() {
            let name = format!("segment_{start}");
            word_queries.push(name.clone());
            format!("write_smt2 {name}.smt2")
        } else {
            "sat -prove ok 1 -verify".into()
        };
        writeln!(
            ys,
            "design -reset\nread_verilog composed.v\nhierarchy -check -top segment_{start}\nproc\nflatten\nopt\ncheck -assert\n{goal}"
        )?;
    }
    fs::write(a.output.join("composed.v"), verilog)?;
    fs::write(a.output.join("proof.ys"), ys)?;
    let solver = if a.yosys.components().count() > 1 {
        a.yosys.canonicalize()?
    } else {
        a.yosys.clone()
    };
    let log = fs::File::create(a.output.join("proof.log"))?;
    if !Command::new(&solver)
        .current_dir(&a.output)
        .args(["-Q", "-s", "proof.ys"])
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?
        .success()
    {
        return Err("segment refinement proof failed".into());
    }
    if let Some(z3) = solver_z3 {
        for top in word_queries {
            if word_boundary::query(&z3, &a.output, &top, &top)? != "unsat" {
                return Err("unproved retirement instruction/word cut".into());
            }
        }
    }
    for (top, width) in case_queries {
        input_cases::prove(&a.output, &solver, &top, &split, width)?;
    }
    Ok((solver, stages))
}
fn main() -> Result<()> {
    let a = Args::parse();
    fs::create_dir_all(&a.output)?;
    let out = a.output.join("result.json");
    fs::write(&out, "{\"status\":\"INCOMPLETE\"}\n")?;
    let rules_path = a.cpu.join("rules/retirement_words.json");
    let rules: Rules = serde_json::from_slice(&fs::read(&rules_path)?)?;
    let proof: Proof = serde_json::from_slice(&fs::read(a.cpu.join("result.json"))?)?;
    let transfer_dir = a.published.join("gpio_transfers");
    let summary = read(&transfer_dir.join("transfers.json"))?;
    let image = fs::read(&a.firmware)?;
    let load = read(&a.cpu.join("load.json"))?;
    let bank = a.cpu.join("imem.bin");
    if proof.status != "PASS"
        || proof.image_access["status"] != "PASS"
        || proof.data_refinement["status"] != "PASS"
        || proof.data_refinement["proved_instruction_boundaries"] != proof.edges.len()
        || proof.evidence["rules_sha256"] != sha256(&rules_path)?
        || proof.evidence["scalar_sha256"] != sha256(&a.cpu.join("scalar.json"))?
        || image_from_listing(&a.listing)?.bytes != image
        || !fs::read(&bank)?.starts_with(&image)
        || proof.image_access["loaded_bytes"] != fs::metadata(&bank)?.len()
        || proof.evidence["image_sha256"] != sha256(&bank)?
        || load["image"]["sha256"] != sha256(&bank)?
        || load["program"]["sha256"] != sha256(&a.firmware)?
        || summary["program_sha256"] != sha256(&a.listing)?
    {
        return Err("unverified or mismatched CPU/firmware/transfer evidence".into());
    }
    let reads = rules
        .sites
        .iter()
        .filter(|(pc, s)| proof.edges.contains_key(pc) && [s.source1, s.source2].contains(&21))
        .map(|(pc, _)| *pc)
        .collect::<BTreeSet<_>>();
    let expected: BTreeSet<u32> = serde_json::from_value(summary["read_pcs"].clone())?;
    if reads != expected || reads.is_empty() || reads.contains(&0) {
        return Err("different sample boundaries".into());
    }
    let edges = proof
        .edges
        .iter()
        .map(|(pc, e)| (*pc, e.iter().map(|exit| exit.to).collect()))
        .collect::<Edges>();
    let mut verilog = String::new();
    let mut widths = BTreeMap::new();
    for r in rules.included {
        if !matches!(r.bytes, 2 | 4) || widths.insert(r.word, r.bytes).is_some() {
            return Err("ambiguous word rule".into());
        }
        verilog.push_str(&r.rule.replacen(
            "module oracle ",
            &format!("module word_{:08x} ", r.word),
            1,
        ));
    }
    for pc in edges.keys() {
        let w = rules.sites.get(pc).ok_or("missing covered word")?.word;
        let bytes = *widths.get(&w).ok_or("missing CPU oracle")?;
        let at = *pc as usize;
        if image.get(at..at + bytes) != Some(&w.to_le_bytes()[..bytes]) {
            return Err("CPU rule differs from executable".into());
        }
    }
    for p in ["gpio_write_rules.v", "transfers.v"] {
        verilog += &fs::read_to_string(transfer_dir.join(p))?;
    }
    let gpio_rules = transfer_dir.join("gpio_write_rules.v");
    if summary.get("quantum_waits").is_some() {
        let budget = sampled::budget(&a, &proof, &rules.sites, &edges)?;
        // One arbitrary synchronized word per epoch. The segment still executes
        // every operand instruction, including reads on conditional paths.
        let waits: BTreeSet<u32> = serde_json::from_value(summary["quantum_waits"].clone())?;
        let entries = budget.entries();
        if waits != budget.waits() || !reads.iter().all(|pc| budget.contains_read(*pc)) {
            return Err("GPIO operand outside the proved frozen interval".into());
        }
        prove_segments(&a, verilog, &entries, &edges, &rules.sites)?;
        return sampled::finish(
            &a,
            &proof,
            &rules.sites,
            &reads,
            &edges,
            &gpio_rules,
            &load,
            budget,
        );
    }
    let inputs = read(&a.peripherals.join("gpio-sampling/result.json"))?;
    let outputs = read(&a.peripherals.join("gpio-writes/result.json"))?;
    let pin = read(a.pin_proof.as_ref().ok_or("missing physical pin proof")?)?;
    let mapped_dir = transfer_dir.join("handshake");
    let control = read(&mapped_dir.join("result.json"))?;
    let mapped = &control["mapped_event_circuit"];
    let export = read(&a.published.join("SELECTED_PHYSICAL_MAP_PROOF.json"))?;
    let map_hash = sha256(&mapped_dir.join("mapped.v"))?;
    let physical_hash = sha256(&a.physical)?;
    let bounds = &proof.gpio_sampling["max_clocks_until_next_read_by_read_pc"];
    if inputs["status"] != "PASS"
        || inputs["bits"] != 32
        || outputs["status"] != "PASS"
        || outputs["gpr_write_and_hold"] != "PASS"
        || outputs["gpr_words"] != 15
        || sha256(&gpio_rules)? != sha256(&a.peripherals.join("gpio-writes/rules.v"))?
        || pin["status"] != "PASS"
        || pin["settled_release_oe_and_idle_payload_independence"] != "PASS"
        || pin["mapped_sha256"] != map_hash
        || pin["request_gpio"] != control["request"]
        || pin["storage_cells"] != mapped["stored_bits"]
        || mapped["status"] != "PASS"
        || mapped["verilog_sha256"] != map_hash
        || control["control_and_connection"] != "PASS"
        || export["status"] != "PASS"
        || export["physical_verilog_sha256"] != physical_hash
        || export["mapped_verilog_sha256"] != map_hash
        || proof.gpio_sampling["first_read_from_effective_reset"]
            .as_u64()
            .is_none()
        || reads
            .iter()
            .any(|pc| bounds[pc.to_string()].as_u64().is_none_or(|v| v == 0))
    {
        return Err("incompatible GPIO, control, progress or mapped proof".into());
    }
    let (solver, stages) = prove_segments(&a, verilog, &reads, &edges, &rules.sites)?;
    let reset = reset::prove(&a.cpu, &a.output, &solver, &proof)?;
    let transport = schedule::prove()?;
    let initial = json!({
        "ready_pc":summary["segments"][0]["targets"][0],"live_words":control["live_words"],
        "values":control["initial"],"request_gpio":control["request"],"ack_gpio":control["ack"],
        "scope":"Initialized official program at its ready boundary and settled pins; corresponding mapped storage after reset release, synchronized request Low, no pending handshake, correct immutable image, other cores quiet, no further host configuration, input synchronization on and Quantum output snap off. GPR indices 1..15, pad data/OE/mask at indices 16..18; only live slots constrain the relation."
    });
    let result = json!({"status":"PASS","levels":{"L1":"PASS","L2":"PASS","L3":"PASS","L4":"UNKNOWN"},
        "mode":"event-equivalent","initialized_relation":initial,
        "tr1um":{"cells":mapped["cells"],"area_um2":mapped["area_um2"]},"transport":transport,"reset_to_first_fetch":reset,
        "inputs":{"peripheral_read":sha256(&a.peripherals.join("gpio-sampling/result.json"))?,
            "peripheral_write":sha256(&a.peripherals.join("gpio-writes/result.json"))?,
            "decoded_control_and_gate_induction":sha256(&mapped_dir.join("result.json"))?,
            "published_netlist_proof":sha256(&a.published.join("SELECTED_PHYSICAL_MAP_PROOF.json"))?,
            "independent_pin_proof":sha256(a.pin_proof.as_ref().ok_or("missing physical pin proof")?)?},
        "physical_verilog_sha256":physical_hash,"mapped_gpio_verilog_sha256":map_hash,
        "control_clock_bounds":proof.gpio_sampling,"whole_program":"NOT_PROVED","composition":"Retired official CPU instruction rules and checked GPIO writes to compiled polling segments, all 15 GPRs, data, OE, mask, observed pad changes and next PC for all 32-bit samples. Conditional on reaching the CPU proof's initial boundary and supplying the physical register/pad semantics.","starts":stages,"proved_sites":edges.len(),"cpu_proof_sha256":sha256(&a.cpu.join("result.json"))?,"transfers_sha256":sha256(&transfer_dir.join("transfers.v"))?,"gpio_rules_sha256":sha256(&transfer_dir.join("gpio_write_rules.v"))?,"firmware_sha256":sha256(&a.firmware)?,"load":load["layout"],"whole_startup":"NOT_PROVED"});
    fs::write(out, serde_json::to_string_pretty(&result)? + "\n")?;
    Ok(())
}
