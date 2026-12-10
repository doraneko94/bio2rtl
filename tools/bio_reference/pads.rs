use super::Result;
pub(crate) use bio2rtl::disassembly::image_from_listing;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Deserialize)]
struct IntentPad {
    name: String,
    gpio: u8,
}
#[derive(Deserialize)]
struct ResolvedPad {
    name: String,
    kind: String,
    #[serde(default)]
    bindings: BTreeMap<String, String>,
    core_net: Option<String>,
}
#[derive(Deserialize)]
struct Reset {
    core_net: String,
}
#[derive(Deserialize)]
struct Intent {
    pads: Vec<IntentPad>,
}
#[derive(Deserialize)]
struct Support {
    pads: Vec<ResolvedPad>,
    reset: Reset,
}
#[derive(Deserialize)]
pub(crate) struct Interface {
    intent: Intent,
    resolved_support: Support,
}

pub(crate) fn ident(s: &str) -> Result<&str> {
    if !s.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(format!("invalid Verilog identifier {s}").into());
    }
    Ok(s)
}
fn signal(s: &str) -> Result<String> {
    match s {
        "1'b0" | "1'b1" => Ok(s.into()),
        _ => Ok(format!("dut.{}", ident(s)?)),
    }
}

pub(crate) fn bench(project: &str, spec: Interface, template: &str) -> Result<(String, u32)> {
    let mut pins = BTreeMap::new();
    let mut bits = BTreeSet::new();
    for pad in spec.intent.pads {
        if pad.gpio >= 32 || !bits.insert(pad.gpio) || pins.insert(pad.name, pad.gpio).is_some() {
            return Err("invalid or repeated pad".into());
        }
    }
    let mut mask = 0;
    let mut oe = vec!["1'b0".to_string(); 32];
    let mut data = oe.clone();
    let mut ports = vec![format!(
        ".{}(reset)",
        ident(&spec.resolved_support.reset.core_net)?
    )];
    for pad in spec.resolved_support.pads {
        let bit = pins.remove(&pad.name).ok_or("unexpected resolved pad")? as usize;
        mask |= 1u32 << bit;
        let binding = |key: &str| {
            pad.bindings
                .get(key)
                .map(String::as_str)
                .ok_or("missing support binding")
        };
        let input = match pad.kind.as_str() {
            "direct_input" => Some(pad.core_net.as_deref().ok_or("missing direct input")?),
            "gpio_output" | "bidirectional_gpio" => {
                oe[bit] = signal(binding("DIR_B")?)?;
                data[bit] = signal(binding("OUT")?)?;
                if pad.kind == "bidirectional_gpio" {
                    Some(binding("INPUT_VALUE")?)
                } else {
                    None
                }
            }
            "open_drain" => {
                oe[bit] = signal(binding("LOW")?)?;
                Some(binding("IN")?)
            }
            _ => return Err(format!("unsupported pad kind {}", pad.kind).into()),
        };
        if let Some(net) = input {
            ports.push(format!(".{}(pads[{bit}])", ident(net)?));
        }
    }
    if !pins.is_empty() || mask == 0 {
        return Err("incomplete pad bindings".into());
    }
    let vector =
        |v: Vec<String>| format!("{{{}}}", v.into_iter().rev().collect::<Vec<_>>().join(","));
    let sv = template
        .replace(
            "@DUT@",
            &format!("{} dut({});", ident(project)?, ports.join(", ")),
        )
        .replace("@OE@", &vector(oe))
        .replace("@DATA@", &vector(data));
    Ok((sv, mask))
}
