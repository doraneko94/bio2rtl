//! Simulate the actual emitted standard-cell Verilog with simultaneous DFF updates.
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

type Result<T> = std::result::Result<T, String>;
type Nets<'a> = HashMap<&'a str, bool>;
static CELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z0-9_]+)\s+([A-Za-z0-9_]+)\s*\((.*)\);\s*$").unwrap());
static PIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.([A-Za-z0-9_]+)\(([^)]+)\)").unwrap());
static ASSIGN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*assign\s+([A-Za-z0-9_]+)\s*=\s*([^;]+)\s*;\s*$").unwrap());

enum Gate<'a> {
    Inv(&'a str),
    And(Vec<&'a str>, bool),
    Or(Vec<&'a str>, bool),
    Xor(&'a str, &'a str, bool),
    Mux(&'a str, &'a str, &'a str),
}
fn lookup(net: &str, env: &Nets) -> Option<bool> {
    match net {
        "1'b0" => Some(false),
        "1'b1" => Some(true),
        _ => env.get(net).copied(),
    }
}
impl<'a> Gate<'a> {
    fn parse(typ: &str, pin: impl Fn(&str) -> Result<&'a str>) -> Result<Self> {
        match typ {
            _ if typ.starts_with("INV") => Ok(Self::Inv(pin("A")?)),
            "XOR2" | "XNOR2" => Ok(Self::Xor(pin("A")?, pin("B")?, typ == "XNOR2")),
            "MUX2" => Ok(Self::Mux(pin("S")?, pin("A")?, pin("B")?)),
            _ => {
                let kind = if typ.starts_with("AND") {
                    typ.strip_suffix("_X1").unwrap_or(typ)
                } else {
                    typ
                };
                let size = match kind.as_bytes().last() {
                    Some(d @ b'2'..=b'4') => usize::from(*d - b'0'),
                    _ => return Err(format!("unknown gate {typ}")),
                };
                let inputs = ["A", "B", "C", "D"][..size]
                    .iter()
                    .map(|p| pin(p))
                    .collect::<Result<_>>()?;
                match &kind[..kind.len() - 1] {
                    "AND" | "NAND" => Ok(Self::And(inputs, typ.starts_with('N'))),
                    "OR" | "NOR" => Ok(Self::Or(inputs, typ.starts_with('N'))),
                    _ => Err(format!("unknown gate {typ}")),
                }
            }
        }
    }
    fn value(&self, env: &Nets) -> Option<bool> {
        let read = |n: &str| lookup(n, env);
        match self {
            Self::Inv(a) => Some(!read(a)?),
            Self::Xor(a, b, invert) => Some(read(a)? ^ read(b)? ^ invert),
            Self::Mux(s, a, b) => match read(s) {
                Some(true) => read(b),
                Some(false) => read(a),
                None => read(a).filter(|a| Some(*a) == read(b)),
            },
            Self::And(inputs, invert) | Self::Or(inputs, invert) => {
                let controlling = matches!(self, Self::Or(..));
                let mut all_known = true;
                for pin in inputs {
                    match read(pin) {
                        Some(v) if v == controlling => return Some(v ^ invert),
                        None => all_known = false,
                        _ => (),
                    }
                }
                all_known.then_some(!controlling ^ invert)
            }
        }
    }
}
struct Dff<'a> {
    name: &'a str,
    d: &'a str,
    q: &'a str,
    qb: &'a str,
}
#[derive(Default)]
struct Circuit<'a> {
    dffs: Vec<Dff<'a>>,
    gates: Vec<(&'a str, Gate<'a>)>,
    assigns: Vec<(&'a str, &'a str)>,
}
impl<'a> Circuit<'a> {
    fn parse(input: &'a str) -> Result<Self> {
        let mut circuit = Self::default();
        for line in input.lines() {
            if let Some(c) = CELL.captures(line) {
                let (_, [typ, name, args]) = c.extract();
                let pins: HashMap<_, _> = PIN
                    .captures_iter(args)
                    .map(|p| {
                        let (_, [k, v]) = p.extract();
                        (k, v.trim())
                    })
                    .collect();
                let pin = |p: &str| {
                    pins.get(p)
                        .copied()
                        .ok_or_else(|| format!("missing {name}.{p}"))
                };
                match typ {
                    "DFFR" => circuit.dffs.push(Dff {
                        name,
                        d: pin("D")?,
                        q: pin("Q")?,
                        qb: pin("QB")?,
                    }),
                    "DEL4" | "CLKBUF_X4" | "INV_X4" => (),
                    _ => {
                        if let Some(&out) = pins.get("Y") {
                            circuit.gates.push((out, Gate::parse(typ, pin)?))
                        }
                    }
                }
            } else if let Some(c) = ASSIGN.captures(line) {
                let (_, [lhs, rhs]) = c.extract();
                circuit.assigns.push((lhs, rhs.trim()));
            }
        }
        if circuit.dffs.is_empty() {
            return Err("no DFFR in structural Verilog".into());
        }
        Ok(circuit)
    }
    fn settle(&self, env: &mut Nets<'a>) -> Result<()> {
        for _ in 0..256 {
            let mut changed = false;
            for (out, gate) in &self.gates {
                if let Some(v) = gate.value(env) {
                    changed |= env.insert(out, v) != Some(v);
                }
            }
            for &(lhs, rhs) in &self.assigns {
                if let Some(v) = lookup(rhs, env) {
                    changed |= env.insert(lhs, v) != Some(v);
                }
            }
            if !changed {
                return Ok(());
            }
        }
        Err("combinational logic did not settle".into())
    }
}
pub(super) fn simulate(input: &str, steps: usize) -> Result<Vec<u8>> {
    let circuit = Circuit::parse(input)?;
    let mut env = HashMap::from([("reset", false), ("tick", true)]);
    for ff in &circuit.dffs {
        env.insert(ff.q, false);
        env.insert(ff.qb, true);
    }
    circuit.settle(&mut env)?;
    let mut observed = Vec::new();
    for edge in 1..=steps {
        let next = circuit
            .dffs
            .iter()
            .map(|ff| {
                lookup(ff.d, &env).ok_or_else(|| {
                    format!("unresolved D input at edge {edge}: {}.{}", ff.name, ff.d)
                })
            })
            .collect::<Result<Vec<_>>>()?;
        for (ff, value) in circuit.dffs.iter().zip(next) {
            env.insert(ff.q, value);
            env.insert(ff.qb, !value);
        }
        circuit.settle(&mut env)?;
        observed
            .push(u8::from(*env.get("out_out").ok_or_else(|| {
                format!("out_out unresolved after edge {edge}")
            })?));
    }
    Ok(observed)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_flip_flops_sample_the_same_pre_edge_state() {
        let source = "\
DFFR first (.D(nq0), .Q(q0), .QB(nq0));
DFFR second (.D(q0), .Q(q1), .QB(nq1));
assign out_out = q1;";
        assert_eq!(simulate(source, 4).unwrap(), [0, 1, 0, 1]);
        let broken = source.replace(".D(q0)", ".D(floating)");
        assert!(
            simulate(&broken, 4)
                .unwrap_err()
                .contains("second.floating")
        );
    }
    #[test]
    fn unknown_inputs_only_propagate_if_observable() {
        let env = HashMap::from([("high", true), ("low", false)]);
        assert_eq!(Gate::Mux("unset", "low", "low").value(&env), Some(false));
        assert_eq!(Gate::Mux("unset", "low", "high").value(&env), None);
        assert_eq!(
            Gate::And(vec!["unset", "low"], true).value(&env),
            Some(true)
        );
        assert_eq!(Gate::Or(vec!["unset", "low"], false).value(&env), None);
    }
}
