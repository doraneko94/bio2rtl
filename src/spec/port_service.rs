//! Characterize a linked, timer-polled GPIO service at the configured CPU clock.
use super::*;
use cpu_paths::Cost;
use sha2::{Digest, Sha256};
use std::process::Command;

struct Ins<'a> {
    pc: u64,
    op: &'a str,
    args: &'a str,
    comment: &'a str,
}

fn instructions(s: &str) -> Vec<Ins<'_>> {
    s.lines()
        .filter_map(|line| {
            let (addr, ins) = line.trim().split_once(':')?;
            let pc = u64::from_str_radix(addr, 16).ok()?;
            let (code, comment) = ins.split_once(';').unwrap_or((ins, ""));
            let code = code.trim();
            let (mnemonic, args) = code.split_once(char::is_whitespace).unwrap_or((code, ""));
            Some(Ins {
                pc,
                op: mnemonic.split('.').next()?,
                args: args.trim(),
                comment: comment.trim(),
            })
        })
        .collect()
}
fn symbol<'a>(listing: &'a str, name: &str) -> Result<&'a str> {
    let start = listing
        .find(&format!(" <{name}>:\n"))
        .ok_or("missing linked symbol")?;
    let text = listing[..start]
        .rfind('\n')
        .map_or(listing, |i| &listing[i + 1..]);
    Ok(text.split("\n\n").next().unwrap())
}
fn target(i: &Ins, avr: bool) -> Result<u64> {
    let s = if avr { i.comment } else { i.args };
    Ok(u64::from_str_radix(
        s.split_whitespace()
            .next()
            .ok_or("missing branch target")?
            .trim_start_matches("0x"),
        16,
    )?)
}

pub(super) fn avr_weight(op: &str) -> Result<usize> {
    Ok(match op {
        "push" | "pop" | "adiw" | "sbiw" | "rjmp" => 2,
        "lds" | "ldd" => 3, // AVRxt direct/displaced loads from internal RAM
        "sts" | "std" => 2,
        "bld" | "bst" => 1,
        "ldi" | "in" | "out" | "mov" | "movw" | "eor" | "and" | "andi" | "or" | "ori" | "add"
        | "adc" | "sub" | "subi" | "sbc" | "sbci" | "lsr" | "ror" | "lsl" | "rol" | "cp"
        | "cpc" | "cpi" | "dec" | "inc" | "com" | "neg" => 1,
        _ => return Err(format!("unmodeled AVR instruction {op}").into()),
    })
}

fn avr_skip(op: &str) -> bool {
    matches!(op, "sbrc" | "sbrs" | "cpse")
}

// Summarize the extra traversals only when the straight-line body has a
// private constant induction variable and a single entry through its LDI.
fn counted_shift(code: &[Ins], start: usize, end: usize) -> Result<Option<usize>> {
    if start == 0 || start + 1 >= end {
        return Ok(None);
    }
    let init = &code[start - 1];
    let dec = &code[end - 1];
    let Some((reg, k)) = init.args.split_once(',') else {
        return Ok(None);
    };
    let shift_register = |i: &Ins| match i.op {
        "lsr" | "ror" | "lsl" | "rol" => i.args != reg,
        // Objdump can print the underlying ADD/ADC instead of LSL/ROL.
        "add" | "adc" => i
            .args
            .split_once(',')
            .is_some_and(|(left, right)| left == right.trim() && left != reg),
        _ => false,
    };
    if init.op != "ldi"
        || dec.op != "dec"
        || dec.args != reg
        || !code[start..end - 1].iter().all(shift_register)
    {
        return Ok(None);
    }
    let body = code[start].pc..=code[end].pc;
    for (index, i) in code.iter().enumerate() {
        if index == end {
            continue;
        }
        if (i.op.starts_with("br") || i.op == "rjmp") && body.contains(&target(i, true)?)
            || avr_skip(i.op) && code.get(index + 2).is_some_and(|to| body.contains(&to.pc))
        {
            return Err("alternate entry to counted shift".into());
        }
    }
    let k = u8::from_str_radix(k.trim().trim_start_matches("0x"), 16)?;
    let trips = if k == 0 { 256 } else { usize::from(k) };
    Ok(Some((trips - 1) * (end - start + 2) + 1))
}

