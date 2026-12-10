//! Image-level service timing. GPIO mapping and the update come from the same
//! cone as the ordinary CPU configuration; the pacing resource is core-local.
use super::*;
use sha2::{Digest, Sha256};
use std::process::Command;

fn run(dir: &Path, tool: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(tool).current_dir(dir).args(args).output()?;
    if !out.status.success() {
        return Err(format!(
            "{tool} {args:?}: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

pub(super) fn sample_counts(period: &Value, hz: u64) -> Result<(u64, &'static str)> {
    if period.is_null() {
        return Ok((
            hz / 1000,
            "Bench setting of 1 ksample/s; source clock unknown",
        ));
    }
    let clocks = period["numerator"]
        .as_u64()
        .ok_or("invalid sample period")?
        .checked_mul(hz)
        .ok_or("period overflow")?;
    let den = period["denominator"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("invalid sample frequency")?;
    if clocks % den != 0 || !(2..=1 << 24).contains(&(clocks / den)) {
        return Err("Source period cannot be set exactly on the 24-bit SysTick".into());
    }
    Ok((clocks / den, "Associated host project"))
}

pub(super) fn build(
    dir: &Path,
    kernel: &cpu::Kernel,
    c: &Value,
    contract: &Value,
) -> Result<Value> {
    let core = c["assignments"][0]["cpu_core"]
        .as_str()
        .ok_or("missing CPU")?;
    let Some(board_pins) = kernel.board_mapping() else {
        return Ok(
            json!({"devices":c["devices"],"status":"BOARD_PIN_LIMIT","reason":"The Pico header cannot expose this package configuration."}),
        );
    };
    let m0 = core == "cortex-m0plus";
    let board = match core {
        "cortex-m0plus" => "pico",
        "cortex-m33" => "pico2",
        _ => return Err("unsupported board".into()),
    };
    let hz = c["timing"]["clk_sys_hz"].as_u64().ok_or("missing clock")?;
    if contract["sample_period_seconds"].is_null()
        && contract["quantum_divider_raw"]
            .as_u64()
            .is_some_and(|q| q < 65536 || q & 65535 != 0)
    {
        return Ok(
            json!({"devices":c["devices"],"status":"UNREPRESENTABLE_PERIOD","reason":"A fixed SysTick reload does not model this Quantum setting."}),
        );
    }
    let (count, origin) = match sample_counts(&contract["sample_period_seconds"], hz) {
        Ok(v) => v,
        Err(e) => {
            return Ok(
                json!({"devices":c["devices"],"status":"UNREPRESENTABLE_PERIOD","reason":e.to_string()}),
            );
        }
    };
    let folder = format!("service-{board}");
    let work = dir.join(&folder);
    fs::create_dir_all(&work)?;
    for (name, body) in [
        (
            "CMakeLists.txt",
            include_str!("pico_service/CMakeLists.txt"),
        ),
        ("service.c", include_str!("pico_service/service.c")),
        ("poll.S", include_str!("pico_service/poll.S")),
    ] {
        fs::write(work.join(name), body)?;
    }
    fs::copy(
        dir.join(c["pico_sdk_startup_c"].as_str().ok_or("missing update")?),
        work.join("update.c"),
    )?;
    fs::write(
        work.join("wiring.h"),
        kernel.service_wiring(&board_pins, hz, count)?,
    )?;
    let log = run(
        &work,
        "cmake",
        &[
            "-S",
            ".",
            "-B",
            "sdk",
            "-G",
            "Ninja",
            &format!("-DPICO_BOARD={board}"),
            "-DCMAKE_BUILD_TYPE=Release",
            "-DFETCHCONTENT_FULLY_DISCONNECTED=ON",
            "-DBIO_TRACE_SAMPLES=OFF",
        ],
    )?;
    fs::write(work.join("configure.log"), log)?;
    fs::write(
        work.join("build.log"),
        run(
            &work,
            "cmake",
            &["--build", "sdk", "--target", "service", "--parallel", "4"],
        )?,
    )?;
    let elf = "sdk/service.elf";
    let listing = |sym| {
        run(
            &work,
            "arm-none-eabi-objdump",
            &[
                "-d",
                "--no-show-raw-insn",
                &format!("--disassemble={sym}"),
                elf,
            ],
        )
    };
    let symbols = run(&work, "arm-none-eabi-nm", &["-n", "-S", elf])?;
    fs::write(work.join("service.nm"), &symbols)?;
    let body = listing("bio_service_work")?;
    let poll = listing("bio_poll")?;
    fs::write(work.join("service.dis"), format!("{poll}{body}"))?;
    let evidence = |path: &str| -> Result<Value> {
        Ok(
            json!({"path":format!("{folder}/{path}"),"sha256":format!("{:x}",Sha256::digest(fs::read(work.join(path))?))}),
        )
    };
    let mut result = json!({"devices":c["devices"],"board":board,"implementation":"Exclusive CPU with SRAM service and SysTick","settings":{"clock_hz":hz,"reload":count-1,"period_source":origin,"configured_sample_hz":{"numerator":hz,"denominator":count}},"gpio_bio_to_board":c["assignments"][0]["gpio_bio_to_pico"],"resources":"Core 0, SysTick, SIO, SRAM. Core 1 parked; no DMA or FIFO.","payload_to_accelerators_bytes":0,"price":c["price"],"module_offer":c["module_offer"],"assembly_components_price":c["assembly_components_price"],"production_bom_requirements":c["production_bom_requirements"],"elf":evidence(elf)?,"symbols":evidence("service.nm")?,"uf2":evidence("sdk/service.uf2")?,"disassembly":evidence("service.dis")?,"hardware":"NOT_TESTED","source_pad_time_match":"UNKNOWN","guaranteed_sample_hz":null,"measured_sample_hz":null,"qualification":"Initialized fixed-direction sampled transfer. Source boot and unreported physical conditions remain separate."});
    let loads = run(
        &work,
        "arm-none-eabi-readelf",
        &["--wide", "--program-headers", elf],
    )?;
    let image = super::flash::footprint(&loads)?;
    let (catalog, _) = crate::deploy::selection::catalog(None)?;
    super::flash::select(
        &mut result,
        catalog.as_array().ok_or("missing catalog")?,
        image,
    )?;
    let checked = (|| -> Result<Value> {
        for (s, name) in [(&body, "bio_service_work"), (&poll, "bio_poll")] {
            let line = s
                .lines()
                .find(|l| l.ends_with(&format!("<{name}>:")))
                .ok_or("missing linked service")?;
            let pc = u64::from_str_radix(line.split_whitespace().next().unwrap(), 16)?;
            if !(0x20000000..if m0 { 0x20042000 } else { 0x20082000 }).contains(&pc) {
                return Err("service not in SRAM".into());
            }
        }
        let ram_end = if m0 { 0x20042000 } else { 0x20082000 };
        let mut ram_state = BTreeMap::new();
        let mut stack_top = None;
        for line in symbols.lines() {
            let fields = line.split_whitespace().collect::<Vec<_>>();
            let Some(&name) = fields.last() else { continue };
            let Some(address) = fields.first().and_then(|s| u64::from_str_radix(s, 16).ok()) else {
                continue;
            };
            if name == "__StackTop" {
                stack_top = Some(address);
            }
            if name
                .strip_prefix('w')
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            {
                if fields
                    .get(1)
                    .and_then(|s| u64::from_str_radix(s, 16).ok())
                    .and_then(|size| address.checked_add(size))
                    .is_none_or(|end| end > ram_end)
                    || !(0x20000000..ram_end).contains(&address)
                {
                    return Err("retained state is outside SRAM".into());
                }
                ram_state.insert(name, address);
            }
        }
        if !stack_top.is_some_and(|s| (0x20000001..=ram_end).contains(&s)) {
            return Err("unverified stack placement".into());
        }
        for listing in [&body, &poll] {
            for line in listing.lines() {
                let Some((addr, operation)) = line.trim().split_once(':') else {
                    continue;
                };
                let Ok(pc) = u64::from_str_radix(addr, 16) else {
                    continue;
                };
                if !(0x20000000..ram_end).contains(&pc) {
                    return Err("service or literal pool outside SRAM".into());
                }
                if operation.contains("[pc,") {
                    let target = operation
                        .split_once('(')
                        .and_then(|(_, a)| a.split_whitespace().next())
                        .and_then(|s| u64::from_str_radix(s, 16).ok())
                        .ok_or("unresolved literal load")?;
                    let label = format!("{target:x}:");
                    if !listing
                        .lines()
                        .any(|l| l.trim_start().starts_with(&label) && l.contains(".word"))
                    {
                        return Err("literal load outside decoded pool".into());
                    }
                }
            }
        }
        if body
            .lines()
            .filter_map(|l| {
                l.split_once(".word").and_then(|(_, v)| {
                    u64::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok()
                })
            })
            .any(|n| (0x10000000..0x20000000).contains(&n))
        {
            return Err("service literal may reference XIP flash".into());
        }
        // Check the linked dispatch, including the destination of every branch.
        let ins = poll
            .lines()
            .filter_map(|l| {
                let (a, b) = l.trim().split_once(':')?;
                let pc = u64::from_str_radix(a, 16).ok()?;
                let (mn, args) = b.trim().split_once(char::is_whitespace)?;
                Some((pc, mn.split('.').next()?, args.trim()))
            })
            .collect::<Vec<_>>();
        let mn = ins.iter().map(|i| i.1).collect::<Vec<_>>();
        let arg = |n: usize| ins[n].2.split('@').next().unwrap().trim().replace(' ', "");
        if mn != ["mov", "ldr", "lsls", "bpl", "bl", "b"]
            || arg(0) != "r4,r0"
            || !matches!(arg(1).as_str(), "r0,[r4,#0]" | "r0,[r4]")
            || arg(2) != "r0,r0,#15"
            || !ins[4].2.ends_with("<bio_service_work>")
            || [3, 5].iter().any(|&i| {
                u64::from_str_radix(ins[i].2.split_whitespace().next().unwrap(), 16).ok()
                    != Some(ins[1].0)
            })
        {
            return Err("unrecognized linked dispatch".into());
        }
        let (lo, hi, reachable) = cpu_paths::symbol_paths(&body, "bio_service_work", false)?;
        let mut t = json!({"work_instruction_slots":{"lower":lo,"upper":hi,"reachable":reachable},"linked_sram_dispatch":true,"linked_stack_top":stack_top,"linked_state_words":ram_state});
        {
            use cpu_paths::Cost;
            let model = if m0 { Cost::M0 } else { Cost::M33 };
            let (_, cycles, _) = cpu_paths::cost_paths(&body, "bio_service_work", model)?;
            let poll_test =
                model.clocks("ldr", "", false, false)? + model.clocks("lsls", "", false, false)?;
            let miss = poll_test + model.clocks("bpl", "", true, true)?;
            let success = poll_test
                + model.clocks("bpl", "", true, false)?
                + model.clocks("bl", "", false, true)?
                + model.clocks("b", "", false, true)?;
            let min_counts = cycles + miss + success + 1; // strictly before the following wrap
            let rate = hz / min_counts as u64;
            t["conditional"] = json!({"work_cycles_upper":cycles,"poll_miss_cycles":miss,"dispatch_cycles":success,"minimum_period_clocks":min_counts,"maximum_estimated_sampling_hz":rate,"work_and_dispatch_ns_ceiling":((min_counts as u64-1)*1_000_000_000).div_ceil(hz),"under_budget_at_configured_period":count>=min_counts as u64,"discrete_period_counts":[min_counts,1u64<<24],"sample_rate_family":"clk_sys / integer period_counts","same_polarity_input_hz_upper":rate/2,"bio_clock_hz_ceiling_per_clock_in_quantum":rate,"associated_source_clock_ceiling_hz":contract["sample_period_seconds"]["numerator"].as_u64().and_then(|q|rate.checked_mul(q)),"conditions":"Zero-wait aligned SRAM, no competing masters, exceptions, debug halts or NMI, steady state. SIO load/store conservatively costed as two cycles. COUNTFLAG coalesces. Pin setup, synchronizers, board delays and source retirement are separate.","source":"https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=73"});
            let delay = min_counts as u64 - 1;
            let q = contract["sample_period_seconds"]["numerator"].as_u64();
            t["sampling_window"] = json!({
                "origin":"Steady-state processor-clock wraps; input and publication each lie within the service window, with asynchronous pad delays excluded.",
                "wrap_to_sample_or_publication_max_ticks":delay,
                "configured_max_input_detection_gap_ticks":(count >= min_counts as u64).then_some(count + delay),
                "configured_min_stable_level_for_all_phases":"Greater than the maximum input detection gap plus input synchronizer/aperture uncertainty.",
                "configured_processor_busy_wait":true,
                "core_reserved_fraction":{"numerator":1,"denominator":1},
                "source_clock_set":"Q * clk_sys / N, N integer in discrete_period_counts. For matching throughput only; phase and pad tolerance require separate qualification.",
                "source_clock_hz_lower_if_q_known":q.map(|v|json!({"numerator":v*hz,"denominator":1u64<<24})),
                "source_clock_hz_upper_if_q_known":q.map(|v|json!({"numerator":v*hz,"denominator":min_counts})),
                "theoretical_same_polarity_limit_basis":"At most one transition of each polarity per two observed samples; input pulse capture depends on phase."});
            if !m0 {
                t["conditional"]["conditions"] = "Conditional single-issue M33 scenario: ALU/IT 1 tick, multiply or 4-operand ALU 2, load/store 3, doubleword 5, multiple 1+2 per register, PC refill 2, taken branch/call/return 3. Predication receives no discount. Aligned zero-wait SRAM fetch, no contention, exceptions or debug. SIO and PPB transfers assumed to complete within the modeled load/store cost. Pad and synchronizer delays excluded.".into();
                t["conditional"]["source"] =
                    "https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf".into();
            }
            t["model_class"] = "CONDITIONAL_ESTIMATE".into();
            t["image_audit"] = json!({"instruction_and_pc_literal_addresses":"SRAM","external_work_calls":0,"interrupts":"maskable IRQ disabled before polling","data_address_scope":"Linked retained symbols and literal pool inspected. Computed addresses and bus contention are runtime assumptions.","missed_wrap_detection":"COUNTFLAG coalesces multiple wraps; service cannot count missed events."});
        }
        Ok(t)
    })();
    result["path_analysis"] =
        checked.unwrap_or_else(|e| json!({"status":"UNKNOWN","reason":e.to_string()}));
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_systick_period_and_unrepresentable_cases() {
        assert_eq!(
            sample_counts(
                &json!({"numerator":256,"denominator":1_000_000}),
                120_000_000
            )
            .unwrap()
            .0,
            30720
        );
        for d in [0, 7] {
            assert!(sample_counts(&json!({"numerator":1,"denominator":d}), 120_000_000).is_err());
        }
        assert!(sample_counts(&json!({"numerator":1,"denominator":1}), 120_000_000).is_err());
    }
}
