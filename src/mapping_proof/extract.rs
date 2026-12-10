//! Extract independent recurrence expressions from a mapped netlist, retaining temporal devices.
use super::{Map, Result, Set, Value, json};
use crate::boolean::Expr;
use indexmap::IndexMap;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Gate {
    #[serde(rename = "type")]
    kind: String,
    ports: IndexMap<String, String>,
}
impl Gate {
    fn pin(&self, n: &str) -> Result<&str> {
        self.ports
            .get(n)
            .map(String::as_str)
            .ok_or_else(|| format!("{} lacks pin {n}", self.kind))
    }
}
#[derive(Deserialize)]
pub(crate) struct Recipe {
    component_class: String,
    selector_sha256: Option<String>,
    #[serde(default)]
    interface_inputs: Vec<String>,
    #[serde(default)]
    interface_outputs: Vec<String>,
    cells: Vec<Gate>,
}
impl Recipe {
    pub(super) fn global(inputs: Vec<String>, outputs: Vec<String>, cells: Vec<Gate>) -> Self {
        Self {
            component_class: "global_semantic_core".into(),
            selector_sha256: None,
            interface_inputs: inputs,
            interface_outputs: outputs,
            cells,
        }
    }
}
fn var(n: &str) -> Expr {
    Expr::Var(n.into())
}
fn lookup(env: &Map<String, Expr>, n: &str) -> Expr {
    env.get(n).cloned().unwrap_or_else(|| var(n))
}
fn gate_expression(g: &Gate, env: &Map<String, Expr>) -> Result<Expr> {
    let input = |pin: &str| -> Result<Expr> {
        Ok(match g.pin(pin)? {
            "1'b0" => Expr::Const(false),
            "1'b1" => Expr::Const(true),
            n => lookup(env, n),
        })
    };
    let boxed = |n| input(n).map(Box::new);
    let typ = g.kind.as_str();
    let val = match typ {
        _ if typ.starts_with("INV") => Expr::Not(boxed("A")?),
        "XOR2" => Expr::Xor(boxed("A")?, boxed("B")?),
        "XNOR2" => Expr::Xnor(boxed("A")?, boxed("B")?),
        "MUX2" => Expr::Mux(boxed("S")?, boxed("A")?, boxed("B")?),
        _ => {
            let gate = if typ.starts_with("AND") {
                typ.strip_suffix("_X1").unwrap_or(typ)
            } else {
                typ
            };
            let family = gate.trim_end_matches(['2', '3', '4']);
            let count = match &gate[family.len()..] {
                "2" => 2,
                "3" => 3,
                "4" => 4,
                _ => return Err(format!("unsupported Boolean-contract cell {typ}")),
            };
            let args = || {
                ["A", "B", "C", "D"][..count]
                    .iter()
                    .map(|k| input(k))
                    .collect::<Result<Vec<_>>>()
            };
            match family {
                "AND" => Expr::And(args()?),
                "OR" => Expr::Or(args()?),
                "NAND" => Expr::Not(Box::new(Expr::And(args()?))),
                "NOR" => Expr::Not(Box::new(Expr::Or(args()?))),
                _ => return Err(format!("unsupported Boolean-contract cell {typ}")),
            }
        }
    };
    Ok(val.canon())
}

