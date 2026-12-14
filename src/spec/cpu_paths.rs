//! Optional characterization of the actual Thumb object for a sampled update.
//! Static instruction slots are separate from cycles, MMIO and bus arbitration.
mod m33;
use super::*;
use sha2::{Digest, Sha256};
use std::process::Command;

pub(super) const M33_SOURCE: &str =
    "https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf#page=127";
pub(super) const M0_SOURCE: &str =
    "https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=73";
fn output(cmd: &mut Command) -> Result<String> {
    let r = cmd.output()?;
    if !r.status.success() {
        return Err(String::from_utf8_lossy(&r.stderr).into_owned().into());
    }
    Ok(String::from_utf8(r.stdout)?)
}

pub(super) fn characterize(dir: &Path, source: &str, core: &str) -> Result<Value> {
    let stem = format!("{}-{core}", source.trim_end_matches(".c"));
    let object = format!("{stem}.o");
    let compiler = output(Command::new("arm-none-eabi-gcc").arg("--version"))?;
    output(Command::new("arm-none-eabi-gcc").current_dir(dir).args([
        &format!("-mcpu={core}"),
        "-mthumb",
        "-O2",
        "-ffreestanding",
        "-DBIO_HOST_TEST",
        "-c",
        source,
        "-o",
        &object,
    ]))?;
    let dump = output(
        Command::new("arm-none-eabi-objdump")
            .current_dir(dir)
            .args([
                "-d",
                "--no-show-raw-insn",
                "--disassemble=bio_step",
                &object,
            ]),
    )?;
    let listing = format!("{stem}.dis");
    fs::write(dir.join(&listing), &dump)?;
    let mut result = json!({"target_core":core,"symbol":"bio_step","compiler":compiler.lines().next(),"flags":["-mthumb","-O2","-ffreestanding","-DBIO_HOST_TEST"],"source":source,"object":object,"object_sha256":format!("{:x}",Sha256::digest(fs::read(dir.join(object))?)),"disassembly":listing,
        "scope":"Control-flow bounds on decoded instruction slots in the compiled update kernel. Branch correlations can narrow the range. The polling loop, pin mapping and writes are outside this symbol.",
        "wcet_cycles":null,"maximum_sampling_hz":null,"unbounded_conditions":["instruction fetch and data memory latency","interrupts, other bus masters and peripheral access","whole service loop and pad publication deadline"]});
    result["static_disassembled_instructions"] = dump
        .lines()
        .filter(|l| {
            l.trim_start().split_once(':').is_some_and(|(pc, op)| {
                u64::from_str_radix(pc, 16).is_ok() && !op.trim().starts_with('.')
            })
        })
        .count()
        .into();
    match path_bounds(&dump) {
        Ok((min, max, reachable)) => {
            result["cfg_instruction_slots"] =
                json!({"lower":min,"upper":max,"reachable_static":reachable});
            result["status"] = "BOUNDED_CFG".into();
        }
        Err(e) => {
            result["status"] = "UNKNOWN".into();
            result["reason"] = e.to_string().into();
        }
    }
    let (model, source) = if core == "cortex-m33" {
        (Cost::M33, M33_SOURCE)
    } else {
        (Cost::M0, M0_SOURCE)
    };
    result["zero_wait_update_cycles"] = match cost_paths(&dump, "bio_step", model) {
        Ok((low, high, _)) => {
            json!({"min":low,"max":high,"conditions":"Update symbol only; aligned zero-wait SRAM, no interruptions or bus contention. Non-folded branches.","source":source})
        }
        Err(e) => json!({"status":"UNKNOWN","reason":e.to_string()}),
    };
    Ok(result)
}

