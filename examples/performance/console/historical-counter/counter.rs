// This module is installed beside cmds/test.rs in dabao-console.
use bao1x_api::bio::{BioApi, ClockMode, CoreConfig, IoConfig, IoConfigMode};
use bao1x_api::bio_resources::{BioResources, ResourceGrant, ResourceSpec};
use bao1x_api::{IoSetup, IoxDir, IoxFunction, IoxHal, IoxPort, IoxValue};
use bao1x_hal::bio::Bio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const COUNT: (IoxPort, u8) = (IoxPort::PB, 5);
const CAPTURE: (IoxPort, u8) = (IoxPort::PC, 12);
const RESET: (IoxPort, u8) = (IoxPort::PB, 11);
static READY: AtomicBool = AtomicBool::new(false);

// The standard console loader owns its own core and persistent program slot.
// Keep this demonstration in another granted core's volatile instruction RAM.
const PADS: u32 = 0x0d8f_000e;
static CORE: Mutex<Option<ResourceGrant>> = Mutex::new(None);
static HOST: Mutex<Option<ResourceGrant>> = Mutex::new(None);

fn load() -> String {
    let mut slot = CORE.lock().unwrap();
    if slot.is_some() {
        return "Demo already loaded in RAM".into();
    }
    let mut bio = Bio::new();
    let req = ResourceSpec::new("counter capture BIO")
        .any_core()
        .pins_from_mask(PADS);
    let grant = match bio.claim_resources(&req) {
        Ok(g) => g,
        Err(e) => return format!("Core or demo pads unavailable: {:?}", e),
    };
    let core = grant.cores[0];
    let clock = CoreConfig {
        clock_mode: ClockMode::TargetFreqInt(20_000),
    };
    let freq = match bio.init_core(core, (include_bytes!("counter_capture.bin"), None), clock) {
        Ok(f) => f,
        Err(e) => {
            let _ = bio.release_resources(grant.grant_id);
            return format!("BIO load failed: {:?}", e);
        }
    };
    let io = IoConfig {
        mapped: PADS,
        mode: IoConfigMode::SetOnly,
        ..Default::default()
    };
    if let Err(e) = bio.setup_io_config(io) {
        let _ = bio.de_init_core(core);
        let _ = bio.release_resources(grant.grant_id);
        return format!("Pin setup failed: {:?}", e);
    }
    bio.set_core_run_state(&grant, true);
    *slot = Some(grant);
    format!("Volatile demo on {:?}, actual Quantum {:?} Hz", core, freq)
}

fn drive(io: &IoxHal, (port, bit): (IoxPort, u8), high: bool) {
    io.set_gpio_pin_value(port, bit, if high { IoxValue::High } else { IoxValue::Low });
    std::thread::sleep(Duration::from_millis(10));
}

fn pulse(io: &IoxHal, pin: (IoxPort, u8), active: bool) {
    drive(io, pin, active);
    drive(io, pin, !active);
}

pub(super) fn run(args: &[&str]) -> String {
    let usage = "test counter init | load | count <N> | capture | reset | demo";
    if args == ["load"] {
        return load();
    }
    let io = IoxHal::new();
    if args == ["init"] {
        let mut host = HOST.lock().unwrap();
        if host.is_none() {
            match Bio::new()
                .claim_resources(&ResourceSpec::new("counter stimulus").pin(5).pin(28).pin(11))
            {
                Ok(g) => *host = Some(g),
                Err(e) => return format!("Host pads unavailable: {:?}", e),
            }
        }
        for (pin, idle) in [(COUNT, true), (CAPTURE, false), (RESET, false)] {
            drive(&io, pin, idle);
            io.setup_pin(
                pin.0,
                pin.1,
                Some(IoxDir::Output),
                Some(IoxFunction::Gpio),
                None,
                None,
                None,
                None,
            );
        }
        READY.store(true, Ordering::SeqCst);
        return "COUNT high, CAPTURE low, RESET low".into();
    }
    if !READY.load(Ordering::SeqCst) {
        return "Run test counter init first".into();
    }
    match args {
        ["count", n] => match n.parse::<u32>() {
            Ok(n) => {
                for _ in 0..n {
                    pulse(&io, COUNT, false);
                }
            }
            _ => return usage.into(),
        },
        ["capture"] => pulse(&io, CAPTURE, true),
        ["reset"] => pulse(&io, RESET, true),
        ["demo"] => {
            let serial = usb_bao1x::UsbHid::new();
            let display = |line: &str| {
                let _ = serial.serial_send_nb(line.as_bytes());
                std::thread::sleep(Duration::from_millis(1200));
            };
            pulse(&io, RESET, true);
            display("reset: DATA=00\r\n");
            for _ in 0..6 {
                pulse(&io, COUNT, false);
            }
            display("count 6: DATA=00\r\n");
            pulse(&io, CAPTURE, true);
            display("capture: DATA=06\r\n");
            for _ in 0..3 {
                pulse(&io, COUNT, false);
            }
            display("count 3: DATA=06\r\n");
            pulse(&io, CAPTURE, true);
            display("capture: DATA=09\r\n");
            pulse(&io, RESET, true);
            display("reset: DATA=00\r\n");
        }
        _ => return usage.into(),
    }
    "Counter signal sequence complete".into()
}
