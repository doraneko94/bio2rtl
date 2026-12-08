//! Choose minimum covers jointly to account for cells shared between control bits.
use super::*;
use crate::boolean::Expr;
#[derive(Clone)]
pub(super) struct Candidate {
    pub expr: Value,
    repr: String,
    terms: Set<String>,
}
impl Candidate {
    pub fn new(expr: Value) -> Result<Self> {
        fn visit(e: &Expr, terms: &mut Set<String>) {
            if !terms.insert(e.repr()) {
                return;
            }
            match e {
                Expr::Not(a) => visit(a, terms),
                Expr::And(args) | Expr::Or(args) => {
                    for a in args {
                        visit(a, terms);
                    }
                }
                Expr::Xor(a, b) | Expr::Xnor(a, b) => {
                    visit(a, terms);
                    visit(b, terms);
                }
                Expr::Mux(a, b, c) => {
                    visit(a, terms);
                    visit(b, terms);
                    visit(c, terms);
                }
                Expr::Var(_) | Expr::Const(_) => {}
            }
        }
        let e = Expr::parse(&expr)?;
        let repr = e.repr();
        let mut terms = Set::new();
        visit(&e, &mut terms);
        Ok(Self { expr, repr, terms })
    }
}
pub(super) struct Output {
    pub legacy: Candidate,
    pub fallback: Value,
    pub choices: Vec<Candidate>,
}
pub(super) fn select(
    block: &Block,
    outputs: &[Output],
    helpers: &indexmap::IndexMap<String, Value>,
    area: &Value,
) -> Result<(Vec<Value>, Value)> {
    let count = outputs
        .iter()
        .map(|o| o.choices.len().max(1))
        .product::<num_bigint::BigUint>();
    if count > 4096u32.into() || outputs.len() <= 1 {
        let number =
            serde_json::from_str::<Value>(&count.to_string()).map_err(|e| e.to_string())?;
        return Ok((
            outputs.iter().map(|o| o.fallback.clone()).collect(),
            json!({"candidate_combinations":number,"used":false,"reason":"fallback"}),
        ));
    }
    let count = u32::try_from(count).map_err(|_| "unrepresentable cover count")? as usize;
    let mut complement = block.banks.complements();
    for (q, qb) in block.banks.complements() {
        complement.insert(qb, q);
    }
    let component = "phase_factorized_control_joint_score";
    let mut best = None;
    for i in 0..count {
        let mut index = i;
        let mut choices = Vec::new();
        for out in outputs.iter().rev() {
            let n = out.choices.len();
            choices.push(
                out.choices
                    .get(index % n)
                    .ok_or("empty minimum cover set")?,
            );
            index /= n;
        }
        choices.reverse();
        let dffs = block.dffs(choices.iter().map(|c| &c.expr));
        let cells = crate::cell_mapper::map_cells(
            &json!({"component_class":component,"interface_inputs":[],"interface_outputs":[],"combinational_outputs":helpers,"dffs":dffs,"complements":complement}),
            component,
            "j",
            None,
        )?;
        let cost = cells
            .iter()
            .map(|c| area[&c.kind].as_f64().unwrap_or_default())
            .sum::<f64>();
        let changed = choices
            .iter()
            .zip(outputs)
            .filter(|(c, o)| c.expr != o.legacy.expr)
            .count();
        let edits = choices
            .iter()
            .zip(outputs)
            .map(|(c, o)| c.terms.symmetric_difference(&o.legacy.terms).count())
            .sum::<usize>();
        let repr = choices.iter().map(|c| c.repr.as_str()).collect::<Vec<_>>();
        let score = (cells.len(), cost, changed, edits, repr);
        if best.as_ref().is_none_or(|(prev, _)| score < *prev) {
            best = Some((score, choices));
        }
    }
    let ((cells, cost, changed, edits, repr), selection) = best.ok_or("no joint control cover")?;
    Ok((
        selection.into_iter().map(|c| c.expr.clone()).collect(),
        json!({"candidate_combinations":count,"used":true,"mapped_cell_count":cells,"mapped_area_tiebreak_um2":cost,"changed_outputs_vs_legacy":changed,"structural_edit_distance_vs_legacy":edits,"selected_expression_repr":block.banks.all_q().into_iter().zip(repr).collect::<Map<_,_>>()}),
    ))
}
pub(super) fn dedup(choices: Vec<Candidate>) -> Vec<Candidate> {
    let mut choices = choices;
    choices.sort_by(|a, b| a.repr.cmp(&b.repr));
    choices.dedup_by(|a, b| a.expr == b.expr);
    choices
}
