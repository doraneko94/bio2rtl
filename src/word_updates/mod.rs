//! Word-level transition summaries between two linked instruction boundaries.
//! Topological joins use an ITE over symbolic predicates; register values and
//! branch combinations are never enumerated.
pub(crate) mod event_bank;
pub(crate) mod expressions;
pub(crate) mod gpio;
mod interval;
mod invariant;
mod mapping;
mod registered;
mod relations;
use crate::disassembly::{
    self, Disassembly, Instruction,
    machine::{
        self, Code,
        Operand::{self, Address, Imm, Reg},
    },
};
use clap::Parser;
use expressions::{Expr, Graph};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::PathBuf,
};
type Result<T> = std::result::Result<T, String>;

#[derive(Parser)]
#[command(about = "Extract a 32-bit transfer function between executable PCs or symbols")]
struct Args {
    dis: PathBuf,
    #[arg(long)]
    entry: String,
    #[arg(long)]
    exit: String,
    /// Live register numbers at the exit (1 through 15). Default: all.
    #[arg(long, value_delimiter=',',value_parser=clap::value_parser!(u8).range(1..=15))]
    live: Vec<u8>,
    /// Directory for the transfer function in Verilog and JSON.
    #[arg(long)]
    output: PathBuf,
    /// Initialize live words with this acyclic transfer before repeated updates.
    #[arg(long, requires_all=["initial_exit","yosys"])]
    initial_entry: Option<String>,
    #[arg(long, requires = "initial_entry")]
    initial_exit: Option<String>,
    /// Emit a state register bank on a logical transaction edge and prove arbitrary repetitions.
    #[arg(long, requires = "initial_entry")]
    registered: bool,
    /// Map the combinational region to TR-1um and prove its emitted netlist with this Yosys executable.
    #[arg(long)]
    yosys: Option<PathBuf>,
}
#[derive(Clone, Copy)]
struct Frame {
    enable: usize,
    regs: [usize; 16],
}
struct Block {
    code: Code,
    successors: Vec<u64>,
}
fn local(r: u32) -> Result<usize> {
    if r < 16 {
        Ok(r as usize)
    } else {
        Err(format!(
            "UNSUPPORTED: x{r} has BIO side effects in word transfer region"
        ))
    }
}
fn decode(i: &Instruction, unchanged_mask: bool) -> Result<Code> {
    crate::timing::validate_event_instruction(i, unchanged_mask)?;
    let raw = u32::from_str_radix(&i.raw_bytes, 16).map_err(|e| e.to_string())?;
    machine::decode(raw, i.raw_bytes.len() / 2, i.address as u32)
        .ok_or_else(|| format!("unsupported encoding at {:#x}", i.address))
}
pub(crate) fn successors(code: &Code, pc: u64, fall: u64) -> Result<Vec<u64>> {
    Ok(match (code.0, code.1.as_slice()) {
        ("jal", [Reg(0), Address(to)]) => vec![u64::from(*to)],
        ("beq" | "bne" | "blt" | "bge" | "bltu" | "bgeu", [_, _, Address(to)]) => {
            vec![u64::from(*to), fall]
        }
        ("jal" | "jalr", _) => {
            return Err(format!("UNSUPPORTED: call or indirect control at {pc:#x}"));
        }
        _ => vec![fall],
    })
}
fn region(dis: &Disassembly, entry: u64, exit: u64) -> Result<Vec<(u64, Block)>> {
    let ins: BTreeMap<_, _> = dis.instructions.iter().map(|i| (i.address, i)).collect();
    if entry == exit || !ins.contains_key(&exit) {
        return Err("distinct entry and exit instruction boundaries required".into());
    }
    let unchanged_mask = crate::timing::reset_event_mask_preserved(dis);
    let mut graph = BTreeMap::new();
    let mut pending = vec![entry];
    let mut indegree = BTreeMap::<u64, usize>::new();
    while let Some(pc) = pending.pop() {
        if pc == exit || graph.contains_key(&pc) {
            continue;
        }
        let i = ins
            .get(&pc)
            .ok_or_else(|| format!("region leaves executable at {pc:#x}"))?;
        let code = decode(i, unchanged_mask)?;
        let fall = i.next_address().ok_or("address overflow")?;
        let successors = successors(&code, pc, fall)?;
        for &to in &successors {
            *indegree.entry(to).or_default() += 1;
            pending.push(to);
        }
        graph.insert(pc, Block { code, successors });
    }
    let mut ready = VecDeque::from_iter(
        graph
            .keys()
            .filter(|pc| !indegree.contains_key(pc))
            .copied(),
    );
    let mut sorted = Vec::new();
    while let Some(pc) = ready.pop_front() {
        let b = graph.remove(&pc).unwrap();
        for &to in &b.successors {
            let n = indegree.get_mut(&to).unwrap();
            *n -= 1;
            if *n == 0 && to != exit {
                ready.push_back(to);
            }
        }
        sorted.push((pc, b));
    }
    if !graph.is_empty() {
        return Err(
            "UNSUPPORTED: cyclic word transfer region; select consecutive update boundaries".into(),
        );
    }
    Ok(sorted)
}