fn avr_work(code: &[Ins]) -> Result<(u64, u64)> {
    let index: BTreeMap<_, _> = code
        .iter()
        .enumerate()
        .map(|(i, ins)| (ins.pc, i))
        .collect();
    let entry = code.first().ok_or("empty AVR worker")?.pc;
    let (lo, hi, _) = cpu_paths::weighted_cfg(entry, |pc| {
        let n = *index.get(&pc).ok_or("AVR path leaves the worker")?;
        let i = &code[n];
        let ahead = |k| {
            code.get(n + k)
                .map(|ins: &Ins| ins.pc)
                .ok_or("missing AVR successor")
        };
        match i.op {
            "ret" => Ok(vec![(None, 4)]),
            "rjmp" => Ok(vec![(Some(target(i, true)?), 2)]),
            // AVR GCC reserves stack space by calling the immediately following instruction.
            "rcall" if target(i, true)? == ahead(1)? => Ok(vec![(Some(ahead(1)?), 4)]),
            op if avr_skip(op) => {
                let next = ahead(1)?;
                let after = ahead(2)?;
                let cost = match after.checked_sub(next) {
                    Some(2) => 2,
                    Some(4) => 3,
                    _ => return Err("unknown width of skipped instruction".into()),
                };
                Ok(vec![(Some(next), 1), (Some(after), cost)])
            }
            op if matches!(
                op,
                "breq"
                    | "brne"
                    | "brcs"
                    | "brcc"
                    | "brlo"
                    | "brsh"
                    | "brge"
                    | "brlt"
                    | "brmi"
                    | "brpl"
            ) =>
            {
                let dest = target(i, true)?;
                if op == "brne" && dest < pc {
                    let begin = *index.get(&dest).ok_or("invalid branch target")?;
                    if let Some(cost) = counted_shift(code, begin, n)? {
                        return Ok(vec![(Some(ahead(1)?), cost)]);
                    }
                }
                Ok(vec![(Some(dest), 2), (Some(ahead(1)?), 1)])
            }
            op => Ok(vec![(Some(ahead(1)?), avr_weight(op)?)]),
        }
    })?;
    Ok((lo as u64, hi as u64))
}

