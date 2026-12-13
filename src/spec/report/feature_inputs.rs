use super::*;
use crate::spec::connected::{Operand, Transfer};

#[derive(Default)]
struct Inputs {
    roles: BTreeMap<String, BTreeSet<String>>,
    conditions: BTreeSet<String>,
}

impl Inputs {
    fn signal(&mut self, name: &str, role: &str, condition: &str) {
        let roles = self.roles.entry(name.into()).or_default();
        if !role.is_empty() {
            roles.insert(role.into());
        }
        if !condition.is_empty() {
            self.conditions.insert(format!("{name} {condition}"));
        }
    }

    fn gpio(&mut self, pin: usize, role: &str, condition: &str) {
        self.signal(&format!("GPIO{pin}"), role, condition);
    }

    fn operand(&mut self, operand: Operand, role: &str) {
        match operand {
            Operand::Parallel(pins) => self.bus(pins, role),
            Operand::Stored(s) => {
                self.gpio(s.serial, "serial data", "");
                self.gpio(s.shift, "shift clock", "rising edge");
                self.gpio(s.store, "storage clock", "rising edge");
            }
        }
    }

    fn bus(&mut self, pins: Vec<usize>, role: &str) {
        for (bit, pin) in pins.into_iter().enumerate() {
            self.gpio(pin, &format!("{role}[{bit}]"), "");
        }
    }

    fn clear(&mut self, pin: usize, high: bool) {
        self.gpio(
            pin,
            "clear",
            if high { "active high" } else { "active low" },
        );
    }

    fn transfer(&mut self, transfer: Transfer) {
        match transfer {
            Transfer::Carry {
                operand,
                tick,
                clear_n,
                ..
            }
            | Transfer::Clamp {
                operand,
                tick,
                clear_n,
                ..
            } => {
                self.operand(operand, "operand");
                self.gpio(tick, "update clock", "rising edge");
                self.clear(clear_n, false);
            }
            Transfer::Compare {
                left,
                right,
                clk,
                reset,
                active_high,
                ..
            } => {
                self.operand(left, "A");
                self.operand(right, "B");
                self.gpio(clk, "capture clock", "rising edge");
                self.clear(reset, active_high);
            }
            Transfer::Reload {
                preset,
                clk,
                reset,
                active_high,
                ..
            } => {
                self.bus(preset, "preset");
                self.gpio(clk, "count clock", "rising edge");
                self.clear(reset, active_high);
            }
            Transfer::Serial {
                serial,
                shift,
                store,
                load_n,
                read,
                ..
            } => {
                self.gpio(serial, "serial data", "");
                self.gpio(shift, "shift clock", "rising edge");
                self.gpio(store, "storage clock", "rising edge");
                self.gpio(load_n, "parallel load", "active low");
                self.gpio(read, "read clock", "rising edge");
            }
        }
    }
}

pub(super) fn describe(g: &Value, id: &str, f: &Value) -> (String, String) {
    let mut input = Inputs::default();
    for wire in rows(&g["connections"]).filter(|e| e["to"] == id && e["role"] != "sample_clock") {
        let Some(source) = wire["from"].as_str() else {
            continue;
        };
        let role = wire["role"].as_str().unwrap_or("").replace('_', " ");
        let (role, condition) = match role.as_str() {
            "input" => ("", ""),
            "priority clear active high" | "synchronous active high clear" => {
                ("clear", "active high")
            }
            "priority clear active low" => ("clear", "active low"),
            other => (
                other,
                match wire["active_high"].as_bool() {
                    Some(true) => "active high",
                    Some(false) => "active low",
                    None => "",
                },
            ),
        };
        input.signal(source, role, condition);
    }
    let edge = f["edge"].as_str().unwrap_or("");
    if let Some(pin) = f["input"].as_u64() {
        let cond = match edge {
            "rising" => "rising edge",
            "falling" => "falling edge",
            "both" => "both edges",
            other => other,
        };
        let role = match f["kind"].as_str() {
            Some("counter") => "count input",
            Some("data_hold") if f["evidence"]["count_source"].is_string() => "capture input",
            _ => "",
        };
        input.gpio(pin as usize, role, cond);
    } else if !edge.is_empty() {
        input.conditions.insert(edge.into());
    }
    if let Some(transfer) = f["evidence"].get("connected_word_transfer")
        && let Ok(transfer) = serde_json::from_value(transfer.clone())
    {
        input.transfer(transfer);
    }
    let mut pins: Vec<_> = input.roles.into_iter().collect();
    pins.sort_by_key(|(name, _)| {
        name.strip_prefix("GPIO")
            .and_then(|p| p.parse::<u32>().ok())
            .unwrap_or(u32::MAX)
    });
    let names = pins
        .into_iter()
        .map(|(name, roles)| {
            if roles.is_empty() {
                name
            } else {
                format!(
                    "{name} ({})",
                    roles.into_iter().collect::<Vec<_>>().join(", ")
                )
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    (
        names,
        input.conditions.into_iter().collect::<Vec<_>>().join(" · "),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feature_uses_its_own_edges_and_operand_ports() {
        let graph = json!({"connections":[
            {"to":"F1","from":"GPIO4","role":"input"},
            {"to":"F2","from":"GPIO6","role":"direction input"}],
            "evidence":{"connected_stages":{"nodes":{"Receive":{"spec":"GPIO31 rising"}}}}});
        let feature = json!({"input":4,"edge":"rising","evidence":{"connected_word_transfer":{
            "Carry":{"operand":{"width":8,"serial":0,"shift":2,"store":3},"tick":4,"clear_n":5,"output":16}}}});
        let (signals, conditions) = describe(&graph, "F1", &feature);
        assert_eq!(
            signals,
            "GPIO0 (serial data), GPIO2 (shift clock), GPIO3 (storage clock), GPIO4 (update clock), GPIO5 (clear)"
        );
        assert_eq!(
            conditions,
            "GPIO2 rising edge · GPIO3 rising edge · GPIO4 rising edge · GPIO5 active low"
        );
        let second = describe(&graph, "F2", &json!({"edge":"quantum"}));
        assert_eq!(second, ("GPIO6 (direction input)".into(), "quantum".into()));
    }
}
