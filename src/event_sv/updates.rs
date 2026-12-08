//! Lower retained update rules into priority muxes or independent physical bit equations.
use super::conditions::Conditions;
use super::expr::{ONE, Renderer, ZERO, event};
use super::storage::Register;
use super::{Map, Result, Set, Value, items, name};
use std::fmt::Write;
pub fn priority(
    ir: &Value,
    regs: &[Register],
    rules: &[&Value],
    conds: &Conditions,
    render: &Renderer,
    sv: &mut String,
) -> Result<()> {
    sv.push_str("always_comb begin\n");
    for reg in regs.iter().filter(|r| r.physical()) {
        writeln!(sv, "    n_{} = r_{};", reg.id, reg.id).unwrap();
    }
    let mut grouped = Map::<_, Vec<_>>::new();
    for rule in rules {
        grouped
            .entry((name(&rule["event_class"])?, name(&rule["target"])?))
            .or_default()
            .push(*rule);
    }
    for ev in items(&ir["event_classes"]) {
        let e = name(&ev["event_class"])?;
        let mut opened = false;
        for reg in regs.iter().filter(|r| r.physical()) {
            let Some(updates) = grouped.get(&(e, reg.id)) else {
                continue;
            };
            if !opened {
                writeln!(sv, "    if ({}) begin", event(e)).unwrap();
                opened = true;
            }
            let mut groups = indexmap::IndexMap::<&Value, Vec<&str>>::new();
            for r in updates {
                groups
                    .entry(&r["outcome"])
                    .or_default()
                    .push(&conds[name(&r["rule_id"])?]);
            }
            for (i, (expr, ls)) in groups.into_iter().enumerate() {
                let kw = if i == 0 { "if" } else { "else if" };
                writeln!(
                    sv,
                    "        {kw} ({}) n_{} = {};",
                    ls.join(" | "),
                    reg.id,
                    render.render(expr)?
                )
                .unwrap();
            }
        }
        if opened {
            sv.push_str("    end\n");
        }
    }
    sv.push_str("end\n\n");
    Ok(())
}
fn disjunction(terms: Set<String>) -> String {
    if terms.is_empty() {
        ZERO.into()
    } else {
        terms.into_iter().collect::<Vec<_>>().join(" | ")
    }
}
pub fn bitwise(
    regs: &[Register],
    rules: &[&Value],
    conditions: &Conditions,
    render: &Renderer,
    lower: bool,
    sv: &mut String,
) -> Result<()> {
    let mut grouped = Map::<_, Vec<_>>::new();
    for rule in rules {
        grouped
            .entry(name(&rule["target"])?)
            .or_default()
            .push((&rule["outcome"], &conditions[name(&rule["rule_id"])?]));
    }
    for r in regs.iter().filter(|r| r.physical()) {
        let phys = format!("{}{}", r.id, r.suffix());
        writeln!(sv, "wire [{}:0] d_{phys};", r.bits.len() as i64 - 1).unwrap();
        let relevant = grouped.get(r.id).map_or(&[][..], Vec::as_slice);
        let update = disjunction(relevant.iter().map(|(_, a)| (*a).clone()).collect());
        for (i, &bit) in r.bits.iter().enumerate() {
            let mut sets = Set::new();
            for (outcome, a) in relevant {
                let rhs = render.bit(outcome, bit, lower)?;
                match rhs.as_str() {
                    ZERO => (),
                    ONE => {
                        sets.insert((*a).clone());
                    }
                    _ => {
                        sets.insert(format!("({a} & {rhs})"));
                    }
                }
            }
            writeln!(
                sv,
                "assign d_{phys}[{i}] = (r_{phys}[{i}] & ~({update})) | ({});",
                disjunction(sets)
            )
            .unwrap();
        }
        sv.push('\n');
    }
    Ok(())
}
