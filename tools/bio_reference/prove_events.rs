//! Check every legal input history of a single binary input with a minimum dwell.
//! The predeclared contract is independent of both the BIO interpreter and mapper.
mod dwell;
mod mapped_events;
mod pads;
use clap::Parser;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    error::Error,
    fs,
    path::PathBuf,
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    bridge: PathBuf,
    #[arg(long)]
    build: PathBuf,
    #[arg(long)]
    dis: PathBuf,
    #[arg(long)]
    scratch: PathBuf,
    #[arg(long)]
    firmware: PathBuf,
    #[arg(long)]
    contract: PathBuf,
    #[arg(long)]
    report: PathBuf,
    /// Derive the tight symmetric post-initialization hold on the half-clock grid.
    #[arg(long)]
    derive_common_dwell: bool,
    /// Check a saved width and adjacent counterexample on the same firmware and contract.
    #[arg(long, requires = "derive_common_dwell")]
    dwell_baseline: Option<PathBuf>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Contract {
    input_gpio: u8,
    observed_gpio_mask: u32,
    driven_gpio_mask: u32,
    initial_value: u32,
    rising_values: Vec<u32>,
    repeat_from: usize,
    minimum_high_half_cycles: usize,
    minimum_initial_low_half_cycles: Option<usize>,
    gpio_sync_bypass_mask: Option<u32>,
    minimum_low_half_cycles: usize,
}
impl Contract {
    fn validate(&self) -> Result<()> {
        if self.input_gpio >= 32
            || self.observed_gpio_mask & (1 << self.input_gpio) == 0
            || self.driven_gpio_mask & (1 << self.input_gpio) != 0
            || self.driven_gpio_mask & !self.observed_gpio_mask != 0
            || self.minimum_high_half_cycles == 0
            || self.minimum_initial_low_half_cycles == Some(0)
            || self.minimum_low_half_cycles == 0
            || self.repeat_from >= self.rising_values.len()
            || self
                .rising_values
                .iter()
                .chain([&self.initial_value])
                .any(|v| v & !self.driven_gpio_mask != 0)
        {
            return Err("invalid binary input event contract".into());
        }
        Ok(())
    }
}
use bio2rtl::timing::oracle::Bridge;
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
struct Boundary {
    state: usize,
    high: bool,
    phase: usize,
    old: u32,
    startup: bool,
}
// After a missed deadline, return the input Low and hold indefinitely. Distinguish
// an output which merely arrives late from one which never occurs on this input.
fn hold_low(
    bridge: &mut Bridge,
    contract: &Contract,
    mut state: usize,
    target: u32,
) -> Result<Value> {
    let mut seen = HashSet::new();
    while seen.insert(state) {
        let s = bridge.step(state, 0)?;
        let oe = s.oe & contract.observed_gpio_mask;
        if oe == contract.driven_gpio_mask && s.data & oe == target {
            return Ok(json!({"external":0,"target_seen_after_half_cycles":seen.len()}));
        }
        state = s.id;
    }
    Ok(json!({"external":0,"target_never_reached":true,"states_until_recurrence":seen.len()}))
}
fn prove(contract: &Contract, bridge: &mut Bridge, initial: usize) -> Result<Value> {
    let mut todo = VecDeque::from([Boundary {
        state: initial,
        high: false,
        phase: 0,
        old: contract.initial_value,
        startup: true,
    }]);
    let mut explored = HashSet::new();
    let mut predecessor = HashMap::<Boundary, (Boundary, usize)>::new();
    let mut max_latency = 0;
    let mut startup_difference = None;
    while let Some(b) = todo.pop_front() {
        if !explored.insert(b) {
            continue;
        }
        let external = if b.high { 1 << contract.input_gpio } else { 0 };
        let target = if b.high {
            contract.rising_values[b.phase]
        } else {
            b.old
        };
        let next_phase = if b.high {
            if b.phase + 1 == contract.rising_values.len() {
                contract.repeat_from
            } else {
                b.phase + 1
            }
        } else {
            b.phase
        };
        let min = if b.startup {
            contract
                .minimum_initial_low_half_cycles
                .unwrap_or(contract.minimum_low_half_cycles)
        } else if b.high {
            contract.minimum_high_half_cycles
        } else {
            contract.minimum_low_half_cycles
        };
        let mut state = b.state;
        let mut done = false;
        let mut enabled = !b.startup;
        let mut tail = HashSet::new();
        for length in 1usize.. {
            let sample = bridge.step(state, external)?;
            state = sample.id;
            let oe = sample.oe & contract.observed_gpio_mask;
            let value = sample.data & oe;
            if b.startup && oe != contract.driven_gpio_mask && startup_difference.is_none() {
                startup_difference = Some(
                    json!({"half_cycle_after_start":length,"expected_oe":contract.driven_gpio_mask,"official_oe":oe,"external":external}),
                );
            }
            if oe == contract.driven_gpio_mask {
                enabled = true
            }
            let bad = if oe != contract.driven_gpio_mask && (enabled || oe != 0) {
                Some("unexpected direction change")
            } else if value != target && (done || value != b.old) {
                Some("extra or incorrect output event")
            } else if length >= min && (!enabled || value != target) {
                Some("output failed to settle by next permitted input")
            } else {
                None
            };
            if let Some(reason) = bad {
                let mut trace = vec![json!({"external":external,"half_cycles":length})];
                let mut cur = b;
                while let Some(&(parent, interval)) = predecessor.get(&cur) {
                    trace.push(json!({"external":if parent.high{1u32<<contract.input_gpio}else{0},"half_cycles":interval}));
                    cur = parent;
                }
                trace.reverse();
                let tail = if b.high && length >= min && value != target {
                    Some(
                        hold_low(bridge, contract, state, target)
                            .unwrap_or_else(|error| json!({"diagnostic":error.to_string()})),
                    )
                } else {
                    None
                };
                return Ok(
                    json!({"post_initialization_events":"FAIL","counterexample":{"reason":reason,"input_prefix":trace,"subsequent_low_hold":tail,"boundary_state":b.state,"phase":b.phase,"external":external,"half_cycles":length,"oe":oe,"value":value,"target":target},"startup_difference":startup_difference}),
                );
            }
            if enabled && value == target && !done {
                if !b.startup && b.old != target {
                    max_latency = max_latency.max(length)
                }
                done = true;
            }
            if length >= min {
                // Exit at any legal dwell, or stay for one further half-cycle.
                // A repeated full state closes the infinite constant-input tail.
                if !tail.insert(state) {
                    break;
                }
                let next = Boundary {
                    state,
                    high: !b.high,
                    phase: next_phase,
                    old: target,
                    startup: false,
                };
                if let std::collections::hash_map::Entry::Vacant(e) = predecessor.entry(next) {
                    e.insert((b, length));
                    todo.push_back(next);
                }
            }
        }
    }
    Ok(
        json!({"post_initialization_events":"PASS","reset_to_steady_events":if startup_difference.is_some(){"FAIL"}else{"PASS"},
        "startup_difference":startup_difference,"reachable_boundaries":explored.len(),"official_half_clock_transitions":bridge.transitions(),
        "maximum_output_response_half_cycles":max_latency,"method":"reachable boundary closure with exact serialized digital states, guarded x31 projection and unbounded dwell induction"}),
    )
}
fn run(args: Args) -> Result<bool> {
    let start = std::time::Instant::now();
    let contract: Contract = serde_json::from_slice(&fs::read(&args.contract)?)?;
    contract.validate()?;
    let mapped = mapped_events::check(&args, &contract)?;
    let mut bridge = Bridge::open(
        &args.bridge,
        &args.firmware,
        contract
            .minimum_initial_low_half_cycles
            .unwrap_or(contract.minimum_low_half_cycles),
        contract.gpio_sync_bypass_mask,
        None,
    )?;
    let initial = bridge.read()?.id;
    let mut report = prove(&contract, &mut bridge, initial)?;
    if args.derive_common_dwell {
        report["derived_common_dwell"] =
            dwell::derive(&args, &contract, &mapped, &report, &mut bridge, initial)?;
    }
    report["proof_basis"] = json!(bio2rtl::timing::oracle::PROJECTED_PROOF);
    report["full_rtl_projection_proof"] = json!("NOT_PROVED");
    let mapped_pass = mapped["status"] == "PASS";
    report["mapped"] = mapped;
    report["combined_steady_event_verdict"] = json!(if mapped_pass
        && report["post_initialization_events"] == "PASS"
    {
        "PASS"
    } else {
        "FAIL"
    });
    report["status"] = json!(if mapped_pass
        && report["reset_to_steady_events"] == "PASS"
        && report["post_initialization_events"] == "PASS"
    {
        "PASS"
    } else {
        "FAIL"
    });
    report["input_dis_sha256"] = json!(bio2rtl::file_hash::sha256(&args.dis)?);
    report["reference"] = json!("baochip/bio-sim 7e9c9615e1c900c7ddae1c4645a87078b217abc3");
    report["bridge_sha256"] = json!(bio2rtl::file_hash::sha256(&args.bridge)?);
    report["firmware_sha256"] = json!(bio2rtl::file_hash::sha256(&args.firmware)?);
    report["contract"] = serde_json::from_slice(&fs::read(&args.contract)?)?;
    report["scope"] = json!(
        "Official BIO digital pads versus the supplied logical event contract. Pinned two-state Verilated initialization, one running core, reset/load/start via APB, no subsequent host access, 1 MHz fclk, half-clock input phases, GPIO synchronizer uses the configured bypass mask (default zero)."
    );
    report["elapsed_s"] = json!(start.elapsed().as_secs_f64());
    let regression = args
        .dwell_baseline
        .as_ref()
        .map(|file| dwell::check_baseline(file, &args.contract, &report));
    if let Some(result) = &regression {
        report["dwell_regression"] = match result {
            Ok(()) => json!({"status":"PASS"}),
            Err(error) => json!({"status":"FAIL","reason":error.to_string()}),
        };
    }
    let word = |key: &str| report[key].as_str().unwrap_or("unavailable");
    let mut description = format!(
        "# Independent BIO event proof\n\nOverall **{}**. Events after initialization **{}**.\n\n{}\n\nGPIO{} initially stays Low for at least {} half-clocks. The GPIO synchronization bypass mask is {:#010x}. Each subsequent High lasts at least {} half-clocks and each Low at least {} half-clocks. Both holds have unlimited maximum lengths. Other externally driven levels are zero. Faster pulses and changes off the half-clock grid are outside this proof.\n\nExpected driven GPIO mask `{:#010x}`. Rising-edge output values {:?}, repeating from index {}.\n\n",
        word("status"),
        word("combined_steady_event_verdict"),
        word("scope"),
        contract.input_gpio,
        contract
            .minimum_initial_low_half_cycles
            .unwrap_or(contract.minimum_low_half_cycles),
        contract.gpio_sync_bypass_mask.unwrap_or(0),
        contract.minimum_high_half_cycles,
        contract.minimum_low_half_cycles,
        contract.driven_gpio_mask,
        contract.rising_values,
        contract.repeat_from
    );
    if let Some(e) = report["startup_difference"].as_object() {
        description.push_str(&format!(
            "After {} half-clock(s), BIO output enable was {} and the contract required {}.\n\n",
            e["half_cycle_after_start"], e["official_oe"], e["expected_oe"]
        ));
    }
    description.push_str(bio2rtl::timing::oracle::PROJECTED_PROOF);
    if args.derive_common_dwell {
        description.push_str(&dwell::describe(&report["derived_common_dwell"]));
    }
    description.push_str("\n\n");
    description.push_str(&format!(
        "Mapped circuit **{}**. {}\n\nProof time {:.3} seconds.\n",
        report["mapped"]["status"].as_str().unwrap_or("unavailable"),
        report["mapped"]["scope"].as_str().unwrap_or(""),
        start.elapsed().as_secs_f64()
    ));
    let spec_file = args.build.join("circuit_specification.json");
    if spec_file.is_file() {
        let mut spec: Value = serde_json::from_slice(&fs::read(spec_file)?)?;
        if spec["disassembly_sha256"] != report["input_dis_sha256"] {
            return Err("circuit specification refers to a different input".into());
        }
        spec["equivalence"]["independent_bio"] = report.clone();
        spec["resources"]["independent_proof_s"] = report["elapsed_s"].clone();
        let base = fs::read_to_string(args.build.join("circuit_specification.md"))?;
        let hardware = base
            .split_once("## Interface and requested timing")
            .ok_or("missing event specification interface")?
            .1;
        description.push_str(&format!("\n## Interface and requested timing{hardware}"));
        report["circuit_specification"] = spec;
    }
    fs::write(args.report.with_extension("md"), description)?;
    fs::write(
        &args.report,
        format!("{}\n", serde_json::to_string_pretty(&report)?),
    )?;
    println!("{report}");
    if let Some(result) = regression {
        result?;
    }
    Ok(mapped_pass
        && report["reset_to_steady_events"] == "PASS"
        && (!args.derive_common_dwell || report["derived_common_dwell"]["status"] == "PASS")
        && report["post_initialization_events"] == "PASS")
}
fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