fn latches(cells: &[Gate], outputs: &Set<&str>) -> Result<(Vec<Value>, Set<usize>)> {
    let nor = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            matches!(c.kind.as_str(), "NOR2" | "NOR3" | "NOR4")
                && c.ports.get("Y").is_some_and(|n| !n.is_empty())
        })
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    let mut skip = Set::new();
    for (ai, &(i, a)) in nor.iter().enumerate() {
        let ay = a.pin("Y")?;
        for &(j, b) in &nor[ai + 1..] {
            if skip.contains(&i) || skip.contains(&j) {
                continue;
            }
            let by = b.pin("Y")?;
            if !a.ports.iter().any(|(k, v)| k != "Y" && v == by)
                || !b.ports.iter().any(|(k, v)| k != "Y" && v == ay)
            {
                continue;
            }
            let a_is_q = if outputs.contains(ay) != outputs.contains(by) {
                outputs.contains(ay)
            } else {
                ay < by
            };
            let (qg, qbg, q, qb) = if a_is_q {
                (a, b, ay, by)
            } else {
                (b, a, by, ay)
            };
            let other = |g: &Gate, feedback: &str| {
                g.ports
                    .iter()
                    .filter(|(k, v)| k.as_str() != "Y" && v.as_str() != feedback)
                    .map(|(_, v)| v.clone())
                    .collect::<Vec<_>>()
            };
            let reset = other(qg, qb);
            let set = other(qbg, q);
            if reset.is_empty() || set.is_empty() {
                continue;
            }
            rows.push(json!({"kind":"set_reset_latch","implementation_class":"cross_coupled_nor","q":q,"qb":qb,"set_inputs":set,"reset_inputs":reset,"semantic":"cross_coupled_state_preserved"}));
            skip.insert(i);
            skip.insert(j);
        }
    }
    Ok((rows, skip))
}
pub(super) fn extract(
    r: &Recipe,
    selector: Option<&str>,
    allow: bool,
    clocks: &Set<String>,
) -> Result<Value> {
    let mut env = r
        .interface_inputs
        .iter()
        .map(|n| (n.clone(), var(n)))
        .collect::<Map<_, _>>();
    let outputs = r.interface_outputs.iter().map(String::as_str).collect();
    let (mut latches, skip) = if allow {
        latches(&r.cells, &outputs)?
    } else {
        (Vec::new(), Set::new())
    };
    let mut state = Set::new();
    for l in &latches {
        for k in ["q", "qb"] {
            state.insert(super::name(&l[k])?.to_string());
        }
    }
    for g in r.cells.iter().filter(|g| g.kind == "DFFR") {
        for k in ["Q", "QB"] {
            state.insert(g.pin(k)?.into());
        }
    }
    env.extend(state.iter().map(|n| (n.clone(), var(n))));
    let mut prims = Vec::new();
    let mut dffs = Vec::new();
    for (i, g) in r.cells.iter().enumerate() {
        if skip.contains(&i) || g.kind == "DFFR" {
            continue;
        }
        let y = g.pin("Y")?;
        let p = match g.kind.as_str() {
            "INV_X4" if clocks.contains(y) => Some((
                "clock_inverter",
                "X4",
                "clock_path_inversion_and_drive_preserved",
            )),
            "DEL4" => Some(("delay_element", "DEL4", "temporal_delay_preserved")),
            "CLKBUF_X4" => Some(("clock_buffer", "X4", "clock_path_buffer_preserved")),
            _ => None,
        };
        if allow && let Some((kind, class, semantic)) = p {
            let a = g.pin("A")?;
            prims.push(json!({"kind":kind,"implementation_class":class,"input":a,"output":y,"input_expr":lookup(&env,a).json(),"semantic":semantic}));
            env.insert(y.into(), var(y));
        } else {
            let e = gate_expression(g, &env)?;
            env.insert(y.into(), e);
        }
    }
    for l in &mut latches {
        for side in ["set", "reset"] {
            let mut exprs = json!({});
            for n in super::items(&l[format!("{side}_inputs")]) {
                let n = super::name(n)?;
                exprs[n] = lookup(&env, n).json();
            }
            l[format!("{side}_input_exprs")] = exprs;
        }
    }
    for g in r.cells.iter().filter(|g| g.kind == "DFFR") {
        dffs.push(json!({"q":g.pin("Q")?,"qb":g.pin("QB")?,"d_expr":lookup(&env,g.pin("D")?).json(),"clock":g.pin("CK")?,"reset":g.pin("RST")?,"cell":"DFFR"}));
    }
    let mut comb = json!({});
    for n in &r.interface_outputs {
        if !state.contains(n) {
            comb[n] = lookup(&env, n).json();
        }
    }
    Ok(
        json!({"version":"bio2rtl-neutral-boolean-sequential-contract-v1","component_class":r.component_class,"selector_sha256":selector.filter(|s|!s.is_empty()).or(r.selector_sha256.as_deref()),
        "interface_inputs":r.interface_inputs,"interface_outputs":r.interface_outputs,"combinational_outputs":comb,"dffs":dffs,
        "primitives":prims,"latches":latches,"bootstrap_source":"mapped component symbolic extraction; contract itself is technology-neutral"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn technology_primitives_are_rejected_by_boolean_gate_name() {
        for kind in ["DEL4", "CLKBUF_X4"] {
            let gate: Gate = serde_json::from_value(json!({
                "type": kind, "ports": {"A": "input", "Y": "output"}
            }))
            .unwrap();
            assert_eq!(
                gate_expression(&gate, &Map::new()).unwrap_err(),
                format!("unsupported Boolean-contract cell {kind}")
            );
        }
    }
}
