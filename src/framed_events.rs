//! Event choices permitted by the recovered phase and data-edge topology of a framed product.
use crate::semantic_json::{int, name};
use serde_json::Value;

pub(crate) fn level(n: i64) -> Result<i64, String> {
    match n {
        0 | 1 => Ok(n),
        _ => Err(format!("invalid scheduler level {n}")),
    }
}
pub(crate) struct FramedEvents {
    pub active: i64,
    pub phase_events: [String; 2],
    pub data_events: [String; 2],
}
impl FramedEvents {
    pub fn read(t: &Value) -> Result<Self, String> {
        Ok(Self {
            active: level(int(&t["active_phase_level"])?)?,
            phase_events: [
                name(&t["phase_events"]["0"])?.into(),
                name(&t["phase_events"]["1"])?.into(),
            ],
            data_events: [
                name(&t["data_events"]["FALL"])?.into(),
                name(&t["data_events"]["RISE"])?.into(),
            ],
        })
    }
    pub fn actions(&self, phase: i64, data: i64, busy: bool, open: &str) -> Vec<(&str, i64, i64)> {
        let mut out = Vec::with_capacity(3);
        if busy {
            let event = self.phase_events[phase as usize].as_str();
            if phase != self.active {
                out.extend([(event, 1 - phase, 0), (event, 1 - phase, 1)]);
            } else {
                out.push((event, 1 - phase, data));
            }
        }
        if phase == self.active {
            let event = self.data_events[(1 - data) as usize].as_str();
            if busy || event == open {
                out.push((event, phase, 1 - data));
            }
        }
        out
    }
}
