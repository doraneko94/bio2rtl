//! Classify the distinct update sources of each loop-carried state.
use super::{Id, Model, Node, Report};
use crate::semantic_literal::tuple_repr;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write};

fn shape(model: &Model, id: Id, name: &str) -> Value {
    match &model.nodes[id] {
        Node::SemanticState {
            semantic_state_name,
        } if semantic_state_name == name => json!(["SELF"]),
        Node::SemanticState {
            semantic_state_name,
        } => json!(["OTHER_SEM_STATE", semantic_state_name]),
        Node::Const { value } => json!(["CONST", value]),
        Node::State { state_family } => json!(["PHYSICAL_STATE", state_family]),
        Node::Gpio {
            gpio_block,
            gpio_value,
        } => json!(["GPIO_SAMPLE", gpio_block, gpio_value]),
        Node::Livein { livein_name } => json!(["LIVEIN", livein_name]),
        Node::Op { operation, args } => json!([
            "OP",
            operation,
            args.iter()
                .map(|&c| shape(model, c, name))
                .collect::<Vec<_>>()
        ]),
        Node::Phi {
            phi_block,
            phi_inputs,
        } => json!([
            "PHI",
            phi_block,
            phi_inputs
                .iter()
                .map(|&(p, c)| (p, shape(model, c, name)))
                .collect::<Vec<_>>()
        ]),
    }
}

pub(super) fn analyze(model: &Model) -> Report {
    let mut rows = Vec::new();
    let mut text = format!(
        "SEMANTIC STATE ROLE ANALYSIS\n{}\nstates: {}\n\n",
        "=".repeat(78),
        model.semantic_state_definitions.len()
    );
    for (name, d) in model
        .semantic_state_definitions
        .iter()
        .collect::<BTreeMap<_, _>>()
    {
        let incoming: Vec<_> = d
            .incoming
            .iter()
            .map(|&(p, id)| (p, shape(model, id, name)))
            .collect();
        let mut distinct = BTreeMap::new();
        let mut has_self = false;
        for (_, value) in &incoming {
            if value[0] == "SELF" {
                has_self = true;
            } else {
                distinct.insert(tuple_repr(value), value);
            }
        }
        let unique: Vec<_> = distinct.into_values().collect();
        let role = match unique.as_slice() {
            [] => "PURE_HOLD",
            [v] if v[0] == "CONST" => "CONST_LATCH",
            [v] if v[0] == "GPIO_SAMPLE" => "GPIO_HISTORY_LATCH",
            [_] => "SINGLE_SOURCE_LATCH",
            _ => "CONTROL_HISTORY_STATE",
        };
        writeln!(
            text,
            "{name} @ BB{:03}: {role}\n  self hold : {}",
            d.block_id,
            if has_self { "True" } else { "False" }
        )
        .unwrap();
        for (p, value) in &incoming {
            writeln!(text, "  BB{p:03} -> {}", tuple_repr(value)).unwrap();
        }
        text.push('\n');
        rows.push(json!({"name":name,"block_id":d.block_id,"incoming":incoming,"has_self_hold":has_self,"nonself_unique":unique,"role":role}));
    }
    let data = json!({"rows":rows,"state_count":rows.len(),"notes":[
        "Classification is structural and independent of I2C signal names.",
        "SELF means the PHI carries the previous boundary value; non-self inputs are the actual update sources."
    ]});
    Report { data, text }
}
