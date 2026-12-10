//! Exhaustive timing of enabled GPIO register reads on the gated core clock.
mod gaps;
use crate::{disassembly::image_from_listing, file_hash::sha256, timing::oracle::Bridge};
use clap::Parser;
use gaps::{Edge, intervals};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Parser)]
#[command(
    name = "bio2rtl analyze-sampling",
    about = "Prove GPIO read intervals against the official BIO RTL for arbitrary levels of one external input."
)]
struct Args {
    #[arg(long)]
    bridge: PathBuf,
    #[arg(long)]
    dis: PathBuf,
    #[arg(long)]
    firmware: PathBuf,
    #[arg(long, value_parser=clap::value_parser!(u8).range(0..32))]
    input_gpio: u8,
    #[arg(long)]
    sync_bypass_mask: u32,
    #[arg(long)]
    report: PathBuf,
    /// Compare first and subsequent read intervals with a saved RTL regression.
    #[arg(long)]
    baseline: Option<PathBuf>,
}

pub(crate) fn run(args: &[std::ffi::OsString]) -> Result<(String, u8), String> {
    analyze(Args::parse_from(args)).map_err(|e| e.to_string())
}

fn analyze(args: Args) -> Result<(String, u8), Box<dyn std::error::Error>> {
    let image = image_from_listing(&args.dis)?;
    if !image.zero_filled_ranges.is_empty() || image.bytes != fs::read(&args.firmware)? {
        return Err("requires a complete listing matching the actual executable image".into());
    }
    let mut bridge = Bridge::open(
        &args.bridge,
        &args.firmware,
        256,
        Some(args.sync_bypass_mask),
        None,
    )?;
    let initial = bridge.read()?;
    if initial.id != 0 || initial.gpio_read_pc != Some(-1) {
        return Err("requires the checkpoint bridge with gated GPIO read telemetry".into());
    }
    let mut graph = Vec::new();
    let mut discovered = 1;
    let mut after_read = BTreeMap::<i64, Vec<usize>>::new();
    while graph.len() < discovered {
        let state = graph.len();
        let mut edges = [Edge::default(); 2];
        for (level, edge) in edges.iter_mut().enumerate() {
            let next = bridge.step(state, (level as u32) << args.input_gpio)?;
            if next.id > discovered {
                return Err("noncontiguous reference state identifiers".into());
            }
            discovered = discovered.max(next.id + 1);
            let pc = next.gpio_read_pc.ok_or("missing GPIO read telemetry")?;
            if pc < -1 || pc >= image.bytes.len() as i64 {
                return Err(format!("invalid GPIO read PC {pc}").into());
            }
            if pc >= 0 {
                after_read.entry(pc).or_default().push(next.id);
            }
            *edge = Edge {
                to: next.id,
                read: pc >= 0,
            };
        }
        graph.push(edges);
    }
    let control_paths: BTreeMap<_, _> = after_read
        .iter_mut()
        .map(|(pc, states)| {
            states.sort_unstable();
            states.dedup();
            (pc, intervals(&graph, states))
        })
        .collect();
    let mut report = json!({
        "schema":"bio2rtl-clocked-gpio-sampling-v1","status":"PASS",
        "proof_basis":crate::timing::oracle::PROJECTED_PROOF,"full_rtl_projection_proof":"NOT_PROVED",
        "property":"Exact interval analysis of the official register-file GPIO read enables sampled on gated clock rising edges. Includes all binary GPIO input histories following APB start.",
        "reference":"baochip/bio-sim 7e9c9615e1c900c7ddae1c4645a87078b217abc3",
        "bridge_sha256":sha256(&args.bridge)?, "firmware_sha256":sha256(&args.firmware)?, "listing_sha256":sha256(&args.dis)?,
        "input_gpio":args.input_gpio, "gpio_sync_bypass_mask":args.sync_bypass_mask,"fclk_hz":1000000,
        "input_contract":"Core 0, upstream reset/load/start, fixed sync setting and idle host. External pin can take either value at every half-clock including the first, other external inputs are zero. Driven pins loop back.",
        "units":"half fclk cycles (500 ns). Successful register reads do not by themselves establish pad pulse-detection or functional circuit equivalence.",
        "reachable_official_states":graph.len(),"half_clock_transitions":bridge.transitions(),
        "first_read_from_start":intervals(&graph, &[0]),"next_read_by_previous_pc":control_paths
    });
    if let Some(path) = args.baseline {
        let expected: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
        let case = expected["cases"]
            .as_array()
            .ok_or("missing baseline cases")?
            .iter()
            .find(|r| {
                [
                    "firmware_sha256",
                    "fclk_hz",
                    "input_gpio",
                    "gpio_sync_bypass_mask",
                ]
                .iter()
                .all(|&k| r[k] == report[k])
            })
            .ok_or("no sampling baseline for this firmware and input configuration")?;
        for key in ["first_read_from_start", "next_read_by_previous_pc"] {
            if report[key] != case[key] {
                report["status"] = json!("FAIL");
                report["different_property"] = json!(key);
                report["expected"] = case[key].clone();
                break;
            }
        }
    }
    let text = serde_json::to_string_pretty(&report)? + "\n";
    fs::write(&args.report, text)?;
    if report["status"] != "PASS" {
        return Ok((
            format!(
                "FAIL: GPIO sampling intervals differ from the saved reference. See {}",
                args.report.display()
            ),
            1,
        ));
    }
    Ok((
        format!(
            "PASS: {} states, {} transitions, {} GPIO read sites",
            graph.len(),
            bridge.transitions(),
            control_paths.len()
        ),
        0,
    ))
}
