use bao1x_api::bio_resources::{BioResources, ResourceGrant, ResourceSpec};
use bao1x_api::{IoSetup, IoxDir, IoxFunction, IoxHal, IoxPort, IoxValue};
use bao1x_hal::bio::Bio;
use std::time::Duration;

const COUNT: (IoxPort, u8) = (IoxPort::PB, 5);
const CAPTURE: (IoxPort, u8) = (IoxPort::PC, 12);
const RESET: (IoxPort, u8) = (IoxPort::PB, 11);
pub(super) struct Host {
    grant: ResourceGrant,
    enabled: bool,
}

fn drive(io: &IoxHal, (port, bit): (IoxPort, u8), high: bool) {
    io.set_gpio_pin_value(port, bit, if high { IoxValue::High } else { IoxValue::Low });
    std::thread::sleep(Duration::from_millis(10));
}

fn pulse(io: &IoxHal, pin: (IoxPort, u8), active: bool) {
    drive(io, pin, active);
    drive(io, pin, !active);
}

pub(super) const USAGE: &str = "test counter count [N] | capture | reset";

pub(super) fn run(host: &mut Option<Host>, args: &[&str]) -> String {
    let (pin, active, pulses) = match args {
        ["count"] => (COUNT, false, 1),
        ["count", n] => match n.parse::<u32>() {
            Ok(n) => (COUNT, false, n),
            Err(_) => return USAGE.into(),
        },
        ["capture"] => (CAPTURE, true, 1),
        ["reset"] => (RESET, true, 1),
        _ => return USAGE.into(),
    };

    let io = IoxHal::new();
    if let Some(h) = host {
        if !h.enabled {
            return "Retry test close to release host pads".into();
        }
    } else {
        let pins = ResourceSpec::new("counter stimulus").pin(5).pin(28).pin(11);
        let grant = match Bio::new().claim_resources(&pins) {
            Ok(grant) => grant,
            Err(e) => return format!("Host pads unavailable: {:?}", e),
        };
        *host = Some(Host { grant, enabled: true });
        for (pin, idle) in [(COUNT, true), (CAPTURE, false), (RESET, false)] {
            drive(&io, pin, idle);
            io.setup_pin(pin.0, pin.1, Some(IoxDir::Output), Some(IoxFunction::Gpio), None, None, None, None);
        }
        // Allow the newly enabled idle levels to be sampled before the first pulse.
        std::thread::sleep(Duration::from_millis(10));
    }
    for _ in 0..pulses {
        pulse(&io, pin, active);
    }
    "Counter signal sequence complete".into()
}

pub(super) fn close(host: &mut Option<Host>) -> Result<(), String> {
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
            .map_err(|e| format!("Host pad release failed: {:?}; retry test close", e))?;
        *host = None;
    }
    Ok(())
}
