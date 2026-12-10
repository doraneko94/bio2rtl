//! Extract care rows for each clock bank from the proved semantic transition relation.
use super::*;
type Column = Map<Vec<u8>, u8>;
pub(super) struct Specification {
    pub variables: Vec<String>,
    pub columns: Vec<Column>,
    pub ambiguous: Vec<Value>,
    pub transitions: usize,
}
fn combinations(specs: &[Value], target: Option<i64>, source: i64) -> Result<Vec<Map<&str, u8>>> {
    let ids = specs
        .iter()
        .map(|r| name(&r["id"]))
        .collect::<Result<Vec<_>>>()?;
    let mut result = Vec::new();
    for bits in predicates::states(specs.len())? {
        let row = ids.iter().copied().zip(bits).collect::<Map<_, _>>();
        let mut legal = true;
        for (spec, id) in specs.iter().zip(&ids) {
            let scope = spec
                .get("source_states")
                .filter(|v| !v.is_null())
                .map(crate::semantic_json::ints)
                .transpose()?;
            let value = row[id];
            if target.is_none() || scope.is_some_and(|v| !v.contains(&source)) {
                if truthy(&spec["qualified_outside_ambiguous_family"]) && value != 0 {
                    legal = false;
                    break;
                }
                continue;
            }
            let when = &spec["active_when"];
            if truthy(when)
                && i64::from(
                    *row.get(name(&when["role"])?)
                        .ok_or("unknown prerequisite role")?,
                ) != int(&when["value"])?
            {
                continue;
            }
            if let Some(bit) = spec.get("target_code_bit")
                && (target.unwrap().checked_shr(int(bit)? as u32).unwrap_or(0) & 1)
                    != i64::from(value)
            {
                legal = false;
                break;
            }
        }
        if legal {
            result.push(row);
        }
    }
    Ok(result)
}
pub(super) fn build(
    ctrl: &Value,
    plan: &Value,
    iface: &Value,
    banks: &Banks,
) -> Result<Specification> {
    let codes = predicates::control_codes(ctrl, plan)?;
    let mut transitions = Vec::new();
    let mut seen = Set::new();
    let mut families: Map<_, Set<_>> = Map::new();
    for r in items(&ctrl["semantic_transition_relation"]) {
        let Some(ev @ ("PHEVT_RISE" | "PHEVT_FALL")) = r["event"].as_str() else {
            continue;
        };
        let src = int(&r["source_state"])?;
        let next = int(&r["next_state"])?;
        if seen.insert((ev, src, next)) {
            transitions.push((ev, src, next));
            families.entry((ev, src)).or_default().insert(next);
        }
    }
    families.retain(|_, v| v.len() > 1);
    let roles = &iface["branch_roles"];
    let rise = items(&roles["rise"]);
    let fall = items(&roles["fall"]);
    let mut variables = banks.all_q();
    let mut columns = vec![Map::new(); variables.len()];
    let ids = rise
        .iter()
        .chain(fall)
        .map(|r| name(&r["id"]))
        .collect::<Result<Vec<_>>>()?;
    variables.extend(ids.iter().map(|s| s.to_string()));
    for &(event, s, n) in &transitions {
        let current = banks.row(*codes.get(&s).ok_or("unknown control source state")?);
        let &(nr, nf) = codes.get(&n).ok_or("unknown control target state")?;
        let rising = event == "PHEVT_RISE";
        let ambiguous = families.contains_key(&(event, s));
        let rr = combinations(rise, (rising && ambiguous).then_some(nr), s)?;
        let ff = combinations(fall, (!rising && ambiguous).then_some(nf), s)?;
        let (offset, code, names) = if rising {
            (0, nr, &banks.rise.q)
        } else {
            (banks.rise.q.len(), nf, &banks.fall.q)
        };
        for r in &rr {
            for f in &ff {
                let mut row = current.clone();
                row.extend(ids.iter().map(|id| f.get(id).unwrap_or_else(|| &r[id])));
                for (i, (q, bit)) in names
                    .iter()
                    .zip(predicates::bits(code, names.len()))
                    .enumerate()
                {
                    if let Some(old) = columns[offset + i].insert(row.clone(), bit)
                        && old != bit
                    {
                        let detail = row.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
                        return Err(format!(
                            "control truth conflict {q} ({detail}): {old} vs {bit}"
                        ));
                    }
                }
            }
        }
    }
    Ok(Specification{variables,columns,transitions:transitions.len(),ambiguous:families.into_iter().map(|((event,source),next)| json!({"event":event,"source_state":source,"next_states":next})).collect()})
}
