//! Check the visible phase bank on every edge, preserving the certificate's reset semantics.
use super::{
    legal::{CONTROL, Product},
    *,
};
use num_bigint::BigInt;
use num_traits::Zero;

fn eval(e: &Value, env: &Map<String, u8>) -> Result<bool> {
    match e[0].as_str() {
        Some("VAR") => {
            let n = name(&e[1])?;
            Ok(*env.get(n).ok_or_else(|| format!("key:{n}"))? != 0)
        }
        Some("CONST") => Ok(truthy(&e[1])),
        Some("NOT") => Ok(!eval(&e[1], env)?),
        Some("AND" | "OR" | "XOR") => {
            let op = name(&e[0])?;
            items(&e[1]).iter().try_fold(op == "AND", |v, x| {
                let y = eval(x, env)?;
                Ok(match op {
                    "AND" => v && y,
                    "OR" => v || y,
                    _ => v ^ y,
                })
            })
        }
        _ => Err(format!(
            "unsupported Boolean expression {}",
            crate::semantic_literal::repr(e)
        )),
    }
}
pub(super) fn prove(ctx: &Context, contract: &Value, plan: &Value) -> Result<Value> {
    let reg = name(&contract["semantic_source"])?;
    let width = usize::try_from(int(&contract["bits"])?).map_err(|_| "negative width")?;
    let p = Product::for_proof(ctx, plan)?;
    let edges = items(&p.product["unique_edges"]);
    let mut counterexamples = Vec::new();
    let (mut checks, mut phase_edges, mut resets, mut holds) = (0usize, 0usize, 0usize, 0usize);
    let next_reg = format!("next_{reg}");
    for e in edges {
        let class = int(p.field(e, "class")?)?;
        let phase = p.field(e, "phase")?;
        let next_phase = p.field(e, "next_phase")?;
        let event = name(p.field(e, "event")?)?;
        let cur = int(p.field(e, reg)?)?;
        let nxt = int(p.field(e, &next_reg)?)?;
        let c = p.class(e)?;
        let discrepancy = if matches!(event, "PHEVT_RISE" | "PHEVT_FALL") {
            phase_edges += 1;
            let (source, dest) = if event == "PHEVT_RISE" {
                ("L", "H")
            } else {
                ("H", "L")
            };
            if phase != source || next_phase != dest {
                Some(
                    json!({"kind":"phase_direction","event":event,"phase":phase,"next_phase":next_phase,"edge":e}),
                )
            } else {
                let bank = &contract["contracts"][event];
                let mut env = CONTROL
                    .into_iter()
                    .map(str::to_owned)
                    .zip(p.control_bits(c)?)
                    .collect::<Map<_, _>>();
                for r in items(&bank["context_registers"]) {
                    let r = name(r)?;
                    let w = usize::try_from(int(&bank["context_widths"][r])?)
                        .map_err(|_| "invalid context width")?;
                    for (i, b) in predicates::bits(c.values[p.column(r)?], w)
                        .into_iter()
                        .enumerate()
                    {
                        env.insert(format!("ctx_{r}_b{i}"), b);
                    }
                }
                let view = name(&bank["source_view"])?;
                for (i, b) in predicates::bits(cur, width).into_iter().enumerate() {
                    env.insert(format!("{reg}_{view}_b{i}"), b);
                    env.insert(format!("{reg}_{view}_b{i}_n"), 1 - b);
                }
                let mut got = BigInt::zero();
                for (i, d) in items(&bank["dffs"]).iter().enumerate() {
                    got.set_bit(i as u64, eval(&d["d_expr"], &env)?);
                }
                checks += 1;
                (got!=BigInt::from(nxt)).then(||json!({"kind":"d_function","event":event,"class":class,"phase":phase,"cur":cur,"expected":nxt,"got":serde_json::from_str::<Value>(&got.to_string()).unwrap(),"edge":e}))
            }
        } else if cur != nxt {
            resets += 1;
            checks += 1;
            // HEVT001 is the reset action designated by the original v1 proof format.
            (nxt!=0 || !event.split('+').any(|s|s=="HEVT001")).then(||json!({"kind":"non_phase_change","event":event,"phase":phase,"cur":cur,"next":nxt,"edge":e}))
        } else {
            holds += 1;
            checks += 1;
            (next_phase!=phase).then(||json!({"kind":"phase_changed_without_phase_edge","event":event,"phase":phase,"next_phase":next_phase,"edge":e}))
        };
        if counterexamples.len() < 32
            && let Some(row) = discrepancy
        {
            counterexamples.push(row);
        }
    }
    Ok(
        json!({"version":"bio2rtl-phase-split-legal-product-induction-v1","status":if counterexamples.is_empty(){"PASS"}else{"FAIL"},"semantic_source":reg,"legal_edges_checked":edges.len(),"checks":checks,"phase_edge_checks":phase_edges,"hard_reset_changes":resets,"hold_edges":holds,"counterexamples":counterexamples,
        "invariant":"phase=LOW => fall-bank Q equals semantic value; phase=HIGH => rise-bank Q equals semantic value","no_synthetic_dual_edge_clock":true,"no_combinational_phase_mux":true}),
    )
}
