// Commands for the independent common stimulus fixture. One fixture per boot.
use bao1x_api::bio::{BioApi, ClockMode, CoreConfig, IoConfig, IoConfigMode};
use bao1x_api::bio_resources::{BioResources, ResourceGrant, ResourceSpec};
use bao1x_api::{IoSetup, IoxDir, IoxFunction, IoxHal, IoxPort, IoxValue};
use bao1x_hal::bio::Bio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{sync::Mutex, time::Duration};
static DWELL_MS: AtomicU32 = AtomicU32::new(10);
static HOST: Mutex<Option<(&'static str, ResourceGrant)>> = Mutex::new(None);
static CORE: Mutex<Option<ResourceGrant>> = Mutex::new(None);

struct Fixture {
    name: &'static str,
    pins: &'static [(u8, bool)],
    image: &'static [u8],
    pads: u32,
}
const BUS: u32 = 0x0d8f_0000;
const ARITH: &[(u8, bool)] = &[(11, false), (28, true)];
const SERIAL: &[(u8, bool)] = &[(5, false), (28, false), (4, false), (26, true), (27, false)];
fn fixture(n: &str) -> Option<Fixture> {
    Some(match n {
        "pdm" => Fixture {
            name: "pdm",
            pins: ARITH,
            image: include_bytes!("perf-pdm.bin"),
            pads: BUS | 14,
        },
        "integrator" => Fixture {
            name: "integrator",
            pins: &[(11, false)],
            image: include_bytes!("perf-integrator.bin"),
            pads: BUS
                | 14
                | (1 << 4)
                | (1 << 5)
                | (1 << 12)
                | (1 << 25)
                | (1 << 28)
                | (1 << 13)
                | (1 << 14),
        },
        "mailbox" => Fixture {
            name: "mailbox",
            pins: SERIAL,
            image: include_bytes!("perf-mailbox.bin"),
            pads: 6158 | (1 << 16),
        },
        _ => return None,
    })
}
fn port(p: u8) -> (IoxPort, u8) {
    if p < 16 {
        (IoxPort::PB, p)
    } else {
        (IoxPort::PC, p - 16)
    }
}
fn drive(io: &IoxHal, p: u8, v: bool) {
    let (bank, bit) = port(p);
    io.set_gpio_pin_value(bank, bit, if v { IoxValue::High } else { IoxValue::Low });
    std::thread::sleep(Duration::from_millis(u64::from(
        DWELL_MS.load(Ordering::Relaxed),
    )));
}
fn pulse(io: &IoxHal, p: u8, idle: bool) {
    drive(io, p, !idle);
    drive(io, p, idle)
}
fn send(io: &IoxHal, b: u8) {
    for i in (0..8).rev() {
        drive(io, 5, (b >> i) & 1 != 0);
        pulse(io, 28, false)
    }
}
pub(super) fn run(args: &[&str]) -> String {
    let usage="test perf pdm|integrator|mailbox init|start|dwell MS|reset|tick [N]|receive HH|commit|load|shift|demo";
    let Some((name, cmd)) = args.split_first() else {
        return usage.into();
    };
    let Some(f) = fixture(name) else {
        return usage.into();
    };
    let io = IoxHal::new();
    let mut host = HOST.lock().unwrap();
    if cmd == ["init"] && host.is_none() {
        let mask = f.pins.iter().fold(0, |m, (p, _)| m | (1u32 << p));
        let grant = match Bio::new()
            .claim_resources(&ResourceSpec::new("performance stimulus").pins_from_mask(mask))
        {
            Ok(g) => g,
            Err(e) => return format!("Stimulus pads unavailable: {:?}", e),
        };
        for &(p, v) in f.pins {
            drive(&io, p, v);
            let (bank, bit) = port(p);
            io.setup_pin(
                bank,
                bit,
                Some(IoxDir::Output),
                Some(IoxFunction::Gpio),
                None,
                None,
                None,
                None,
            );
        }
        *host = Some((f.name, grant));
    }
    if host.as_ref().map(|(n, _)| *n) != Some(f.name) {
        return "Initialize this fixture on a fresh boot".into();
    }
    if cmd == ["init"] {
        return "Stimulus ready; set the data switches before ticking".into();
    }
    if let ["dwell", value] = cmd {
        match value.parse::<u32>() {
            Ok(ms @ 1..=100) => {
                DWELL_MS.store(ms, Ordering::Relaxed);
                return format!(
                    "Minimum commanded hold {} ms; measure the actual edge interval",
                    ms
                );
            }
            _ => return "Select a hold time of 1..100 ms".into(),
        }
    }
    if cmd == ["start"] {
        let mut core = CORE.lock().unwrap();
        if core.is_some() {
            return "Already running".into();
        }
        let mut bio = Bio::new();
        let g = match bio.claim_resources(
            &ResourceSpec::new("performance BIO")
                .any_core()
                .pins_from_mask(f.pads),
        ) {
            Ok(g) => g,
            Err(e) => return format!("BIO grant unavailable: {:?}", e),
        };
        let c = g.cores[0];
        let cfg = CoreConfig {
            clock_mode: ClockMode::TargetFreqInt(20_000),
        };
        let freq = match bio.init_core(c, (f.image, None), cfg) {
            Ok(hz) => hz,
            Err(e) => {
                let _ = bio.release_resources(g.grant_id);
                return format!("Init failed: {:?}", e);
            }
        };
        if let Err(e) = bio.setup_io_config(IoConfig {
            mapped: f.pads,
            mode: IoConfigMode::SetOnly,
            ..Default::default()
        }) {
            let _ = bio.de_init_core(c);
            let _ = bio.release_resources(g.grant_id);
            return format!("Pad setup failed: {:?}", e);
        }
        bio.set_core_run_state(&g, true);
        *core = Some(g);
        return format!("Running on {:?}, actual Quantum {:?} Hz", c, freq);
    }
    if f.name == "mailbox" {
        match cmd {
            ["receive", hex] => match u8::from_str_radix(hex, 16) {
                Ok(byte) => send(&io, byte),
                Err(_) => return usage.into(),
            },
            ["commit"] => pulse(&io, 4, false),
            ["load"] => pulse(&io, 26, true),
            ["shift"] => pulse(&io, 27, false),
            ["reset"] => {
                send(&io, 0);
                pulse(&io, 4, false);
                pulse(&io, 26, true)
            }
            ["demo"] => {
                send(&io, 0);
                pulse(&io, 4, false);
                pulse(&io, 26, true);
                send(&io, 0xa5);
                pulse(&io, 4, false);
                pulse(&io, 26, true);
                for _ in 0..3 {
                    pulse(&io, 27, false)
                }
                send(&io, 0x3c);
                pulse(&io, 4, false);
                for _ in 0..5 {
                    pulse(&io, 27, false)
                }
                pulse(&io, 26, true);
                return "Sent A5 across new commit, 3C loaded for readout".into();
            }
            _ => return usage.into(),
        }
    } else {
        match cmd {
            ["reset"] if f.name == "integrator" => {
                return "Assert common RESET_n low, then release before tick or demo".into()
            }
            ["reset"] => pulse(&io, 28, true),
            ["tick"] => pulse(&io, 11, false),
            ["tick", count] => match count.parse::<u16>() {
                Ok(n) if n <= 256 => {
                    for _ in 0..n {
                        pulse(&io, 11, false)
                    }
                }
                _ => return "Select 0..256 ticks".into(),
            },
            ["demo"] => {
                if f.name == "pdm" {
                    pulse(&io, 28, true);
                }
                let n = if f.name == "pdm" { 256 } else { 7 };
                for _ in 0..n {
                    pulse(&io, 11, false)
                }
                return if f.name == "pdm" {
                    "One 256-tick window: count high periods and compare to switches"
                } else {
                    "DELTA=50: 50 100 150 200 250 255 255"
                }
                .into();
            }
            _ => return usage.into(),
        }
    }
    "Done".into()
}
