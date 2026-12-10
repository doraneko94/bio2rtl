use super::*;
use num_bigint::BigInt;
use num_traits::{One, Zero};
fn constant(e: &Value) -> Result<BigInt> {
    crate::semantic_json::wide_int(&e[1])
}

fn gpio_bits(e: &Value, bits: &mut Set<usize>) -> Result<()> {
    let Some(xs) = e.as_array() else {
        return Ok(());
    };
    if xs.first().is_some_and(|tag| tag == "OP") && e[1] == "AND" {
        let args = array(&e[2])?;
        if args.iter().any(|a| a[0] == "GPIO_INPUT") {
            for arg in args.iter().filter(|v| v[0] == "CONST") {
                let mask = constant(arg)?;
                if mask > BigInt::zero() && (&mask & (&mask - 1u8)).is_zero() {
                    bits.insert(usize::try_from(mask.bits() - 1).map_err(|e| e.to_string())?);
                }
            }
        }
    }
    for child in xs.iter().skip(1) {
        if child
            .as_array()
            .and_then(|xs| xs.first())
            .is_some_and(Value::is_array)
        {
            for term in items(child) {
                gpio_bits(term, bits)?;
            }
        } else {
            gpio_bits(child, bits)?;
        }
    }
    Ok(())
}

// Detector-free guards fold all operands. Only AND, ADD and SUB clamp the
// result to 32 bits here, matching the event product's arithmetic.
fn eval(e: &Value, gpio: &BigInt) -> Result<BigInt> {
    let mask = BigInt::from(u32::MAX);
    match e[0].as_str() {
        Some("CONST") => constant(e),
        Some("GPIO_INPUT") => Ok(gpio.clone()),
        Some("OP") => {
            let vals = array(&e[2])?
                .iter()
                .map(|a| eval(a, gpio))
                .collect::<Result<Vec<_>>>()?;
            let mut vals = vals.into_iter();
            Ok(match e[1].as_str() {
                Some("AND") => vals.fold(mask, |a, b| a & b),
                Some("OR") => vals.fold(BigInt::zero(), |a, b| a | b),
                Some("XOR") => vals.fold(BigInt::zero(), |a, b| a ^ b),
                Some("ADD") => vals.sum::<BigInt>() & mask,
                Some("SUB") => {
                    let first = vals.next().ok_or("missing subtraction operand")?;
                    vals.fold(first, |a, b| a - b) & mask
                }
                _ => return Err(format!("unsupported operator {}", e[1])),
            })
        }
        Some(op @ ("EQ" | "NE" | "ULT" | "UGE")) => {
            let (a, b) = (eval(&e[1], gpio)?, eval(&e[2], gpio)?);
            Ok(BigInt::from(match op {
                "EQ" => a == b,
                "NE" => a != b,
                "ULT" => a < b,
                _ => a >= b,
            }))
        }
        _ => Err(format!("unsupported expression {e}")),
    }
}

fn static_product(table: &Table) -> Result<Product> {
    let reset = table.reset;
    if !table.rows.is_empty() && table.rows.keys().copied().ne([reset]) {
        return Err(format!(
            "UNSUPPORTED detector-free control classes: {:?}",
            table.rows.keys().collect::<Vec<_>>()
        ));
    }
    let mut successors = Set::new();
    for row in table.event(reset, "EVENT_FREE").map(items).unwrap_or(&[]) {
        for m in items(&row["next_map"]) {
            successors.insert(m.get("code").map(int).transpose()?.unwrap_or(reset));
        }
    }
    if !successors.is_empty() && successors.iter().copied().ne([reset]) {
        return Err(format!(
            "UNSUPPORTED detector-free dynamic control transition: {:?}",
            successors.into_iter().collect::<Vec<_>>()
        ));
    }
    let graph = Graph::walk(vec![reset], |state, g| {
        g.edge(state, "EVENT_FREE", state.clone());
        Ok(())
    })?;
    let names = vec!["class".into()];
    let report = format!(
        concat!(
            "GENERIC EVENT LEGAL PRODUCT\n{}\nstrategy                  : STATIC_QUIESCENT\n",
            "scheduler sources         : 0\nscheduler detectors       : 0\nreachable states          : 1\nraw / unique edges        : 1 / 1\nRESULT                    : PASS\n"
        ),
        "=".repeat(88)
    );
    Ok(Product {
        graph,
        version: "legal-static-quiescent-product-v1",
        model: "STATIC_QUIESCENT",
        topology: json!({"scheduler_sources":0,"scheduler_detectors":0}),
        assumptions: &[
            "No sampled steady region or scheduler detector exists.",
            "EVENT_FREE denotes completion of startup into a proved quiescent terminal, not a synthesized recurring clock.",
        ],
        edge_tuple: event_columns(&names),
        state_tuple: names,
        unique_event_counts: false,
        report,
    })
}