fn path_bounds(dump: &str) -> Result<(usize, usize, usize)> {
    weighted_paths(dump, false)
}
fn m0_cost(op: &str, args: &str, conditional: bool, taken: bool) -> Result<usize> {
    if conditional {
        return Ok(if taken { 2 } else { 1 });
    }
    if matches!(op, "push" | "pop" | "ldmia" | "stmia") {
        let n = register_count(args)?;
        return Ok(n + if op == "pop" && args.ends_with("pc}") {
            3
        } else {
            1
        });
    }
    match op {
        "b" | "bx" | "ldr" | "ldrb" | "ldrh" | "ldrsb" | "ldrsh" | "str" | "strb" | "strh" => Ok(2),
        "adcs" | "adds" | "add" | "ands" | "asrs" | "bics" | "cmn" | "cmp" | "eors" | "lsls"
        | "lsrs" | "mov" | "movs" | "muls" | "mvns" | "negs" | "nop" | "orrs" | "rev" | "rors"
        | "rsbs" | "sbcs" | "sub" | "subs" | "sxtb" | "sxth" | "tst" | "uxtb" | "uxth" => Ok(1),
        _ => Err(format!("no zero-wait RP2040 cost for {op}").into()),
    }
}
fn register_count(args: &str) -> Result<usize> {
    let (_, list) = args.split_once('{').ok_or("missing register list")?;
    let (list, _) = list.split_once('}').ok_or("bad register list")?;
    let mut n = 0usize;
    for operand in list.split(',').map(str::trim) {
        n += if let Some((a, b)) = operand.split_once('-') {
            let reg = |s: &str| -> Result<usize> {
                Ok(s.strip_prefix('r').ok_or("invalid range")?.parse()?)
            };
            reg(b)?
                .checked_sub(reg(a)?)
                .ok_or("reversed register range")?
                + 1
        } else {
            1
        };
    }
    Ok(n)
}

