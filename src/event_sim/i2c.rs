//! Drive the existing directed BIO I²C fixture and keep its complete pin and state traces.
use super::{Cycle, Program, Result, Simulator};
use crate::event_relation::{quoted_name, write_text};
use std::{fmt::Write, path::Path};
pub(crate) const SCL: u32 = 16;
pub(crate) const SDA: u32 = 17;
pub(crate) const GPIO0: u32 = 18;
pub(crate) const GPIO1: u32 = 19;
const HEADER: &str = "cycle,reset,active_run_before,active_run_after,gpio_external,gpio_in,gpio_out_before,gpio_oe_before,gpio_out_after,gpio_oe_after,event_class,detector_values,changed_registers,changed_scheduler,fired_rules,label,gpio_in_16,gpio_in_17,gpio_out_17,gpio_oe_17,gpio_out_18,gpio_oe_18,gpio_out_19,gpio_oe_19\r\n";
fn boolean(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}
fn dict<'a>(pairs: impl Iterator<Item = (&'a str, String)>) -> String {
    format!(
        "{{{}}}",
        pairs
            .map(|(n, v)| format!("{}: {v}", quoted_name(n)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
fn csv(field: &str, out: &mut String) {
    if field.contains([',', '"', '\r', '\n']) {
        out.push('"');
        out.push_str(&field.replace('"', "\"\""));
        out.push('"')
    } else {
        out.push_str(field)
    }
}
impl Cycle<'_> {
    fn append_csv(&self, out: &mut String, label: &str) {
        write!(
            out,
            "{},{},{},{},{},{},{},{},{},{},",
            self.ticks,
            boolean(self.reset),
            boolean(self.before),
            boolean(self.after),
            self.external,
            self.input,
            self.old_output,
            self.old_oe,
            self.output,
            self.oe
        )
        .unwrap();
        let changes = |(_, v): (&&str, &(i64, i64))| format!("({}, {})", v.0, v.1);
        for f in [
            self.event.unwrap_or_default().to_owned(),
            dict(self.detectors.iter().map(|(&n, &v)| (n, boolean(v).into()))),
            dict(self.changed.iter().map(|r| (*r.0, changes(r)))),
            dict(self.scheduler.iter().map(|r| (*r.0, changes(r)))),
            dict(self.fired.iter().map(|(&n, v)| {
                (
                    n,
                    format!(
                        "[{}]",
                        v.iter()
                            .map(|r| quoted_name(r))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )
            })),
            label.into(),
        ] {
            csv(&f, out);
            out.push(',');
        }
        let bit = |v: u32, n: u32| (v >> n) & 1;
        write!(
            out,
            "{},{},{},{},{},{},{},{}\r\n",
            bit(self.input, SCL),
            bit(self.input, SDA),
            bit(self.output, SDA),
            bit(self.oe, SDA),
            bit(self.output, GPIO0),
            bit(self.oe, GPIO0),
            bit(self.output, GPIO1),
            bit(self.oe, GPIO1)
        )
        .unwrap();
    }
}
pub(crate) struct Harness<'a> {
    pub sim: Simulator<'a>,
    external: u32,
    trace: Option<String>,
    scl: u32,
    sda: u32,
}
impl<'a> Harness<'a> {
    pub fn new(program: &'a Program<'a>, pair: Option<[&'a str; 2]>) -> Result<Self> {
        Self::on_pins(program, pair, SCL, SDA, true)
    }
    pub(crate) fn on_pins(
        program: &'a Program<'a>,
        pair: Option<[&'a str; 2]>,
        scl: u32,
        sda: u32,
        trace: bool,
    ) -> Result<Self> {
        let mut h = Self {
            sim: Simulator::new(program, pair)?,
            external: u32::MAX,
            trace: trace.then(|| HEADER.into()),
            scl,
            sda,
        };
        for _ in 0..5 {
            h.cycle("reset", true)?
        }
        for _ in 0..12 {
            h.cycle("startup", false)?
        }
        Ok(h)
    }
    pub fn set(&mut self, bit: u32, level: bool) {
        if level {
            self.external |= 1 << bit
        } else {
            self.external &= !(1 << bit)
        }
    }
    fn cycle(&mut self, label: &str, reset: bool) -> Result<()> {
        let step = self.sim.step(self.external, reset, self.trace.is_some())?;
        if let Some(trace) = &mut self.trace {
            step.append_csv(trace, label);
        }
        Ok(())
    }
    pub fn hold(&mut self, label: &str) -> Result<()> {
        for _ in 0..4 {
            self.cycle(label, false)?
        }
        Ok(())
    }
    pub fn start(&mut self) -> Result<()> {
        self.set(self.scl, true);
        self.set(self.sda, true);
        self.hold("start_idle")?;
        self.set(self.sda, false);
        self.hold("start_sda_fall")?;
        self.set(self.scl, false);
        self.hold("start_scl_low")
    }
    pub fn stop(&mut self) -> Result<()> {
        self.set(self.scl, false);
        self.set(self.sda, false);
        self.hold("stop_low")?;
        self.set(self.scl, true);
        self.hold("stop_scl_high")?;
        self.set(self.sda, true);
        self.hold("stop_sda_rise")
    }
    pub fn send(&mut self, value: u8) -> Result<()> {
        self.send_observing_drive(value).map(|_| ())
    }
    fn send_observing_drive(&mut self, value: u8) -> Result<bool> {
        let mut released = true;
        for i in (0..8).rev() {
            self.set(self.scl, false);
            self.set(self.sda, value & (1 << i) != 0);
            self.hold(&format!("tx_low_b{i}"))?;
            self.set(self.scl, true);
            self.hold(&format!("tx_high_b{i}"))?;
            released &= self.sim.oe() & (1 << self.sda) == 0;
            self.set(self.scl, false);
            self.hold(&format!("tx_fall_b{i}"))?;
        }
        Ok(released)
    }
    pub fn ack(&mut self) -> Result<bool> {
        let (low, high) = self.ack_levels()?;
        Ok(low || high)
    }
    /// Test a fresh transaction with SDA released by the master during ACK.
    pub(crate) fn probe_address(&mut self, byte: u8) -> Result<bool> {
        let mask = 1 << self.sda;
        let idle = self.sim.active && self.sim.oe() & mask == 0;
        self.start()?;
        let released = self.send_observing_drive(byte)?;
        let (_, high) = self.ack_levels()?;
        if high && byte & 1 == 1 {
            self.receive()?;
            self.nack()?;
        }
        self.stop()?;
        if !idle || !released || self.sim.oe() & mask != 0 {
            return Err(
                "I2C probe did not observe bus release during startup, address or STOP".into(),
            );
        }
        Ok(high)
    }
    fn ack_levels(&mut self) -> Result<(bool, bool)> {
        self.set(self.scl, false);
        self.set(self.sda, true);
        self.hold("ack_low")?;
        let low = self.sim.resolve(self.external) & (1 << self.sda) == 0;
        self.set(self.scl, true);
        self.hold("ack_high")?;
        let high = self.sim.resolve(self.external) & (1 << self.sda) == 0;
        self.set(self.scl, false);
        self.hold("ack_fall")?;
        Ok((low, high))
    }
    /// Register-pointer write followed immediately by repeated START, read,
    /// master NACK and STOP. Use the resolved ninth high phase for each ACK.
    pub(crate) fn read_register(&mut self, address: u8, reg: u8) -> Result<Option<u8>> {
        self.start()?;
        for byte in [address << 1, reg] {
            self.send(byte)?;
            if !self.ack_levels()?.1 {
                self.stop()?;
                return Ok(None);
            }
        }
        self.start()?;
        self.send(address << 1 | 1)?;
        if !self.ack_levels()?.1 {
            self.stop()?;
            return Ok(None);
        }
        let value = self.receive()?;
        self.nack()?;
        self.stop()?;
        Ok(Some(value))
    }
    pub(crate) fn write_register(&mut self, address: u8, reg: u8, value: u8) -> Result<Vec<bool>> {
        self.start()?;
        let mut ack = Vec::new();
        for byte in [address << 1, reg, value] {
            self.send(byte)?;
            ack.push(self.ack_levels()?.1);
            if ack.last() == Some(&false) {
                break;
            }
        }
        self.stop()?;
        Ok(ack)
    }
    pub fn write(&mut self, selector: u8, value: u8) -> Result<[bool; 3]> {
        self.start()?;
        self.send(0x84)?;
        let a = self.ack()?;
        self.send(selector)?;
        let b = self.ack()?;
        self.send(value)?;
        let c = self.ack()?;
        self.stop()?;
        self.hold("post_write")?;
        Ok([a, b, c])
    }
    pub fn receive(&mut self) -> Result<u8> {
        let mut value = 0;
        self.set(self.sda, true);
        for i in (0..8).rev() {
            self.set(self.scl, false);
            self.hold(&format!("rx_low_b{i}"))?;
            self.set(self.scl, true);
            self.hold(&format!("rx_high_b{i}"))?;
            value |= (((self.sim.resolve(self.external) >> self.sda) & 1) as u8) << i;
            self.set(self.scl, false);
            self.hold(&format!("rx_fall_b{i}"))?;
        }
        Ok(value)
    }
    pub fn nack(&mut self) -> Result<()> {
        self.set(self.scl, false);
        self.set(self.sda, true);
        self.hold("nack_low")?;
        self.set(self.scl, true);
        self.hold("nack_high")?;
        self.set(self.scl, false);
        self.hold("nack_fall")
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        write_text(path, self.trace.as_deref().ok_or("tracing disabled")?)
    }
}