pub(super) fn build(table: &Table) -> Result<Product> {
    let mut bits = Set::new();
    for by_event in table.rows.values() {
        for row in items(&by_event["EVENT_FREE"]) {
            for guard in items(&row["guard"]) {
                gpio_bits(&guard["expression"], &mut bits)?;
            }
            if let Some(outcomes) = row["preserved_outcomes"].as_object() {
                for expr in outcomes.values() {
                    gpio_bits(expr, &mut bits)?;
                }
            }
        }
    }
    if bits.is_empty() {
        return static_product(table);
    }
    let bits: Vec<_> = bits.into_iter().collect();
    let max_steps = bits
        .iter()
        .fold(table.rows.len(), |n, _| n.saturating_mul(2))
        .saturating_mul(8)
        .max(1);
    let mut steps = 0;
    let graph = Graph::walk(vec![table.reset], |state, g| {
        steps += 1;
        if steps > max_steps {
            return Err("detector-free input-reactive product did not converge".into());
        }
        let code = state[0];
        let rows = table.event(code, "EVENT_FREE").map(items).unwrap_or(&[]);
        let mut pre = vec![0; bits.len() + 1];
        pre[0] = code;
        loop {
            let gpio = bits
                .iter()
                .zip(&pre[1..])
                .filter(|(_, v)| **v == 1)
                .fold(BigInt::zero(), |word, (b, _)| word | (BigInt::one() << *b));
            'row: for row in rows {
                for guard in items(&row["guard"]) {
                    let truth = eval(&guard["expression"], &gpio)
                        .map_err(|e| format!("UNSUPPORTED detector-free input guard: {e}"))?;
                    let polarity = guard.get("polarity").map(int).transpose()?.unwrap_or(1) != 0;
                    if !truth.is_zero() != polarity {
                        continue 'row;
                    }
                }
                let choices = items(&row["next_map"]);
                if choices.is_empty() {
                    g.edge(&pre, "EVENT_FREE", vec![code]);
                }
                for m in choices {
                    g.edge(
                        &pre,
                        "EVENT_FREE",
                        vec![m.get("code").map(int).transpose()?.unwrap_or(code)],
                    );
                }
            }
            let Some(offset) = pre[1..].iter().rposition(|&v| v == 0) else {
                break;
            };
            pre[offset + 1] = 1;
            pre[offset + 2..].fill(0);
        }
        Ok(())
    })?;
    let mut edge_tuple = vec!["class".to_owned()];
    edge_tuple.extend(bits.iter().map(|b| format!("gpio{b}")));
    edge_tuple.extend(["event".into(), "next_class".into()]);
    let report = format!(
        concat!(
            "GENERIC EVENT LEGAL PRODUCT\n{}\nstrategy                  : DETECTOR_FREE_INPUT_REACTIVE\n",
            "input bits                : {:?}\nreachable classes         : {}\nraw / unique edges        : {} / {}\n",
            "EVENT_FREE hardware clock : NO\nRESULT                    : PASS\n"
        ),
        "=".repeat(88),
        bits,
        graph.classes(),
        graph.raw(),
        graph.edges.len()
    );
    Ok(Product {
        graph,
        version: "legal-detector-free-input-reactive-v1",
        model: "DETECTOR_FREE_INPUT_REACTIVE",
        topology: json!({"input_bits":bits,"scheduler_sources":0,"scheduler_detectors":0}),
        assumptions: &[
            "External GPIO values are environmental inputs, not scheduler state.",
            "EVENT_FREE labels an asynchronous input-reactive semantic relation and is never a synthesized hardware clock.",
        ],
        state_tuple: vec!["class".into()],
        edge_tuple,
        unique_event_counts: true,
        report,
    })
}
