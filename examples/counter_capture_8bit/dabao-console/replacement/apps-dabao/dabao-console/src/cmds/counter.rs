use bao1x_api::bio_resources::{BioResources, ResourceGrant, ResourceSpec};
use bao1x_api::{IoSetup, IoxDir, IoxFunction, IoxHal, IoxPort, IoxValue};
use bao1x_hal::bio::Bio;
use std::sync::Mutex;
use std::time::Duration;

const COUNT: (IoxPort, u8) = (IoxPort::PB, 5);
const CAPTURE: (IoxPort, u8) = (IoxPort::PC, 12);
const RESET: (IoxPort, u8) = (IoxPort::PB, 11);
struct Host {
    grant: ResourceGrant,
    enabled: bool,
}

static HOST: Mutex<Option<Host>> = Mutex::new(None);
fn drive(io: &IoxHal, (port, bit): (IoxPort, u8), high: bool) {
    io.set_gpio_pin_value(port, bit, if high { IoxValue::High } else { IoxValue::Low });
    std::thread::sleep(Duration::from_millis(10));
}

fn pulse(io: &IoxHal, pin: (IoxPort, u8), active: bool) {
    drive(io, pin, active);
    drive(io, pin, !active);
}

pub(super) const USAGE: &str = "test counter init | count <N> | capture | reset | close";

pub(super) fn run(args: &[&str]) -> String {
    if args.is_empty() {
        return USAGE.into();
    }
    if args == ["close"] {
        return close().map(|()| "Released".into()).unwrap_or_else(|e| e);
    }
    let io = IoxHal::new();
    let mut host = HOST.lock().unwrap();
    if args == ["init"] {
        if host.as_ref().is_some_and(|h| !h.enabled) {
            return "Retry test counter close first".into();
        }
        if host.is_none() {
            match Bio::new()
                .claim_resources(&ResourceSpec::new("counter stimulus").pin(5).pin(28).pin(11))
            {
                Ok(grant) => {
                    *host = Some(Host {
                        grant,
                        enabled: true,
                    })
                }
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
        return "COUNT high, CAPTURE low, RESET low".into();
    }
    if !host.as_ref().is_some_and(|h| h.enabled) {
        return "Run test counter init first".into();
    }
    match args {
        ["count", n] => match n.parse::<u32>() {
            Ok(n) => {
                for _ in 0..n {
                    pulse(&io, COUNT, false);
                }
            }
            _ => return USAGE.into(),
        },
        ["capture"] => pulse(&io, CAPTURE, true),
        ["reset"] => pulse(&io, RESET, true),
        _ => return USAGE.into(),
    }
    "Counter signal sequence complete".into()
}

pub(super) fn close() -> Result<(), String> {
    let mut host = HOST.lock().unwrap();
    if let Some(h) = host.as_mut() {
        h.enabled = false;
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
        Bio::new()
            .release_resources(h.grant.grant_id)
            .map_err(|e| format!("Host pad release failed: {:?}", e))?;
        *host = None;
    }
    Ok(())
}
