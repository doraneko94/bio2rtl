//! Emit edge-triggered storage from the same Boolean recurrences used by the mapper.
use super::*;
use crate::boolean::Expr;
use std::collections::BTreeSet;
use std::fmt::Write;

fn expression(e: &Expr) -> String {
    use Expr::*;
    match e {
        Const(b) => format!("1'b{}", u8::from(*b)),
        Var(n) => n.clone(),
        Not(x) => format!("~({})", expression(x)),
        And(xs) | Or(xs) => {
            let and = matches!(e, And(_));
            if xs.is_empty() {
                return format!("1'b{}", u8::from(and));
            }
            format!(
                "({})",
                xs.iter()
                    .map(expression)
                    .collect::<Vec<_>>()
                    .join(if and { " & " } else { " | " })
            )
        }
        Xor(a, b) | Xnor(a, b) => format!(
            "({} {} {})",
            expression(a),
            if matches!(e, Xor(..)) { "^" } else { "~^" },
            expression(b)
        ),
        Mux(s, a, b) => format!(
            "({} ? {} : {})",
            expression(s),
            expression(b),
            expression(a)
        ),
    }
}

pub(super) fn generate(build: &Path, io: &[Value], ir: &Value) -> Result<(String, bool, Value)> {
    let product = read(&build.join("semantic/legal_product.json"))?;
    let graph = read(&build.join("neutral_component_graph.json"))?;
    let sampled = product["topology"]["phase_input_bit"].is_number();
    if sampled {
        // This backend already emits a complete synchronous event machine. Startup
        // waits until its machine-derived GPIO predicate holds (e.g. an idle bus).
        if list(&ir["startup"]["startup_run_predicates"])?.is_empty() {
            return Err("unsupported sampled startup predicate".into());
        }
        let rtl = fs::read_to_string(build.join("semantic/phase40.sv"))?;
        return Ok((rtl, true, ir["storage_optimization"].clone()));
    }
    let contract = read(&build.join("semantic_neutral_contracts/natural_event_state.json"))?;
    if list(&graph["component_order"])?
        .iter()
        .any(|c| c != "event_detectors" && c != "natural_event_state")
        || !list(&ir["startup"]["startup_wait_predicates"])?.is_empty()
    {
        return Err("direct edge backend requires only recovered event and storage components with unconditional entry".into());
    }
    let events = &contract["neutral_interface_binding"]["event_nets"];
    let mut sv = String::from(
        "module bio2rtl_generated(input wire reset, input wire [31:0] gpio_in, output wire [31:0] gpio_out, output wire [31:0] gpio_oe);\n",
    );
    let mut clocks = BTreeSet::new();
    for d in list(&contract["dffs"])? {
        let q = text(&d["q"])?;
        let qb = text(&d["qb"])?;
        let event = events
            .as_object()
            .ok_or("missing event bindings")?
            .iter()
            .find(|(_, v)| **v == d["clock"])
            .ok_or("unknown storage clock")?
            .0;
        let edge = &product["topology"]["data_events"][event];
        let bit = edge["input_bit"]
            .as_u64()
            .filter(|b| *b < 32)
            .ok_or("unknown edge source")?;
        let pol = match text(&edge["edge"])? {
            "RISE" => "posedge",
            "FALL" => "negedge",
            _ => return Err("unsupported edge".into()),
        };
        clocks.insert(bit);
        let data = expression(&Expr::parse(&d["d_expr"])?);
        writeln!(
            sv,
            "reg {q};\nwire {qb} = ~{q};\nalways @({pol} gpio_in[{bit}] or posedge reset)\n  if (reset) {q} <= 1'b0; else {q} <= {data};"
        )?;
    }
    if clocks.len() != 1
        || !io
            .iter()
            .any(|p| p["bio_gpio"].as_u64() == clocks.first().copied() && p["clock_source"] == true)
    {
        return Err("unsupported external clock domain".into());
    }
    for (name, v) in contract["combinational_outputs"]
        .as_object()
        .ok_or("missing next-state logic")?
    {
        writeln!(sv, "wire {name} = {};", expression(&Expr::parse(v)?))?;
    }
    let support = read(&build.join("physical_support_inferred.json"))?;
    let bindings = &support["resolved_support"];
    let mut data = vec!["1'b0".to_owned(); 32];
    let mut enable = 0u32;
    for pin in io {
        let bit = pin["bio_gpio"].as_u64().ok_or("missing GPIO")? as usize;
        let pad = list(&bindings["pads"])?
            .iter()
            .find(|v| v["name"] == pin["name"])
            .ok_or("missing pad binding")?;
        match text(&pad["kind"])? {
            "direct_input" => writeln!(sv, "wire {} = gpio_in[{bit}];", text(&pad["core_net"])?)?,
            "gpio_output" => {
                if pad["bindings"]["DIR"] != "1'b0" || pad["bindings"]["DIR_B"] != "1'b1" {
                    return Err("direct output requires a statically enabled pad".into());
                }
                let name = text(&pad["bindings"]["OUT"])?;
                let a = list(&graph["assignments"])?
                    .iter()
                    .find(|v| v["lhs"] == name);
                data[bit] = a
                    .map(|v| text(&v["rhs"]))
                    .transpose()?
                    .unwrap_or(name)
                    .to_owned();
                enable |= 1 << bit;
            }
            other => return Err(format!("unsupported direct-event pad {other}").into()),
        }
    }
    data.reverse();
    writeln!(
        sv,
        "assign gpio_out = {{{}}};\nassign gpio_oe = 32'h{enable:08x};\nendmodule",
        data.join(", ")
    )?;
    Ok((sv, false, contract["dffs"].clone()))
}