enum Action {
    Continue,
    Branch(usize),
    Write(u32, usize),
}
fn evaluate(g: &mut Graph, code: &Code, read: impl Fn(u32) -> Result<usize>) -> Result<Action> {
    let value = |g: &mut Graph, arg: Operand| match arg {
        Reg(r) => read(r),
        Imm(n) => Ok(g.constant(n as u32)),
        _ => Err("expected register or immediate".into()),
    };
    match (code.0, code.1.as_slice()) {
        ("jal", [Reg(0), Address(_)]) => Ok(Action::Continue),
        (op, [a, b, Address(_)]) => {
            let x = value(g, *a)?;
            let y = value(g, *b)?;
            let cmp = match op {
                "beq" => "eq",
                "bne" => "ne",
                "bltu" | "bgeu" => "ltu",
                "blt" | "bge" => "lts",
                _ => return Err(format!("unsupported branch {op}")),
            };
            let mut condition = g.op(cmp, x, y);
            if matches!(op, "bgeu" | "bge") {
                let z = g.constant(0);
                condition = g.op("eq", condition, z);
            }
            Ok(Action::Branch(condition))
        }
        ("lui", [Reg(rd), Imm(n)]) => Ok(Action::Write(*rd, g.constant((*n as u32) << 12))),
        (op, [Reg(rd), a, b]) => {
            let op = match op {
                "add" | "addi" => "add",
                "sub" => "sub",
                "and" | "andi" => "and",
                "or" | "ori" => "or",
                "xor" | "xori" => "xor",
                "slli" | "sll" => "shl",
                "srli" | "srl" => "shr",
                "srai" | "sra" => "sar",
                "slt" | "slti" => "lts",
                "sltu" | "sltiu" => "ltu",
                _ => return Err(format!("UNSUPPORTED: word update {op}")),
            };
            let x = value(g, *a)?;
            let y = value(g, *b)?;
            Ok(Action::Write(*rd, g.op(op, x, y)))
        }
        _ => Err(format!(
            "UNSUPPORTED: {} in register-only word region",
            code.0
        )),
    }
}
fn execute(g: &mut Graph, s: &mut Frame, code: &Code) -> Result<Option<usize>> {
    match evaluate(g, code, |r| Ok(s.regs[local(r)?]))? {
        Action::Continue | Action::Write(0, _) => Ok(None),
        Action::Write(r, v) => {
            s.regs[local(r)?] = v;
            Ok(None)
        }
        Action::Branch(c) => Ok(Some(c)),
    }
}

fn transfer(dis: &Disassembly, entry: u64, exit: u64) -> Result<(Graph, [usize; 16], usize)> {
    let blocks = region(dis, entry, exit)?;
    let count = blocks.len();
    let mut g = Graph::default();
    let zero = g.constant(0);
    let entry_regs = std::array::from_fn(|r| {
        if r == 0 {
            zero
        } else {
            g.add(Expr::Register(r as u8))
        }
    });
    let mut frames = BTreeMap::from([(
        entry,
        Frame {
            enable: g.constant(1),
            regs: entry_regs,
        },
    )]);
    for (pc, b) in blocks {
        let mut frame = frames.remove(&pc).ok_or("no incoming symbolic frame")?;
        let condition =
            execute(&mut g, &mut frame, &b.code).map_err(|e| format!("{e} at {pc:#x}"))?;
        for (edge, &to) in b.successors.iter().enumerate() {
            let enable = if let Some(c) = condition {
                let test = if edge == 0 { c } else { g.op("eq", c, zero) };
                g.op("both", frame.enable, test)
            } else {
                frame.enable
            };
            if let Some(existing) = frames.get_mut(&to) {
                for (r, &v) in frame.regs.iter().enumerate() {
                    existing.regs[r] = g.select(enable, v, existing.regs[r]);
                }
                existing.enable = g.op("either", existing.enable, enable);
            } else {
                frames.insert(
                    to,
                    Frame {
                        enable,
                        regs: frame.regs,
                    },
                );
            }
        }
    }
    Ok((
        g,
        frames.remove(&exit).ok_or("exit unreachable")?.regs,
        count,
    ))
}

