//! Timing intent, kept separate from proof results and physical timing characterization.
mod analysis;
pub(crate) use analysis::{
    inspect, pad_update, reset_event_mask_preserved, sampled_implicit_wait,
    validate_event_instruction, validate_event_timing, writes_pad,
};
pub(crate) mod cycle;
mod gates;
mod snapped;
pub use snapped::io_schedule;
pub mod oracle;
pub(crate) mod periodic;
mod report;
mod sample_changes;
pub(crate) mod sampling;
pub(crate) fn analyze_path(path: &std::path::Path) -> Result<analysis::Analysis, String> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(analysis::inspect(&crate::disassembly::parse(&source)?))
}
pub(crate) fn record_instruction_analysis(
    dis: &std::path::Path,
    build: &std::path::Path,
    mode: Mode,
) -> Result<(), String> {
    let analysis = analyze_path(dis)?;
    if mode == Mode::EventEquivalent
        && let Some(effect) = analysis.time_or_resource_dependencies.iter().find(|s| {
            matches!(
                **s,
                "quantum_wait" | "phantom_quantum_wait" | "cycle_counter_or_core_id"
            )
        })
    {
        return Err(format!(
            "UNSUPPORTED: {effect} needs timing analysis before an event-only circuit can be generated"
        ));
    }
    std::fs::create_dir_all(build).map_err(|e| e.to_string())?;
    std::fs::write(
        build.join("instruction_timing_analysis.json"),
        serde_json::to_vec_pretty(&analysis).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
pub(crate) use report::write_spec;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    EventEquivalent,
    SampleEquivalent,
    TimingEquivalent,
    CycleEquivalent,
}

impl Mode {
    pub(crate) fn parse(mode: Option<&str>) -> Result<Self, String> {
        match mode {
            Some("io_edges" | "event-equivalent") => Ok(Self::EventEquivalent),
            Some("sample-equivalent") => Ok(Self::SampleEquivalent),
            Some("timing-equivalent") => Ok(Self::TimingEquivalent),
            Some("cycle-equivalent") => Ok(Self::CycleEquivalent),
            _ => Err("unsupported [clock].mode (use io_edges, event-equivalent, sample-equivalent, timing-equivalent or cycle-equivalent)".into()),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::EventEquivalent => "event-equivalent",
            Self::SampleEquivalent => "sample-equivalent",
            Self::TimingEquivalent => "timing-equivalent",
            Self::CycleEquivalent => "cycle-equivalent",
        }
    }
    pub(crate) fn require_event_backend(self) -> Result<(), String> {
        if self == Self::EventEquivalent {
            Ok(())
        } else {
            Err(format!(
                "UNSUPPORTED: {} requires a clocked implementation and an independent timing proof",
                self.name()
            ))
        }
    }
}

#[derive(Default, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InputWindow {
    pub min_high_ps: Option<NonZeroU64>,
    pub min_low_ps: Option<NonZeroU64>,
    pub setup_ps: Option<u64>,
    pub hold_ps: Option<u64>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pwm {
    pub preserve_start_phase: bool,
    pub period_cycles: std::num::NonZeroU32,
    pub high_cycles: std::num::NonZeroU32,
    pub first_rise_by_cycles: std::num::NonZeroU32,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SampleFilter {
    pub input: String,
    pub output: String,
    pub consecutive_samples: std::num::NonZeroU8,
    pub first_drive_by_cycles: std::num::NonZeroU32,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CycleGpio {
    pub input: String,
    pub output: String,
    pub host: String,
}

pub(crate) fn profile(cfg: &crate::project::Project) -> Result<(), String> {
    if cfg.timing.sampled_divider_restart
        && !(cfg.mode == Mode::TimingEquivalent && cfg.timing.quantum_sampled)
    {
        return Err("sampled_divider_restart requires a timing-equivalent snapped loop".into());
    }
    if cfg.mode == Mode::SampleEquivalent && !cfg.timing.quantum_sampled {
        return Err("sample-equivalent projects require [timing].quantum_sampled = true".into());
    }
    if cfg.timing.quantum_sampled {
        return crate::word_updates::gpio::sampled::profile(cfg);
    }
    if cfg.timing.acknowledge.is_some() {
        return crate::word_updates::gpio::build::profile(cfg);
    }
    if cfg.timing.sample_filter.is_some() || cfg.mode == Mode::CycleEquivalent {
        cycle::profile(cfg)
    } else if cfg.timing.cycle_gpio.is_some() {
        Err("a cycle GPIO contract requires cycle-equivalent mode".into())
    } else {
        periodic::profile(cfg)
    }
}
#[derive(Default, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum WordImplementation {
    #[default]
    Combinational,
    Simplified,
    Shared,
}
impl WordImplementation {
    pub fn is_default(&self) -> bool {
        *self == Self::Combinational
    }
}
#[derive(Default, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    /// Sample and publish the GPIO vector on core-zero Quantum boundaries.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quantum_sampled: bool,
    #[serde(default, skip_serializing_if = "WordImplementation::is_default")]
    pub word_implementation: WordImplementation,
    /// Align reset with core zero's divider restart and release the pads until the first prepared snap.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sampled_divider_restart: bool,
    /// Four-phase GPIO protocol: rising request on clock.source, named active-high acknowledgement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acknowledge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle_gpio: Option<CycleGpio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_filter: Option<SampleFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autonomous_pwm: Option<Pwm>,
    pub bio_clock_hz: Option<NonZeroU64>,
    pub gpio_sync_bypass_mask: Option<u32>,
    pub quantum_divider_raw: Option<u32>,
    pub output_max_delay_ps: Option<u64>,
    pub tolerance_ps: Option<u64>,
    #[serde(default)]
    pub inputs: BTreeMap<String, InputWindow>,
}

impl Requirements {
    pub(crate) fn parse(
        value: Option<&toml::Value>,
        pins: &BTreeSet<String>,
    ) -> Result<Self, String> {
        let spec: Self = match value {
            Some(v) => v.clone().try_into().map_err(|e| format!("[timing]: {e}"))?,
            None => Self::default(),
        };
        if let Some(name) = spec.inputs.keys().find(|name| !pins.contains(*name)) {
            return Err(format!("[timing.inputs] references undeclared pin {name}"));
        }
        Ok(spec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_modes_do_not_fall_back_to_event_compilation() {
        for mode in ["cycle-equivalent", "timing-equivalent"] {
            let mode = Mode::parse(Some(mode)).unwrap();
            assert!(
                mode.require_event_backend()
                    .unwrap_err()
                    .contains(mode.name())
            );
        }
        assert_eq!(
            Mode::parse(Some("io_edges")),
            Mode::parse(Some("event-equivalent"))
        );
    }
    #[test]
    fn validates_windows_before_compilation() {
        let pins = BTreeSet::from(["IN".to_owned()]);
        for input in [
            "[inputs.OUT]\nmin_high_ps=10",
            "[inputs.IN]\nmin_low_ps=0",
            "bio_clock_hz=-1",
            "unknown=true",
        ] {
            assert!(Requirements::parse(Some(&toml::from_str(input).unwrap()), &pins).is_err());
        }
        let cfg = Requirements::parse(
            Some(
                &toml::from_str("bio_clock_hz=1000000\n[inputs.IN]\nmin_high_ps=128000000")
                    .unwrap(),
            ),
            &pins,
        )
        .unwrap();
        assert_eq!(cfg.inputs["IN"].min_high_ps.unwrap().get(), 128000000);
    }
}
