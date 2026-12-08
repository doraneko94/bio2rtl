//! Shared protocol transactions for the shipped I²C signal and history regressions.
use super::{
    Program, Result,
    i2c::{GPIO0, GPIO1, Harness},
};
use crate::semantic_literal::repr;
use serde_json::{Value, json};
use std::path::Path;

impl Harness<'_> {
    pub(crate) fn gpio_levels(&self) -> [u32; 4] {
        [
            self.sim.oe() >> GPIO0 & 1,
            self.sim.oe() >> GPIO1 & 1,
            self.sim.output() >> GPIO0 & 1,
            self.sim.output() >> GPIO1 & 1,
        ]
    }
    pub(crate) fn prepare_read(&mut self) -> Result<([bool; 3], [bool; 3])> {
        let config = self.write(0, 3)?;
        self.set(GPIO0, true);
        self.set(GPIO1, false);
        self.hold("external_gpio")?;
        self.start()?;
        self.send(0x84)?;
        let address = self.ack()?;
        self.send(2)?;
        let pointer = self.ack()?;
        self.start()?;
        self.send(0x85)?;
        Ok((config, [address, pointer, self.ack()?]))
    }
}
fn cases<'a>(
    program: &'a Program<'a>,
    pair: Option<[&'a str; 2]>,
    dir: &Path,
    check_read_direction: bool,
    mut record: impl FnMut(&str, bool, String) -> Result<()>,
) -> Result<u8> {
    let new = || Harness::new(program, pair);
    let mut h = new()?;
    h.start()?;
    h.send(0x84)?;
    let ack = h.ack()?;
    h.save(&dir.join("address_ack.csv"))?;
    record(
        "address_ack",
        ack,
        format!("ACK observed={}", u8::from(ack)),
    )?;

    let mut h = new()?;
    let acks: Vec<_> = h.write(0, 0)?.into_iter().chain(h.write(1, 1)?).collect();
    let written @ [oe0, oe1, out0, out1] = h.gpio_levels();
    h.save(&dir.join("gpio_write.csv"))?;
    record(
        "gpio_write",
        acks.iter().all(|a| *a) && written == [1, 1, 1, 0],
        format!(
            "acks={} final(OE18,OE19,OUT18,OUT19)=({oe0}, {oe1}, {out0}, {out1}) expected=(1, 1, 1, 0)",
            repr(&json!(acks))
        ),
    )?;

    let mut h = new()?;
    let (config, read) = h.prepare_read()?;
    let acks: Vec<_> = config.into_iter().chain(read).collect();
    let byte = h.receive()?;
    h.nack()?;
    h.stop()?;
    let [oe0, oe1, _, _] = h.gpio_levels();
    h.save(&dir.join("gpio_read.csv"))?;
    record(
        "gpio_read",
        acks.iter().all(|a| *a) && byte == 1 && (!check_read_direction || [oe0, oe1] == [0, 0]),
        format!(
            "acks={} OE18={oe0} OE19={oe1} read=0x{byte:02x} expected=0x01",
            repr(&json!(acks))
        ),
    )?;
    Ok(byte)
}

pub(crate) fn run<'a>(
    program: &'a Program<'a>,
    pair: Option<[&'a str; 2]>,
    dir: &Path,
    check_read_direction: bool,
) -> Result<(Value, u8)> {
    let mut report = json!({});
    let byte = cases(
        program,
        pair,
        dir,
        check_read_direction,
        |name, ok, detail| {
            if !ok {
                return Err(format!("FAIL directed {name}: {detail}"));
            }
            report[name] = json!({"status":"PASS","detail":detail});
            Ok(())
        },
    )?;
    Ok((report, byte))
}

#[derive(clap::Parser)]
struct Directed {
    #[arg(long)]
    ir: std::path::PathBuf,
    #[arg(long)]
    trace_dir: std::path::PathBuf,
    #[arg(long)]
    apply_storage_plan: bool,
    #[arg(long)]
    expect_current_failure: bool,
}

pub(crate) fn directed(argv: &[std::ffi::OsString]) -> Result<(String, u8)> {
    use clap::Parser;
    let a = Directed::parse_from(argv);
    let ir = crate::xschem::read_json(&a.ir)?;
    let program = Program::read(&ir, a.apply_storage_plan)?;
    let mut passed = true;
    let status = |ok| if ok { "PASS" } else { "FAIL" };
    cases(&program, None, &a.trace_dir, true, |name, ok, detail| {
        println!("{name}: {}: {detail}", status(ok));
        passed &= ok;
        Ok(())
    })?;
    let code = match (a.expect_current_failure, passed) {
        (true, true) => 2,
        (false, false) => 1,
        _ => 0,
    };
    Ok((
        format!("DIRECTED MODEL REGRESSION: {}\n", status(passed)),
        code,
    ))
}