fn characterize(listing: &str, avr: bool, hz: u64, configured: u64) -> Result<Value> {
    let work = symbol(listing, "bio_service_work")?;
    let main = instructions(symbol(listing, "main")?);
    let call = main
        .iter()
        .position(|i| {
            matches!(i.op, "call" | "bl")
                && (i.args.contains("<bio_service_work>")
                    || i.comment.contains("<bio_service_work>"))
        })
        .ok_or("unrecognized dispatch")?;
    let back = main
        .get(call + 1)
        .filter(|i| matches!(i.op, "b" | "rjmp"))
        .ok_or("missing poll back edge")?;
    let start = target(back, avr)?;
    let poll = &main[main[..call]
        .iter()
        .position(|i| i.pc == start)
        .ok_or("unknown poll target")?..call];
    let ops = poll.iter().map(|i| i.op).collect::<Vec<_>>();
    let (low, high, miss, dispatch, source, conditions) = if avr {
        if ops != ["lds", "sbrs", "rjmp"]
            || target(&poll[2], true)? != start
            || !poll[0].args.ends_with("0x0A0B")
            || poll[0].args.split(',').next() != poll[1].args.split(',').next()
            || !poll[1].args.ends_with(", 0")
        {
            return Err("unrecognized TCA overflow poll".into());
        }
        let (lo, hi) = avr_work(&instructions(work))?;
        (
            lo,
            hi,
            3 + 1 + 2,
            3 + 2 + 4 + 2,
            "https://ww1.microchip.com/downloads/en/DeviceDoc/AVR-InstructionSet-Manual-DS40002198.pdf",
            "AVRxt, 4 MHz reset clock, IRQ disabled. Single-cycle ALU/virtual port, direct/displaced SRAM loads three cycles and stores two, push/pop at two, call/return at four. No NVM stalls or other bus activity.",
        )
    } else {
        if !ops.starts_with(&["ldr", "tst", "beq"])
            || target(&poll[2], false)? != start
            || !poll[0].args.ends_with("#16]")
        {
            return Err("unrecognized TIM3 overflow poll".into());
        }
        let mut extra = 0;
        for i in &poll[3..] {
            if !matches!(i.op, "movs" | "orrs" | "mov") {
                return Err("unknown dispatch argument preparation".into());
            }
            extra += 1;
        }
        let (lo, hi, _) = cpu_paths::cost_paths(work, "bio_service_work", Cost::M0)?;
        (
            lo as u64 + 2, // one APB write to TIM3_SR per service
            hi as u64 + 2,
            4 + 1 + 2,
            4 + 1 + 1 + extra + 3 + 2,
            "https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf",
            "HSI16, AHB/APB DIV1, voltage range 1, flash 0 WS, IRQ disabled. M0+ zero-wait SRAM and AHB GPIO. Budget two further clocks for each TIM3 APB transfer, including both polls and the worker acknowledge. No DMA or flash stalls.",
        )
    };
    let n = high + miss + dispatch + 1;
    Ok(
        json!({"model_class":"CONDITIONAL_ESTIMATE","work_cycles_lower":low,"work_cycles_upper":high,"static_worker_instructions":instructions(work).iter().filter(|i|!i.op.is_empty()).count(),"poll_miss_cycles":miss,"dispatch_cycles":dispatch,"minimum_period_clocks":n,"maximum_estimated_sampling_hz":hz/n,"work_and_dispatch_ns_ceiling":((n-1)*1_000_000_000).div_ceil(hz),"under_budget_at_configured_period":configured>=n,"discrete_period_counts":[n,65536],"conditions":conditions,"source":source,"guaranteed_sample_hz":null,"measured_sample_hz":null,"event_loss":"Timer flag coalesces. Pad delay and asynchronous input aperture remain open."}),
    )
}
pub(super) fn build(dir: &Path, packs: &Path, c: &Value) -> Result<Value> {
    let device = c["devices"]
        .as_object()
        .and_then(|o| o.keys().next())
        .ok_or("missing port target")?;
    let folder = format!("port-{device}");
    let work = dir.join(&folder);
    let script = work.join("link.sh");
    fs::write(&script, include_str!("sample_port/link.sh"))?;
    fs::write(work.join("stm32.ld"), include_str!("sample_port/stm32.ld"))?;
    let output = Command::new("bash")
        .arg(script)
        .arg(dir)
        .arg(packs)
        .arg(device)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    let dump = fs::read_to_string(work.join("service.dis"))?;
    let bound = characterize(
        &dump,
        device == "AVR32DA28",
        c["timing"]["clock_hz"].as_u64().ok_or("no clock")?,
        c["timing"]["counts"].as_u64().ok_or("no reload")?,
    )
    .unwrap_or_else(|e| json!({"status":"UNKNOWN","reason":e.to_string()}));
    Ok(
        json!({"elf":format!("{folder}/service.elf"),"elf_sha256":format!("{:x}",Sha256::digest(fs::read(work.join("service.elf"))?)),"conditional":bound}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avr_paths_follow_rejoins_and_charge_the_width_of_skipped_instructions() {
        let join = "0: sbrc r2, 0\n2: rjmp .+2 ; 0x6\n4: ret\n6: rjmp .-4 ; 0x4";
        assert_eq!(avr_work(&instructions(join)).unwrap(), (6, 9));
        let skip = "0: cpse r3,r3\n2: lds r4,0x7000\n6: ret";
        assert_eq!(avr_work(&instructions(skip)).unwrap(), (7, 8));
        assert!(avr_work(&instructions(&join.replace("0x4", "0x2"))).is_err());
        let bad_init =
            "0: sbrc r2,0\n2: ldi r20,0x03\n4: lsr r18\n6: dec r20\n8: brne .-6 ; 0x4\na: ret";
        assert!(avr_work(&instructions(bad_init)).is_err());
    }
    #[test]
    fn counted_avr_loop_requires_a_private_induction_variable() {
        let asm = "0: ldi r20, 0x03\n2: lsr r18\n4: dec r20\n6: brne .-6 ; 0x2 <loop>\n8: ret";
        assert_eq!(avr_work(&instructions(asm)).unwrap(), (16, 16));
        assert_eq!(
            avr_work(&instructions(&asm.replace("lsr r18", "add r18, r18"))).unwrap(),
            (16, 16)
        );
        assert!(avr_work(&instructions(&asm.replace("lsr r18", "adc r20, r20"))).is_err());
        assert!(avr_work(&instructions(&asm.replace("lsr r18", "lsr r20"))).is_err());
        assert!(avr_work(&instructions(&asm.replace("ldi", "mov"))).is_err());
    }
}