/// Partition live state by (undirected) feedback dependencies. Non-live
/// entry words remain shared external inputs of this transfer.
fn partitions(
    live: &[u8],
    regs: &[usize; 16],
    deps: &[std::collections::BTreeSet<u8>],
) -> Vec<Vec<u8>> {
    let mut groups: Vec<Vec<u8>> = Vec::new();
    for &r in live {
        let mut group = vec![r];
        let mut i = 0;
        while i < groups.len() {
            if groups[i].iter().any(|&a| {
                deps[regs[a as usize]].contains(&r) || deps[regs[r as usize]].contains(&a)
            }) {
                group.extend(groups.remove(i));
            } else {
                i += 1;
            }
        }
        group.sort_unstable();
        groups.push(group);
    }
    groups.sort();
    groups
}
pub(crate) fn run(args: &[std::ffi::OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let source = fs::read_to_string(&a.dis).map_err(|e| e.to_string())?;
    let dis = disassembly::parse(&source)?;
    if !dis.executable {
        return Err("word updates require executable input".into());
    }
    let address = |s: &str| {
        if dis.ambiguous_symbols.contains(s) {
            return Err(format!(
                "ambiguous symbol {s}, specify the hexadecimal instruction address"
            ));
        }
        dis.labels
            .get(s)
            .copied()
            .or_else(|| {
                s.strip_prefix("0x")
                    .and_then(|h| u64::from_str_radix(h, 16).ok())
            })
            .ok_or_else(|| format!("unknown entry/exit symbol or address: {s}"))
    };
    let (entry, exit) = (address(&a.entry)?, address(&a.exit)?);
    let (g, regs, count) = transfer(&dis, entry, exit)?;
    let deps = g.dependencies();
    let mut live = a.live;
    if live.is_empty() {
        live.extend(1..16);
    }
    live.sort_unstable();
    live.dedup();
    let outputs = live
        .iter()
        .map(|&r| {
            (
                format!("x{r}"),
                json!({"node":regs[r as usize],"input_registers":deps[regs[r as usize]]}),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let doc = json!({"scope":"One complete acyclic register transfer. Arbitrary 32-bit entry registers. External handshakes, time, reset and reaching the entry are separate obligations.","entry_pc":entry,"exit_pc":exit,"word_bits":32,"instructions":count,"listing_sha256":format!("{:x}",Sha256::digest(source.as_bytes())),"outputs":outputs,"state_partitions":partitions(&live,&regs,&deps),"nodes":g.nodes});
    fs::create_dir_all(&a.output).map_err(|e| e.to_string())?;
    let canonical = a.output.canonicalize().map_err(|e| e.to_string())?;
    let _lock = crate::build_cli::locks(&[&canonical])?;
    // Publish the summary last. An interrupted rebuild cannot authenticate
    // netlists from a previous input, or an optional proof not requested now.
    fs::write(
        a.output.join("updates.json"),
        "{\"status\":\"INCOMPLETE\"}\n",
    )
    .map_err(|e| e.to_string())?;
    for path in [
        "mapping.json",
        "inductive/mapping.json",
        "inductive/invariant.json",
        "inductive/registered/mapping.json",
    ] {
        if let Err(e) = fs::remove_file(a.output.join(path))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.to_string());
        }
    }
    fs::write(a.output.join("updates.v"), g.verilog(&regs, &live, None))
        .map_err(|e| e.to_string())?;
    if let Some(exe) = a.yosys {
        mapping::run(&exe, &a.output).map_err(|e| e.to_string())?;
        if let (Some(first), Some(last)) = (a.initial_entry, a.initial_exit) {
            let (init, initial, _) = transfer(&dis, address(&first)?, address(&last)?)?;
            let bounds = invariant::infer(&init, initial, &g, regs, &live);
            let dir = a.output.join("inductive");
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let write = |name: &str, data: String| {
                fs::write(dir.join(name), data).map_err(|e| e.to_string())
            };
            write("initial.v", init.verilog(&initial, &live, None))?;
            write("updates.v", g.verilog(&regs, &live, Some(&bounds)))?;
            write("invariant.v", invariant::property(&live, &bounds))?;
            mapping::inductive(&exe, &dir, &live, &bounds)?;
            if a.registered {
                registered::run(&exe, &dir, &live, &bounds).map_err(|e| e.to_string())?;
            }
        }
    }
    fs::write(
        a.output.join("updates.json"),
        serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "{} executable instructions, {} shared expression nodes",
        count,
        g.nodes.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_cycles_gpio_and_store_in_a_register_only_region() {
        for source in [
            "0: 0000006f j 0\n4: 00000013 nop",
            "0: 000a8293 mv x5,gpio\n4: 00000013 nop",
            "0: 00512023 sw x5,0(sp)\n4: 00000013 nop",
        ] {
            let dis = disassembly::parse(source).unwrap();
            assert!(transfer(&dis, 0, 4).is_err());
        }
    }
    #[test]
    fn upper_immediate_read_of_event_register_depends_on_the_reset_mask() {
        for (setup, accepts) in [("00000013 nop", true), ("00100d93 li evmask,1", false)] {
            let source = format!("0: {setup}\n4: 000f02b7 lui x5,0xf0\n8: 00000013 nop");
            let dis = disassembly::parse(&source).unwrap();
            match transfer(&dis, 4, 8) {
                Ok(_) => assert!(accepts),
                Err(error) => assert!(!accepts && error.contains("phantom_event_wait"), "{error}"),
            }
        }
    }
    #[test]
    fn writes_to_zero_and_no_op_paths_preserve_input_words() {
        let dis = disassembly::parse("0: 00530033 add x0,x6,x5\n4: 00000013 nop").unwrap();
        let (g, regs, _) = transfer(&dis, 0, 4).unwrap();
        assert!(matches!(g.nodes[regs[0]], Expr::Constant(0)));
        let deps = g.dependencies();
        for r in 1..16 {
            assert_eq!(deps[regs[r]], std::collections::BTreeSet::from([r as u8]));
        }
    }
}
