//! External, statically directed ports of a sampled design. GPIO lists are LSB first.
use super::valid_pin;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub(crate) enum Connection {
    Scalar(u8),
    Bus(Vec<u8>),
}

impl Connection {
    pub fn bits(&self) -> &[u8] {
        match self {
            Self::Scalar(bit) => std::slice::from_ref(bit),
            Self::Bus(bits) => bits,
        }
    }
    pub fn scalar_name(&self, name: &str, index: usize) -> String {
        match self {
            Self::Scalar(_) => name.into(),
            Self::Bus(_) => format!("{name}_{index}"),
        }
    }
}

pub(crate) type Ports = BTreeMap<String, Connection>;

#[derive(Serialize)]
pub(crate) struct PortMap {
    pub inputs: Ports,
    pub outputs: Ports,
}

impl PortMap {
    pub fn validate(
        &self,
        top: &str,
        reads: u32,
        drives: u32,
        fixed: u32,
    ) -> Result<BTreeMap<String, String>, String> {
        let dynamic = drives & (reads | !fixed);
        if dynamic != 0 {
            return Err(format!(
                "bidirectional/readback or dynamic OE on GPIO mask {dynamic:#010x}: named outputs require constant drive; use the portable DATA/OE interface"
            ));
        }
        // Public names are interpolated into both RTL and synthesis commands.
        let identifier = |name: &str| {
            valid_pin(name)
                && !include_str!("sv_keywords.txt")
                    .split_whitespace()
                    .any(|k| k == name)
        };
        if !identifier(top) || matches!(top, "bio_sampled" | "bio_cut_step") {
            return Err(format!(
                "invalid or reserved SystemVerilog module name {top:?}; specify name in TOML"
            ));
        }
        let mut names = BTreeSet::from(["clk", "chip_reset"]);
        let mut aliases = BTreeMap::new();
        for (ports, required, direction) in [
            (&self.inputs, reads, "input"),
            (&self.outputs, drives, "output"),
        ] {
            let mut seen = 0u32;
            for (name, port) in ports {
                if !identifier(name) || !names.insert(name) {
                    return Err(format!(
                        "invalid, reserved or duplicate {direction} port name {name:?}"
                    ));
                }
                if port.bits().is_empty() {
                    return Err(format!("empty GPIO bus {name}"));
                }
                for (index, &gpio) in port.bits().iter().enumerate() {
                    let bit = 1u32
                        .checked_shl(gpio.into())
                        .ok_or_else(|| format!("{name}: GPIO{gpio} outside 0..31"))?;
                    if required & bit == 0 {
                        return Err(format!("{name}: GPIO{gpio} is not a decoded {direction}"));
                    }
                    if seen & bit != 0 {
                        return Err(format!("duplicate GPIO{gpio} in {direction} ports"));
                    }
                    seen |= bit;
                    aliases.insert(format!("GPIO{gpio}"), port.scalar_name(name, index));
                }
            }
            if seen != required {
                return Err(format!(
                    "missing {direction} GPIOs: mask {:#010x}",
                    required & !seen
                ));
            }
        }
        Ok(aliases)
    }
}
