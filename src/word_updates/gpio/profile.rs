//! Opt-in stage measurements for an isolated CLI process.
use std::time::Instant;

pub(crate) struct Profile(Option<Instant>);

impl Profile {
    pub(crate) fn start() -> Self {
        Self(std::env::var_os("BIO2RTL_PROFILE_WORDS").map(|_| Instant::now()))
    }
    pub(crate) fn mark(&mut self, stage: &str, count: usize) {
        let Some(start) = &mut self.0 else { return };
        let elapsed = start.elapsed().as_secs_f64();
        let high_water = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmHWM:"))?
                    .split_whitespace()
                    .nth(1)?
                    .parse::<usize>()
                    .ok()
            });
        eprintln!(
            "BIO2RTL_WORD_STAGE {}",
            serde_json::json!({"stage":stage,"seconds":elapsed,"items":count,"process_high_water_kib":high_water})
        );
        *start = Instant::now();
    }
}
