//! A closed autonomous orbit is a finite prefix and an indefinitely repeated suffix.
use super::{Error, Result};
use crate::{project::Project, timing::oracle::Bridge};
use std::{collections::HashMap, path::Path};

#[derive(Clone)]
pub(super) struct Orbit {
    // bit 1 is output enable, bit 0 is the driven value
    pub values: Vec<u8>,
    pub repeat: usize,
}
impl Orbit {
    pub fn at(&self, t: usize) -> u8 {
        if t < self.repeat {
            self.values[t]
        } else {
            self.values[self.repeat + (t - self.repeat) % (self.values.len() - self.repeat)]
        }
    }
    pub fn compress(&self) -> Self {
        let tail = &self.values[self.repeat..];
        let period = (1..=tail.len())
            .find(|&p| {
                tail.len().is_multiple_of(p)
                    && tail.iter().enumerate().all(|(i, v)| *v == tail[i % p])
            })
            .unwrap();
        let mut first = self.repeat;
        while first > 0 && self.at(first - 1) == self.at(first - 1 + period) {
            first -= 1;
        }
        Self {
            values: (0..first + period).map(|i| self.at(i)).collect(),
            repeat: first,
        }
    }
    pub fn check_pwm(&self, cfg: &Project) -> Result<()> {
        let req = cfg
            .timing
            .autonomous_pwm
            .as_ref()
            .ok_or("missing PWM contract")?;
        let period = req.period_cycles.get() as usize;
        let high = req.high_cycles.get() as usize;
        let first = self
            .values
            .iter()
            .position(|&v| v == 3)
            .ok_or("FAIL: no driven High")?;
        let start = &self.values[..first];
        let oe = start
            .iter()
            .position(|&v| v == 2)
            .ok_or("FAIL: missing initial Low drive")?;
        if self.values[0] != 0
            || start[..oe].iter().any(|&v| v != 0)
            || start[oe..].iter().any(|&v| v != 2)
            || first > req.first_rise_by_cycles.get() as usize
        {
            return Err("FAIL: startup order or first-rise deadline".into());
        }
        // For 0 < H < P the required bit stream has fundamental period P.
        let compact = self.compress();
        if compact.values.len() - compact.repeat != period {
            return Err("FAIL: PWM period differs from contract".into());
        }
        for i in first..compact.repeat.max(first) + period {
            if self.at(i) != if (i - first) % period < high { 3 } else { 2 } {
                return Err(format!("FAIL: PWM width or drive error at cycle {i}").into());
            }
        }
        Ok(())
    }
}

// No explicit input or host transactions. The official model still executes
// phantom register accesses with the specified reset/empty FIFO state.
pub(super) fn check_program(bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return Err("UNSUPPORTED: requires a word-aligned RV32I image".into());
    }
    for (i, &b) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let w = u32::from_le_bytes(b);
        let rd = (w >> 7) & 31;
        let rs = (w >> 15) & 31;
        let op = w & 127;
        let supported = match op {
            0x37 => rd < 16,
            0x13 => {
                ((w >> 12) & 7 == 0 || ((w >> 12) & 7 == 1 && w >> 25 == 0))
                    && rs < 16
                    && (rd < 16 || (20..=26).contains(&rd))
            }
            0x6f => rd == 0,
            _ => false,
        };
        if !supported {
            return Err(format!(
                "UNSUPPORTED: autonomous GPIO profile instruction at {:#x}",
                i * 4
            )
            .into());
        }
        if op == 0x6f {
            let offset = (((w >> 31) << 20)
                | (((w >> 12) & 255) << 12)
                | (((w >> 20) & 1) << 11)
                | (((w >> 21) & 1023) << 1)) as i32;
            let dest = i as i64 * 4 + ((offset << 11) >> 11) as i64;
            if dest < 0 || dest as usize >= bytes.len() || dest % 4 != 0 {
                return Err("UNSUPPORTED: jump outside the validated image".into());
            }
        } else if i + 1 == bytes.len() / 4 {
            return Err("UNSUPPORTED: execution may fall outside firmware".into());
        }
    }
    Ok(())
}

pub(super) fn explore(bridge: &Path, firmware: &Path, cfg: &Project) -> Result<Orbit> {
    let mask = 1u32 << cfg.io[0].gpio;
    let mut oracle = Bridge::open(
        bridge,
        firmware,
        512,
        cfg.timing.gpio_sync_bypass_mask,
        cfg.timing.quantum_divider_raw,
    )?;
    let mut s = oracle.read()?;
    let sample = |oe: u32, data: u32| -> Result<u8> {
        if oe & !mask != 0 {
            return Err("FAIL: firmware drives undeclared GPIO".into());
        }
        Ok((u8::from(oe & mask != 0) << 1) | u8::from(data & oe & mask != 0))
    };
    let mut ids = HashMap::new();
    let mut values = Vec::new();
    loop {
        if let Some(&repeat) = ids.get(&s.id) {
            return Ok(Orbit { values, repeat });
        }
        if cfg.timing.quantum_divider_raw.is_none() && ids.len() == 16_384 {
            return Err(
                "UNSUPPORTED: official immediate-output orbit exceeds 16384 clock cycles".into(),
            );
        }
        ids.insert(s.id, values.len());
        values.push(sample(s.oe, s.data)?);
        let rise = oracle.step(s.id, 0)?;
        s = oracle.step(rise.id, 0)?;
        if sample(rise.oe, rise.data)? != sample(s.oe, s.data)? {
            return Err(Error::from("UNSUPPORTED: output changes on falling edge"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minimizes_prefix_and_period_without_losing_initial_direction() {
        let waveform = Orbit {
            values: vec![0, 2, 3, 2, 3, 2, 3, 2, 3, 2],
            repeat: 4,
        };
        let compact = waveform.compress();
        assert_eq!((compact.repeat, compact.values.len()), (1, 3));
        assert!((0..100).all(|i| compact.at(i) == waveform.at(i)));
    }
    #[test]
    fn rejects_external_data_access_and_escaping_jumps() {
        let loop_word = 0x0000006fu32.to_le_bytes();
        for word in [0x000a8293u32, 0x00002283, 0x0080006f] {
            assert!(check_program(&[word.to_le_bytes(), loop_word].concat()).is_err());
        }
        assert!(check_program(&[0x00080337u32.to_le_bytes(), loop_word].concat()).is_ok());
        assert!(check_program(&0x0000006fu32.to_le_bytes()).is_ok());
    }
}
