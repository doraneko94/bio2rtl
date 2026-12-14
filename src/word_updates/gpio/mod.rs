//! One acyclic transfer from reset or a GPIO read up to (excluding) the
//! next GPIO read. Merge incoming paths symbolically, including pad effects.
mod bounded;
pub(crate) mod build;
mod circuit;
mod cone;
pub(crate) mod cuts;
mod cuts_sv;
mod epochs;
mod mapped_step;
pub(crate) mod periodic;
pub(crate) mod profile;
mod schedule;
pub(crate) use cone::WordKernel;
pub(crate) mod functions;
mod protocol;
mod retirement;
pub(crate) mod sampled;
mod wait_phase;
use super::{Action, Block, Expr, Graph, Operand, Result, evaluate, machine, successors};
use crate::disassembly::Disassembly;
use clap::Parser;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt::Write,
    fs,
    path::PathBuf,
};

pub(crate) const DATA: usize = 16;
const OE: usize = 17;
const MASK: usize = 18;
const SAMPLE: u8 = 19;
const WORDS: usize = 19;
fn port(i: usize) -> String {
    match i {
        DATA => "pad_data".into(),
        OE => "pad_oe".into(),
        MASK => "gpio_mask".into(),
        19 => "gpio_sample".into(),
        _ => format!("x{i}"),
    }
}
#[derive(Clone)]
struct State {
    words: [usize; WORDS],
    changes: usize,
    enable: usize,
    longest: usize,
}
fn join(g: &mut Graph, old: &mut State, new: &State) {
    for (a, b) in old.words.iter_mut().zip(new.words) {
        *a = g.select(new.enable, b, *a);
    }
    old.changes = g.select(new.enable, new.changes, old.changes);
    old.enable = g.op("either", old.enable, new.enable);
    old.longest = old.longest.max(new.longest);
}
struct Program {
    code: BTreeMap<u64, Block>,
    reads: BTreeSet<u64>,
    barriers: BTreeSet<u64>,
    implicit_waits: BTreeSet<u64>,
    code_end: u32,
}
impl Program {
    fn new(dis: &Disassembly) -> Result<Self> {
        Self::from_image(dis, false)
    }
    fn sampled(dis: &Disassembly) -> Result<Self> {
        Self::from_image(dis, true)
    }
    fn from_image(dis: &Disassembly, sampled: bool) -> Result<Self> {
        let mut barriers = BTreeSet::new();
        let mut implicit_waits = BTreeSet::new();
        let image: BTreeMap<_, _> = dis.instructions.iter().map(|i| (i.address, i)).collect();
        let unchanged = crate::timing::reset_event_mask_preserved(dis);
        let mut code = BTreeMap::new();
        let mut reads = BTreeSet::new();
        let mut pending = vec![0];
        while let Some(pc) = pending.pop() {
            if code.contains_key(&pc) {
                continue;
            }
            let i = image
                .get(&pc)
                .ok_or_else(|| format!("control leaves executable at {pc:#x}"))?;
            if i.next_address().is_none_or(|end| end > 4096) {
                return Err(format!(
                    "instruction at {pc:#x} is outside BIO instruction RAM"
                ));
            }
            let raw = u32::from_str_radix(&i.raw_bytes, 16).map_err(|e| e.to_string())?;
            if sampled && crate::disassembly::is_quantum_write(raw, i.raw_bytes.len() / 2) {
                barriers.insert(pc);
            } else if sampled {
                if crate::timing::sampled_implicit_wait(i, unchanged)? {
                    implicit_waits.insert(pc);
                }
            } else {
                crate::timing::validate_event_timing(i, unchanged)?;
            }
            let op = machine::decode(
                raw,
                i.raw_bytes.len() / 2,
                u32::try_from(pc).map_err(|e| e.to_string())?,
            )
            .ok_or("unsupported encoding")?;
            let sources = if matches!(op.1.last(), Some(Operand::Address(_))) && op.0 != "jal" {
                &op.1[..]
            } else {
                op.1.get(1..).unwrap_or(&[])
            };
            if sources.contains(&Operand::Reg(21)) {
                reads.insert(pc);
            }
            let mut next = successors(&op, pc, i.next_address().ok_or("address overflow")?)?;
            // Constant comparisons have only one executable edge. In particular
            // the dead fall-through of an unconditional branch can be past EOF.
            if next.len() == 2 && op.1[0] == op.1[1] {
                let taken = matches!(op.0, "beq" | "bge" | "bgeu");
                next = vec![next[usize::from(!taken)]];
            }
            pending.extend(&next);
            code.insert(
                pc,
                Block {
                    code: op,
                    successors: next,
                },
            );
        }

        let code_end = code
            .keys()
            .map(|pc| image[pc].next_address().unwrap())
            .max()
            .unwrap() as u32;
        Ok(Self {
            reads,
            code_end,
            barriers,
            implicit_waits,
            code,
        })
    }
    fn instruction_memory(&self, dis: &Disassembly) -> serde_json::Value {
        // The BIO loader writes complete words, including its zero fill in the
        // last partial word. A taken branch can still prefetch its fallthrough.
        let bytes = dis
            .instructions
            .iter()
            .filter_map(|i| i.next_address())
            .max()
            .unwrap_or(0);
        let loaded = bytes.div_ceil(4) * 4;
        let outside = dis
            .instructions
            .iter()
            .filter(|i| self.code.contains_key(&i.address))
            .filter_map(|i| {
                let address = i.next_address()? & 0xffc;
                (address >= loaded)
                    .then(|| json!({"instruction_pc":i.address,"word_address":address}))
            })
            .collect::<Vec<_>>();
        json!({"listed_bytes":bytes,"loaded_word_bytes":loaded,"unloaded_sequential_fetch_candidates":outside,
            "scope":"Aligned sequential successor words of reachable instructions in 4 KiB BIO RAM. Other lookahead and DMA addresses require bus-level verification.",
            "startup":"The host loads only the words in the image. Unloaded RAM contents and frozen-core GPIO write strobes can affect externally visible behavior."})
    }
    fn sorted(&self, start: u64) -> Result<Vec<u64>> {
        let mut incoming = BTreeMap::from([(start, 0usize)]);
        let mut todo = vec![start];
        while let Some(pc) = todo.pop() {
            for &to in &self.code[&pc].successors {
                if self.reads.contains(&to) {
                    continue;
                }
                let count = incoming.entry(to).or_insert_with(|| {
                    todo.push(to);
                    0
                });
                *count += 1;
            }
        }
        let mut ready = VecDeque::from_iter(
            incoming
                .iter()
                .filter_map(|(&pc, &count)| (count == 0).then_some(pc)),
        );
        let mut order = Vec::new();
        while let Some(pc) = ready.pop_front() {
            order.push(pc);
            for to in &self.code[&pc].successors {
                if self.reads.contains(to) {
                    continue;
                }
                let n = incoming.get_mut(to).unwrap();
                *n -= 1;
                if *n == 0 {
                    ready.push_back(*to);
                }
            }
        }
        if order.len() != incoming.len() {
            return Err(format!(
                "UNSUPPORTED: cycle without a GPIO sample from {start:#x}"
            ));
        }
        Ok(order)
    }
}
struct Segment {
    start: u64,
    graph: Graph,
    end: State,
    next: usize,
    targets: BTreeSet<u64>,
    writes: Vec<(u64, usize, usize, usize)>,
    private_boot_stores: Vec<(u64, u32)>,
    retirement_cuts: Vec<(u64, usize, usize)>,
}
fn write_word(g: &mut Graph, s: &mut State, rd: u32, v: usize) -> Result<bool> {
    let mask = s.words[MASK];
    match rd {
        0 => (),
        1..=15 => s.words[rd as usize] = v,
        21..=25 => {
            let ones = g.constant(u32::MAX);
            let target = if rd <= 23 { DATA } else { OE };
            let old = s.words[target];
            let value = if rd == 23 { g.op("xor", v, ones) } else { v };
            let selected = g.op("and", value, mask);
            s.words[target] = match rd {
                21 => {
                    let keep = g.op("xor", mask, ones);
                    let held = g.op("and", old, keep);
                    g.op("or", held, selected)
                }
                22 | 24 => g.op("or", old, selected),
                _ => {
                    let keep = g.op("xor", selected, ones);
                    g.op("and", old, keep)
                }
            };
            return Ok(true);
        }
        26 => s.words[MASK] = v,
        _ => return Err(format!("UNSUPPORTED: write to x{rd}")),
    }
    Ok(false)
}
// Use the same state update primitive as the instruction-path extractor in
// the independent register-file/aggregator RTL refinement check.
pub(crate) fn constant_gpio_write(bank: &mut [u32; 3], rd: u32, data: u32) -> Result<()> {
    let mut g = Graph::default();
    let mut s = State {
        words: [g.constant(0); WORDS],
        changes: 0,
        enable: 1,
        longest: 0,
    };
    for (i, &v) in [MASK, DATA, OE].into_iter().zip(bank.iter()) {
        s.words[i] = g.constant(v);
    }
    let v = g.constant(data);
    write_word(&mut g, &mut s, rd, v)?;
    for (out, i) in bank.iter_mut().zip([MASK, DATA, OE]) {
        let Expr::Constant(v) = g.nodes[s.words[i]] else {
            return Err("nonconstant GPIO initialization".into());
        };
        *out = v;
    }
    Ok(())
}

