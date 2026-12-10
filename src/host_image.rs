//! Prepare the target core's instruction RAM independently of circuit synthesis.
use crate::disassembly::image_from_listing;
use clap::{Parser, ValueEnum};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

const IMEM_BYTES: usize = 4096;
// Xous BioSharedState::init fills each halfword boundary with C.J 0.
const SELF_JUMP: u16 = 0xa001;

#[derive(Clone, Copy, ValueEnum)]
enum Layout {
    /// Every byte of the selected 4 KiB RAM is supplied by the host.
    FullBank,
    /// The Dabao console owns a 0xf00-byte code buffer and zero-pads uploads.
    DabaoConsole,
}

#[derive(Parser)]
#[command(
    name = "bio2rtl prepare-imem",
    about = "Prepare a target-core load image and print its contract as JSON."
)]
struct Prepare {
    /// Executable disassembly linked at byte zero.
    listing: PathBuf,
    /// Independently linked raw .text binary; all bytes must match the listing.
    #[arg(long)]
    firmware: PathBuf,
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=3))]
    core: u8,
    #[arg(long, value_enum, default_value = "full-bank")]
    layout: Layout,
    /// Output image. An existing identical image may be reused.
    #[arg(long)]
    out: PathBuf,
}

fn load_image(
    listing: &Path,
    firmware: &Path,
    capacity: usize,
    fill: u16,
) -> Result<(Vec<u8>, usize), String> {
    let executable = image_from_listing(listing).map_err(|e| e.to_string())?;
    let linked = fs::read(firmware).map_err(|e| format!("{}: {e}", firmware.display()))?;
    if !executable.zero_filled_ranges.is_empty() || executable.bytes != linked {
        return Err(
            "linked firmware must match every byte of the contiguous executable listing".into(),
        );
    }
    let end = linked.len();
    if end > capacity {
        return Err(format!(
            "linked firmware uses {end} bytes; this load layout has {capacity}"
        ));
    }
    let mut image = linked;
    for _ in end / 2..capacity / 2 {
        image.extend(fill.to_le_bytes());
    }
    Ok((image, end))
}

fn publish(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::fs::File;
    let mut staging = path.as_os_str().to_owned();
    staging.push(format!(".{}.tmp", std::process::id()));
    let staging = PathBuf::from(staging);
    let mut file = File::create_new(&staging)?;
    let result = file
        .write_all(bytes)
        .and_then(|()| fs::hard_link(&staging, path));
    drop(file);
    fs::remove_file(staging)?;
    match result {
        Err(e) if e.kind() == ErrorKind::AlreadyExists && fs::read(path)? == bytes => Ok(()),
        other => other,
    }
}

pub(crate) fn run(args: &[OsString]) -> Result<String, String> {
    let args = Prepare::parse_from(args);
    let (capacity, fill) = match args.layout {
        Layout::FullBank => (IMEM_BYTES, SELF_JUMP),
        Layout::DabaoConsole => (0xf00, 0),
    };
    let (image, end) = load_image(&args.listing, &args.firmware, capacity, fill)?;
    publish(&args.out, &image).map_err(|e| format!("{}: {e}", args.out.display()))?;
    let contract = json!({
        "schema":"bio2rtl.imem-load.v1", "core":args.core,
        "layout": args.layout.to_possible_value().unwrap().get_name(),
        "program":{"byte_range":[0,end], "sha256":format!("{:x}", Sha256::digest(&image[..end]))},
        "image":{"byte_range":[0,capacity], "sha256":format!("{:x}",Sha256::digest(&image)),
                 "word_bytes":4, "byte_order":"little", "fill_byte_range":[end,capacity],
                 "fill_halfword":fill, "outside_image":[capacity,IMEM_BYTES], "ranges":"half-open"},
        "host":{"before_load":["exclusive access to target IMEM", "target core stopped and its host RAM port active"],
                "word_count":capacity/4,
                "operations":["write consecutive full words starting at byte zero",
                              "compare readback of every loaded word with the image before accepting the load"],
                "written_resources":[format!("imem{}",args.core)],
                "start":"separate execution contract"},
        "proof_scope":"instruction memory preparation only; GPIO, FIFO, events, clocks, reset and run control require their own execution contract"
    });
    serde_json::to_string_pretty(&contract).map_err(|e| e.to_string())
}
