//! Short form for a snapped GPIO project. Only the pin inventory comes from
//! the machine program. Clock and host settings describe its environment.
use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    inputs: Option<ports::Ports>,
    outputs: Option<ports::Ports>,
    name: Option<String>,
    mode: Option<String>,
    clock_hz: Option<std::num::NonZeroU64>,
    divider: Option<u16>,
    word_implementation: Option<crate::timing::WordImplementation>,
    #[serde(default)]
    pins: BTreeMap<String, String>,
}

/// Names alone describe the presentation, including for event-driven listings.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Labels {
    pub name: Option<String>,
    #[serde(default)]
    pub pins: BTreeMap<String, String>,
}

impl Labels {
    pub fn project_name(&self, listing: &Path) -> Result<String, String> {
        let name = self.name.clone().unwrap_or_else(|| listing_name(listing));
        if !valid_pin(&name) {
            return Err("name must be a project identifier".into());
        }
        Ok(name)
    }

    pub fn io(&self, mask: u32) -> Result<Vec<(u8, String)>, String> {
        let mut aliases = self.pins.clone();
        let mut names = BTreeSet::new();
        let mut rows = Vec::new();
        for bit in (0..32).filter(|i| mask & (1u32 << i) != 0) {
            let key = format!("GPIO{bit}");
            let alias = aliases.remove(&key).unwrap_or(key);
            if !valid_pin(&alias) {
                return Err(format!("invalid GPIO name {alias:?}"));
            }
            if !names.insert(alias.clone()) {
                return Err(format!("duplicate GPIO name {alias:?}"));
            }
            rows.push((bit, alias));
        }
        if let Some(pin) = aliases.keys().next() {
            return Err(format!(
                "[pins] {pin} does not identify a GPIO used by the decoded interface"
            ));
        }
        Ok(rows)
    }
}

pub(super) fn expand(
    raw: &Table,
    listing: &Path,
    infer_gpio: impl FnOnce() -> Result<(u32, u32, u32), String>,
) -> Result<(Table, Option<ports::PortMap>), String> {
    let settings: Settings = Value::Table(raw.clone())
        .try_into()
        .map_err(|e| format!("sampled project: {e}"))?;
    let mode = settings.mode.as_deref().unwrap_or("sample-equivalent");
    let timed = match mode {
        "sample-equivalent" => false,
        "timing-equivalent" => true,
        _ => {
            return Err(format!(
                "unsupported compact mode {mode:?}; use the detailed [clock] and [[io]] format for other clock contracts"
            ));
        }
    };
    if settings.divider.is_some_and(|q| q < 2) {
        return Err("divider must be an integer in 2..65535".into());
    }
    if timed && (settings.clock_hz.is_none() || settings.divider.is_none()) {
        return Err("timing-equivalent needs the host reference frequency and integer Quantum period; for example:\nmode = \"timing-equivalent\"\nclock_hz = 25000000\ndivider = 1250".into());
    }
    let mut labels = Labels {
        name: settings.name,
        pins: settings.pins,
    };
    let name = labels.project_name(listing)?;
    let (reads, drives, fixed) = infer_gpio()?;
    let mut ports = None;
    if settings.inputs.is_some() || settings.outputs.is_some() {
        if timed || settings.clock_hz.is_none() || settings.divider.is_none() {
            return Err(
                "named FPGA ports require sample-equivalent mode, clock_hz and divider".into(),
            );
        }
        let map = ports::PortMap {
            inputs: settings.inputs.unwrap_or_default(),
            outputs: settings.outputs.unwrap_or_default(),
        };
        let names = map.validate(&name, reads, drives, fixed)?;
        for (gpio, alias) in names {
            if labels
                .pins
                .insert(gpio.clone(), alias.clone())
                .is_some_and(|old| old != alias)
            {
                return Err(format!("[pins] contradicts external port name for {gpio}"));
            }
        }
        ports = Some(map);
    }
    let io = labels
        .io(reads | drives)?
        .into_iter()
        .map(|(bit, alias)| {
            Value::Table(Table::from_iter([
                ("name".into(), Value::String(alias)),
                ("gpio".into(), Value::Integer(i64::from(bit))),
            ]))
        })
        .collect();
    let mut timing = toml::toml! { quantum_sampled = true
        gpio_sync_bypass_mask = 0
        tolerance_ps = 0
    };
    timing.insert("sampled_divider_restart".into(), Value::Boolean(timed));
    if let Some(implementation) = settings.word_implementation {
        timing.insert(
            "word_implementation".into(),
            Value::try_from(implementation).map_err(|e| e.to_string())?,
        );
    }
    if let Some(q) = settings.divider {
        timing.insert(
            "quantum_divider_raw".into(),
            Value::Integer(i64::from(q) << 16),
        );
    }
    if let Some(hz) = settings.clock_hz {
        timing.insert(
            "bio_clock_hz".into(),
            Value::Integer(i64::try_from(hz.get()).map_err(|e| e.to_string())?),
        );
    }
    let mut table = toml::toml! { schema = "bio2rtl-project-v1.1"
        [clock]
        source = "time_ref"
    };
    if ports.is_some() {
        table["clock"]["source"] = Value::String("clk".into());
    }
    table["clock"]
        .as_table_mut()
        .unwrap()
        .insert("mode".into(), Value::String(mode.into()));
    table.insert(
        "program".into(),
        Value::String(
            listing
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
        ),
    );
    table.insert("name".into(), Value::String(name));
    table.insert("timing".into(), Value::Table(timing));
    table.insert("io".into(), Value::Array(io));
    Ok((table, ports))
}