#[derive(Clone, Copy)]
pub(super) enum Cost {
    Slots,
    M0,
    M33,
}
impl Cost {
    pub(super) fn clocks(
        self,
        op: &str,
        args: &str,
        conditional: bool,
        taken: bool,
    ) -> Result<usize> {
        match self {
            Self::Slots => Ok(1),
            Self::M0 if op == "bl" => Ok(3),
            Self::M0 => m0_cost(op, args, conditional, taken),
            Self::M33 => {
                // Non-folded branches; use the extra alignment cycle until the target is known.
                if conditional {
                    return Ok(if taken { 3 } else { 1 });
                }
                if matches!(op, "b" | "bx" | "bl") {
                    return Ok(3);
                }
                if args.contains('{') {
                    return Ok(register_count(args)? + if args.ends_with("pc}") { 4 } else { 0 });
                }
                if op.starts_with("ldrd") || op.starts_with("strd") {
                    return Ok(2);
                }
                Ok(1 + usize::from(m33::flags_delay(op, args)))
            }
        }
    }
}
fn weighted_paths(dump: &str, cycles: bool) -> Result<(usize, usize, usize)> {
    symbol_paths(dump, "bio_step", cycles)
}
pub(super) fn symbol_paths(
    dump: &str,
    symbol: &str,
    cycles: bool,
) -> Result<(usize, usize, usize)> {
    cost_paths(dump, symbol, if cycles { Cost::M0 } else { Cost::Slots })
}
pub(super) fn cost_paths(dump: &str, symbol: &str, model: Cost) -> Result<(usize, usize, usize)> {
    let mut code = BTreeMap::new();
    let mut entry = None;
    for line in dump.lines() {
        if line.ends_with(&format!("<{symbol}>:")) {
            entry = Some(u64::from_str_radix(
                line.split_whitespace()
                    .next()
                    .ok_or("missing symbol address")?,
                16,
            )?);
            continue;
        }
        let Some((addr, body)) = line.trim().split_once(':') else {
            continue;
        };
        let Ok(pc) = u64::from_str_radix(addr, 16) else {
            continue;
        };
        let mut fields = body.trim().splitn(2, char::is_whitespace);
        if let Some(op) = fields.next() {
            code.insert(
                pc,
                (
                    op.split('.').next().unwrap(),
                    fields.next().unwrap_or("").trim(),
                ),
            );
        }
    }
    let start = entry.ok_or("missing service or update symbol")?;
    weighted_cfg(start, |pc| {
        let &(op, args) = code.get(&pc).ok_or("control leaves the decoded symbol")?;
        let ret = op == "bx" && args == "lr"
            || (op == "pop" || op == "ldmia" && args.starts_with("sp!,")) && args.ends_with("pc}");
        let conditional = matches!(
            op,
            "beq"
                | "bne"
                | "bcs"
                | "bcc"
                | "bhs"
                | "blo"
                | "bmi"
                | "bpl"
                | "bvs"
                | "bvc"
                | "bhi"
                | "bls"
                | "bge"
                | "blt"
                | "bgt"
                | "ble"
                | "cbz"
                | "cbnz"
        );
        let mut succ = Vec::new();
        if !ret {
            if conditional || op == "b" {
                let label = args
                    .rsplit(',')
                    .next()
                    .unwrap()
                    .split_whitespace()
                    .next()
                    .ok_or("missing direct target")?;
                succ.push(u64::from_str_radix(label.trim_start_matches("0x"), 16)?);
            } else {
                let base = [
                    "eq", "ne", "cs", "cc", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt",
                    "le",
                ]
                .iter()
                .find_map(|cc| op.strip_suffix(cc))
                .unwrap_or(op);
                let it = op.strip_prefix("it").is_some_and(|tail| {
                    tail.len() <= 3 && tail.chars().all(|c| c == 't' || c == 'e')
                });
                let ordinary = |mnemonic: &str| {
                    matches!(
                        mnemonic,
                        "ldrd"
                            | "strd"
                            | "stmdb"
                            | "adcs"
                            | "adc"
                            | "add"
                            | "adds"
                            | "addw"
                            | "and"
                            | "ands"
                            | "asr"
                            | "asrs"
                            | "bic"
                            | "bics"
                            | "clz"
                            | "cmp"
                            | "cmn"
                            | "eor"
                            | "eors"
                            | "ldmia"
                            | "ldr"
                            | "ldrb"
                            | "ldrh"
                            | "ldrsb"
                            | "ldrsh"
                            | "lsl"
                            | "lsls"
                            | "lsr"
                            | "lsrs"
                            | "mov"
                            | "movs"
                            | "movt"
                            | "movw"
                            | "muls"
                            | "mul"
                            | "mvn"
                            | "mvns"
                            | "neg"
                            | "negs"
                            | "nop"
                            | "orr"
                            | "orrs"
                            | "pop"
                            | "push"
                            | "rev"
                            | "ror"
                            | "rors"
                            | "rsb"
                            | "rsbs"
                            | "sbc"
                            | "sbcs"
                            | "stmia"
                            | "str"
                            | "strb"
                            | "strh"
                            | "sub"
                            | "subs"
                            | "subw"
                            | "sxtb"
                            | "sxth"
                            | "tst"
                            | "ubfx"
                            | "sbfx"
                            | "uxtb"
                            | "uxth"
                            | "bfi"
                            | "bfc"
                            | "orn"
                    )
                };
                if !(it || ordinary(op) || ordinary(base))
                    || args.split(',').next() == Some("pc")
                    || args.contains("pc}")
                {
                    return Err(
                        format!("unmodeled control or opcode at {pc:#x}: {op} {args}").into(),
                    );
                }
            }
            if op != "b" {
                succ.push(
                    *code
                        .range((std::ops::Bound::Excluded(pc), std::ops::Bound::Unbounded))
                        .next()
                        .ok_or("fallthrough leaves symbol")?
                        .0,
                );
            }
        }
        if ret {
            return Ok(vec![(None, model.clocks(op, args, false, false)?)]);
        }
        succ.into_iter()
            .enumerate()
            .map(|(n, dest)| {
                let mut clocks = model.clocks(op, args, conditional, n == 0)?;
                if matches!(model, Cost::M33) {
                    let &(next, operands) = code.get(&dest).ok_or("missing successor")?;
                    clocks += m33::result_delay(op, args, next, operands);
                    if (conditional || op == "b")
                        && n == 0
                        && (dest % 4 == 0 || code.contains_key(&(dest + 2)))
                    {
                        clocks -= 1; // U=0 (aligned destination or a 16-bit target instruction)
                    }
                }
                Ok((Some(dest), clocks))
            })
            .collect()
    })
}

