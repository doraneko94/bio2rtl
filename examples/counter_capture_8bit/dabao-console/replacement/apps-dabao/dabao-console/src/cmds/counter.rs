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

static HOST: Mutex<Option<ResourceGrant>> = Mutex::new(None);
fn drive(io: &IoxHal, (port, bit): (IoxPort, u8), high: bool) {
    io.set_gpio_pin_value(port, bit, if high { IoxValue::High } else { IoxValue::Low });
    std::thread::sleep(Duration::from_millis(10));
}

fn pulse(io: &IoxHal, pin: (IoxPort, u8), active: bool) {
    drive(io, pin, active);
    drive(io, pin, !active);
}

pub(super) fn run(args: &[&str]) -> String {
    let usage = "test counter init | count <N> | capture | reset | close";
    if args == ["close"] {
        close();
        return "Released".into();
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
        _ => return usage.into(),
    }
    "Counter signal sequence complete".into()
}

pub(super) fn close() {
    let mut host = HOST.lock().unwrap();
    if let Some(grant) = host.take() {
        READY.store(false, Ordering::SeqCst);
        let io = IoxHal::new();
        for (port, pin) in [COUNT, CAPTURE, RESET] {
            io.setup_pin(
                port,
                pin,
                Some(IoxDir::Input),
                Some(IoxFunction::Gpio),
                None,
                None,
                None,
                None,
            );
        }
        let _ = Bio::new().release_resources(grant.grant_id);
    }
}
