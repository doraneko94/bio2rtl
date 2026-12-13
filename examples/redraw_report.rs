//! Regenerate presentation artifacts while preserving the archived evidence.
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("Usage: redraw_report REPORT.JSON INPUT_LABEL".into());
    }
    bio2rtl::redraw_spec_report(Path::new(&args[0]), &args[1])
}