// Walk reachable addresses independently of their placement in the binary.
// Each outgoing edge includes its taken/fallthrough cost. None returns to the caller.
pub(super) fn weighted_cfg(
    start: u64,
    edges: impl Fn(u64) -> Result<Vec<(Option<u64>, usize)>>,
) -> Result<(usize, usize, usize)> {
    let mut lengths = BTreeMap::<u64, (usize, usize)>::new();
    let mut active = BTreeSet::new();
    let mut todo = vec![(start, false)];
    while let Some((pc, exit)) = todo.pop() {
        if lengths.contains_key(&pc) {
            continue;
        }
        let successors = edges(pc)?;
        if exit {
            let mut low = usize::MAX;
            let mut high = 0;
            for (next, cycles) in successors {
                let (a, b) = next.map_or((0, 0), |dest| lengths[&dest]);
                low = low.min(cycles.checked_add(a).ok_or("path cost overflow")?);
                high = high.max(cycles.checked_add(b).ok_or("path cost overflow")?);
            }
            active.remove(&pc);
            lengths.insert(pc, (low, high));
        } else {
            if !active.insert(pc) {
                return Err("cycle needs a separately verified trip bound".into());
            }
            todo.push((pc, true));
            todo.extend(
                successors
                    .into_iter()
                    .filter_map(|(dest, _)| Some((dest?, false))),
            );
        }
    }
    let (low, high) = lengths[&start];
    Ok((low, high, lengths.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rp2350_manual_adjacent_pairs() {
        // §3.7.4.9 examples, with three cycles added separately for the unknown return target.
        for (first, next, pair) in [
            ("ldr r0, [r1]", "add r1, r0, r2", 3),
            ("ldr r0, [r1]", "add r1, r2, r3", 2),
            ("ldr r0, [r1]", "str r0, [r2]", 2),
            ("ldr r0, [r1]", "str r2, [r0]", 3),
            ("ldr r0, [r1]", "ldr r0, [r2]", 2),
            ("mul r0, r1, r2", "mov r3, r0", 3),
            ("sbfx r0, r2, #7, #1", "mov r3, r0", 2),
            ("and r0, r1, r2, lsl #4", "mov r3, r4", 2),
            ("and r0, r1, r2, lsl #4", "mov r3, r0", 3),
            ("ands r0, r1, r2, lsl #4", "mov r3, r4", 3),
        ] {
            let body = format!("0 <bio_step>:\n0: {first}\n4: {next}\n8: bx lr");
            assert_eq!(
                cost_paths(&body, "bio_step", Cost::M33).unwrap().1,
                pair + 3,
                "{body}"
            );
        }
    }
    #[test]
    fn zero_wait_costs_keep_taken_edge_and_stack_accesses() {
        let dump = "00000000 <bio_step>:\n0: cmp r0, #0\n2: beq.n 6 <bio_step+6>\n4: ldr r1, [r0]\n6: pop {r4, r5, pc}";
        assert_eq!(weighted_paths(dump, true).unwrap(), (9, 10, 4));
    }
    #[test]
    fn branches_returns_and_unknown_control() {
        let header = "00000000 <bio_step>:\n";
        let bounds = |lines: &str| path_bounds(&format!("{header}{lines}"));
        assert_eq!(
            bounds("0: cmp r0, #0\n2: beq.n 6 <bio_step+6>\n4: adds r0, #1\n6: bx lr").unwrap(),
            (3, 4, 4)
        );
        for code in [
            "0: b.n 0",
            "0: bl 4",
            "0: bx r3",
            "0: ldr pc, [r0]",
            "0: it eq",
            "0: b 40",
        ] {
            assert!(bounds(code).is_err(), "{code}");
        }
    }
}
