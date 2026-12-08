//! Physical DHIR shared by the digital netlist and schematic writers.
mod inspection;
use indexmap::IndexMap;
pub(crate) use inspection::{Query, inspect, validate_ir};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::LazyLock;

#[derive(Deserialize, Serialize)]
pub struct Port {
    pub name: String,
    pub direction: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Cell {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    // The mapper chooses a readable pin order for the Verilog instance.
    pub ports: IndexMap<String, String>,
    #[serde(flatten, default)]
    pub(crate) extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Deserialize, Serialize)]
pub struct Assignment {
    pub lhs: String,
    pub rhs: String,
}

#[derive(Deserialize, Serialize)]
pub struct Circuit {
    pub version: String,
    pub module: String,
    pub timescale: Option<String>,
    pub ports: Vec<Port>,
    pub cells: Vec<Cell>,
    #[serde(default)]
    pub assignments: Vec<Assignment>,
}

static NET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z_][\p{L}\p{N}_]*\z").unwrap());

pub(crate) fn is_net(n: &str) -> bool {
    NET.is_match(n)
}

fn is_rhs(net: &str) -> bool {
    is_net(net) || matches!(net, "1'b0" | "1'b1")
}

impl Circuit {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != "bio2rtl-physical-dhir-v1" {
            return Err(format!("unsupported Physical DHIR: {}", self.version));
        }
        let mut names = BTreeSet::new();
        for c in &self.cells {
            if !names.insert(&c.name) {
                return Err(format!("duplicate cell name {}", c.name));
            }
            if c.kind.is_empty() {
                return Err(format!("missing cell type for {}", c.name));
            }
        }
        for a in &self.assignments {
            if !NET.is_match(&a.lhs) {
                return Err(format!("non-net assignment lhs: {}", a.lhs));
            }
            if !is_rhs(&a.rhs) {
                return Err(format!("non-structural assignment rhs: {}", a.rhs));
            }
        }
        Ok(())
    }

    pub fn verilog(&self) -> Result<String, String> {
        self.validate()?;
        let port_names: BTreeSet<_> = self.ports.iter().map(|p| &p.name).collect();
        let nets: BTreeSet<_> = self
            .cells
            .iter()
            .flat_map(|c| c.ports.values())
            .filter(|n| !port_names.contains(n) && NET.is_match(n))
            .collect();
        let declarations: Vec<_> = self
            .ports
            .iter()
            .map(|p| format!("{} wire {}", p.direction, p.name))
            .collect();
        let mut out = format!(
            "{}\n\nmodule {} (\n  {}\n);\n\n",
            self.timescale.as_deref().unwrap_or("`timescale 1ns/1ps"),
            self.module,
            declarations.join(",\n  ")
        );
        for net in nets {
            writeln!(out, "  wire {net};").unwrap();
        }
        out.push('\n');
        for c in &self.cells {
            let pins: Vec<_> = c.ports.iter().map(|(p, n)| format!(".{p}({n})")).collect();
            writeln!(out, "  {} {} ({});", c.kind, c.name, pins.join(", ")).unwrap();
        }
        out.push('\n');
        for a in &self.assignments {
            writeln!(out, "  assign {} = {};", a.lhs, a.rhs).unwrap();
        }
        out.push_str("endmodule\n");
        Ok(out)
    }
}

pub fn write_verilog(input: impl std::io::Read, path: &std::path::Path) -> Result<(), String> {
    let circuit: Circuit = serde_json::from_reader(input).map_err(|e| e.to_string())?;
    std::fs::write(path, circuit.verilog()?).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CIRCUIT: &str = r#"{"version":"bio2rtl-physical-dhir-v1","module":"mux_a","ports":[{"name":"out","direction":"output"}],"cells":[{"type":"mux","name":"sel","ports":{"Z":"net_b","B":"net_a","A":"1'b0"}}],"assignments":[{"lhs":"out","rhs":"net_b"}]}"#;

    #[test]
    fn preserves_pin_order_and_sorts_internal_wires() {
        let c: Circuit = serde_json::from_str(CIRCUIT).unwrap();
        let expected = "`timescale 1ns/1ps\n\nmodule mux_a (\n  output wire out\n);\n\n  wire net_a;\n  wire net_b;\n\n  mux sel (.Z(net_b), .B(net_a), .A(1'b0));\n\n  assign out = net_b;\nendmodule\n";
        assert_eq!(c.verilog().unwrap(), expected);
    }

    #[test]
    fn rejects_duplicate_instances_and_computed_assignments() {
        let mut c: Circuit = serde_json::from_str(CIRCUIT).unwrap();
        c.assignments[0].rhs = "net_a & net_b".into();
        assert!(c.verilog().unwrap_err().contains("non-structural"));
        let mut duplicate: Circuit = serde_json::from_str(CIRCUIT).unwrap();
        c.cells.append(&mut duplicate.cells);
        assert!(c.verilog().unwrap_err().contains("duplicate"));
    }
}