fn gpio_write_rules() -> Result<String> {
    let mut graph = Graph::default();
    let mut state = State {
        words: std::array::from_fn(|i| graph.add(Expr::Register(i as u8))),
        changes: 0,
        enable: 0,
        longest: 0,
    };
    let prior = state.clone();
    let data = graph.add(Expr::Register(SAMPLE));
    let mut cases = String::new();
    for rd in 21..=26 {
        state.clone_from(&prior);
        write_word(&mut graph, &mut state, rd, data)?;
        writeln!(
            cases,
            "6'd{rd}: {{d,o,m}}={{n{},n{},n{}}};",
            state.words[DATA], state.words[OE], state.words[MASK]
        )
        .unwrap();
    }
    let mut v = String::from(
        "module gpio_write_rules(input [31:0] pad_data,pad_oe,gpio_mask,gpio_sample,input [5:0] addr,input wen,output reg [31:0] d,o,m);\n",
    );
    graph.emit_nodes(&mut v, |r| {
        if (r as usize) < DATA {
            "32'b0".to_owned()
        } else {
            port(r as usize)
        }
    });
    writeln!(v, "always @* begin {{d,o,m}}={{pad_data,pad_oe,gpio_mask}}; if(wen) case(addr)\n{cases}default: ; endcase end\nendmodule").unwrap();
    Ok(v)
}
fn segment(p: &Program, start: u64) -> Result<Segment> {
    let mut g = Graph::default();
    let zero = g.constant(0);
    let one = g.constant(1);
    let sample = g.add(Expr::Register(SAMPLE));
    let state = State {
        words: std::array::from_fn(|i| {
            if i == 0 {
                zero
            } else {
                g.add(Expr::Register(i as u8))
            }
        }),
        changes: zero,
        enable: one,
        longest: 0,
    };
    let mut frames = BTreeMap::from([(start, state)]);
    let mut exits = BTreeMap::<u64, State>::new();
    let mut writes = Vec::new();
    let mut private_boot_stores = Vec::new();
    let mut retirement_cuts = Vec::new();
    let mut arithmetic_cuts = Vec::new();
    let has_virtual_blocks = p.code.last_key_value().is_some_and(|(&pc, _)| pc >= 4096);
    let order = p.sorted(start)?;
    let single_boot_path = start == 0 && order.iter().all(|pc| p.code[pc].successors.len() == 1);
    let mut boot_slots = BTreeMap::new();
    for pc in order {
        let mut s = frames.remove(&pc).ok_or("missing incoming path")?;
        // A reconverged live word is a possible cut for independently checking
        // long sequences of guarded instructions. Never assume the match.
        if !has_virtual_blocks
            && p.code.len() >= 256
            && frames.is_empty()
            && exits.is_empty()
            && let Some((r, id)) = s.words[1..16]
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, id)| matches!(g.nodes[*id], Expr::Select(..)))
                .max_by_key(|(_, id)| *id)
            && retirement_cuts
                .last()
                .is_none_or(|&(_, _, prev)| id > prev + 6)
        {
            retirement_cuts.push((pc, r + 1, id));
        }
        // A value at a visited retirement PC is only a correspondence proposal.
        // The composition checker compares the two uncut values for arbitrary
        // preceding cuts, including paths where this instruction is bypassed.
        if !has_virtual_blocks
            && p.code.len() >= 64
            && let Some((r, &node)) = s.words[1..16]
                .iter()
                .enumerate()
                .filter(|(_, n)| {
                    matches!(
                        g.nodes[**n],
                        Expr::Binary("add" | "sub" | "xor" | "shl" | "sar" | "shr", _, _)
                    )
                })
                .max_by_key(|(_, n)| **n)
            && arithmetic_cuts
                .last()
                .is_none_or(|&(_, _, prev)| node > prev + 10)
        {
            arithmetic_cuts.push((pc, r + 1, node));
        }
        let b = &p.code[&pc];
        let action = if p.barriers.contains(&pc) {
            Action::Continue
        } else if let (
            op @ ("sw" | "lw"),
            [
                Operand::Reg(reg @ 0..=15),
                Operand::Mem(offset, base @ 0..=15),
            ],
        ) = (b.code.0, b.code.1.as_slice())
        {
            // The pinned core seeds SP=4095. A full-word store affects one
            // aligned word in local SRAM. Forward a boot reload only from a
            // preceding full-word store on a unique, unconditional boot path.
            let mut inputs = [super::invariant::ANY; 20];
            inputs[2] = super::invariant::Bits::exact(4095);
            let base = super::invariant::evaluate(&g, &inputs)[s.words[*base as usize]];
            let addr = base.ones.wrapping_add(*offset as u32);
            let word = addr & !3;
            if start != 0
                || base.ones != base.possible
                || word >= 4096
                || word < p.code_end.next_multiple_of(4)
            {
                return Err(format!(
                    "UNSUPPORTED: {op} at {pc:#x} lacks an isolated private boot address"
                ));
            }
            if op == "sw" {
                private_boot_stores.push((pc, word));
                if addr == word {
                    boot_slots.insert(word, s.words[*reg as usize]);
                } else {
                    boot_slots.remove(&word);
                }
                Action::Continue
            } else {
                let saved = boot_slots
                    .get(&word)
                    .filter(|_| single_boot_path && addr == word)
                    .ok_or_else(|| {
                        format!("UNSUPPORTED: load at {pc:#x} lacks a definite private boot store")
                    })?;
                Action::Write(*reg, *saved)
            }
        } else {
            evaluate(&mut g, &b.code, |r| match r {
                0..=15 => Ok(s.words[r as usize]),
                21 => Ok(sample),
                26 => Ok(s.words[MASK]),
                _ => Err(format!("UNSUPPORTED: read x{r} at {pc:#x}")),
            })?
        };
        let mut predicate = None;
        match action {
            Action::Write(r, v) => {
                let (old_data, old_oe) = (s.words[DATA], s.words[OE]);
                if write_word(&mut g, &mut s, r, v)? {
                    let delta = g.op("xor", old_data, s.words[DATA]);
                    let driven_delta = g.op("and", delta, old_oe);
                    let oe_delta = g.op("xor", old_oe, s.words[OE]);
                    let any = g.op("either", oe_delta, driven_delta);
                    s.changes = g.op("add", s.changes, any);
                    writes.push((pc, s.enable, s.words[DATA], s.words[OE]));
                }
            }
            Action::Branch(c) => predicate = Some(c),
            Action::Continue => (),
        }
        s.longest += 1;
        for (i, &to) in b.successors.iter().enumerate() {
            let mut out = s.clone();
            if let Some(c) = predicate
                && b.successors.len() == 2
            {
                let en = if i == 0 { c } else { g.op("eq", c, zero) };
                out.enable = g.op("both", s.enable, en);
            }
            let dest = if p.reads.contains(&to) {
                &mut exits
            } else {
                &mut frames
            };
            dest.entry(to)
                .and_modify(|old| join(&mut g, old, &out))
                .or_insert(out);
        }
    }
    let targets = exits.keys().copied().collect();
    let mut exits = exits.into_iter();
    let (pc, mut end) = exits.next().ok_or("no subsequent GPIO read")?;
    let mut next = g.constant(pc as u32);
    for (pc, s) in exits {
        let target = g.constant(pc as u32);
        next = g.select(s.enable, target, next);
        join(&mut g, &mut end, &s);
    }
    Ok(Segment {
        start,
        graph: g,
        end,
        next,
        targets,
        writes,
        private_boot_stores,
        retirement_cuts: if retirement_cuts.len() < 4 && arithmetic_cuts.len() >= 4 {
            arithmetic_cuts
        } else {
            retirement_cuts
        },
    })
}
impl Segment {
    fn verilog(&self) -> String {
        let mut ports = (1..=SAMPLE as usize)
            .map(|i| format!("input [31:0] {}", port(i)))
            .collect::<Vec<_>>();
        ports.extend((1..WORDS).map(|i| format!("output [31:0] next_{}", port(i))));
        ports.push("output [31:0] next_pc, changes, covered".into());
        let mut v = format!("module sample_{:x}({});\n", self.start, ports.join(",\n"));
        self.graph.emit_nodes(&mut v, |r| port(r as usize));
        for (i, node) in self.end.words.iter().enumerate().skip(1) {
            writeln!(v, "assign next_{}=n{node};", port(i)).unwrap();
        }
        writeln!(
            v,
            "assign next_pc=n{};\nassign changes=n{};\nassign covered=n{};\nendmodule",
            self.next, self.end.changes, self.end.enable
        )
        .unwrap();
        v
    }
}
#[derive(Parser)]
struct Args {
    dis: PathBuf,
    #[arg(long)]
    output: PathBuf,
    /// Emit per-instruction reference expressions for the independent CPU retirement check.
    #[arg(long)]
    retirement_rules: bool,
    /// Prove and map a four-phase GPIO interface with these REQ and ACK bit numbers.
    #[arg(long,value_delimiter=',',num_args=1..=2,requires="yosys")]
    handshake: Vec<u8>,
    #[arg(long, requires = "handshake")]
    yosys: Option<PathBuf>,
}
#[derive(Parser)]
struct Instructions {
    dis: PathBuf,
    /// Include the architectural x20 write in an externally paced Quantum loop.
    #[arg(long)]
    quantum_waits: bool,
}
pub(crate) fn instruction_rules(args: &[std::ffi::OsString]) -> Result<String> {
    let options = Instructions::parse_from(args);
    let text = fs::read_to_string(options.dis).map_err(|e| e.to_string())?;
    let dis = crate::disassembly::parse(&text)?;
    let program = if options.quantum_waits {
        Program::sampled(&dis)?
    } else {
        Program::new(&dis)?
    };
    serde_json::to_string_pretty(&retirement::oracle(&dis, &program)?).map_err(|e| e.to_string())
}
pub(crate) fn run(args: &[std::ffi::OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let contract = match (&a.yosys, a.handshake.as_slice()) {
        (None, []) => None,
        (Some(exe), [req, ack]) => Some((*req, *ack, exe.as_path())),
        _ => return Err("specify two GPIO bits for --handshake REQ,ACK".into()),
    };
    extract(&a.dis, &a.output, contract, a.retirement_rules)
}
fn extract(
    dis_path: &std::path::Path,
    dest: &std::path::Path,
    contract: Option<(u8, u8, &std::path::Path)>,
    retirement_rules: bool,
) -> Result<String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let output = dest.canonicalize().map_err(|e| e.to_string())?;
    let _lock = crate::build_cli::locks(&[&output])?;
    let save =
        |name: &str, data: String| fs::write(output.join(name), data).map_err(|e| e.to_string());
    save("transfers.json", "{\"status\":\"INCOMPLETE\"}\n".into())?;
    if output.join("handshake").is_dir() {
        save(
            "handshake/result.json",
            "{\"status\":\"INCOMPLETE\"}\n".into(),
        )?;
    }
    let source = fs::read_to_string(dis_path).map_err(|e| e.to_string())?;
    let dis = crate::disassembly::parse(&source)?;
    let program = Program::new(&dis)?;
    if program.reads.is_empty() {
        return Err("no reachable GPIO read".into());
    }
    let mut origins = program.reads.clone();
    origins.insert(0);
    let mut segments = Vec::new();
    let mut summaries = Vec::new();
    let mut v = String::new();
    for pc in origins {
        let s = segment(&program, pc)?;
        v.push_str(&s.verilog());
        summaries.push(json!({"entry":pc,"private_boot_word_stores_pc_aligned_address":s.private_boot_stores,"targets":s.targets,"max_retired_instructions":s.end.longest,"guarded_pad_writes_pc_guard_data_oe":s.writes,"nodes":s.graph.nodes,"next_words":s.end.words,"next_pc":s.next,"observable_pad_changes":s.end.changes,"coverage":s.end.enable}));
        segments.push(s);
    }
    save("transfers.v", v)?;
    save("gpio_write_rules.v", gpio_write_rules()?)?;
    if retirement_rules {
        let words = retirement::oracle(&dis, &program)?;
        save(
            "retirement_words.json",
            serde_json::to_string_pretty(&words).map_err(|e| e.to_string())?,
        )?;
    }
    if let Some((req, ack, exe)) = contract {
        protocol::run(&program, &segments, req, ack, exe, &output).map_err(|e| e.to_string())?;
    }
    let doc = json!({"instruction_memory":program.instruction_memory(&dis),"scope":"Every finite path from reset entry or a GPIO read to the next read in the decoded instruction model. Input is the sampled GPIO word. Durations count retired instructions, not CPU cycles.","program_sha256":crate::file_hash::sha256(dis_path).map_err(|e|e.to_string())?,"read_pcs":program.reads,"segments":summaries});
    save(
        "transfers.json",
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
    )?;
    Ok(format!("{} GPIO sample boundaries", program.reads.len()))
}
