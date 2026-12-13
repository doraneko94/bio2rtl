//! Pin observation contract shared by selection and official retirement composition.
use serde_json::{Value, json};

/// All offsets use the same rising ACLK edge T. Absolute rates require a host
/// clock and an integer divider. The caller supplies evidence of CPU progress.
pub fn io_schedule(period: Option<u64>, hz: Option<u64>) -> Value {
    json!({
        "scope":"Core 0 input and output snap, two synchronous input stages, equal phase-aligned reference clocks, no inversion or host changes. Conditional on completing exactly one transfer before the next snap.",
        "reference_clock_hz":hz,"period_aclk":period,
        "capture_rate_hz":hz.zip(period).filter(|(_,q)|*q>0).map(|(h,q)|json!({"numerator":h,"denominator":q})),
        "raw_input_edge_relative_to_snap_aclk":-2,"input_snap_edge":0,
        "released_core_edge_relative_to_snap_aclk":1,
        "data_publication_delay_in_snaps":1,"oe_publication_delay_in_snaps":1,
        "input_to_publication_aclk":period.and_then(|q|q.checked_add(2)),
        "between_publications":"DATA and OE hold. At T the old staged bank is published while the next synchronized input is captured. Operand reads use this frozen word.",
        "pulse_visibility":"A pulse must cover an acquisition edge outside its aperture. Pulses strictly between consecutive acquisition edges can be missed. The ideal phase-independent width is greater than one period, plus actual aperture and clock uncertainty.",
        "reset":"Comparison starts at an aligned initialized boundary. Reset release alone does not establish the official divider phase or boot state.",
        "physical_aperture_ps":null,"route_fmax_hz":null,"physical_timing":"UNKNOWN"
    })
}
