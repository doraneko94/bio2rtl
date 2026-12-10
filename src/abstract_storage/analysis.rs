//! Monotone Cartesian over-approximation of register values at event boundaries.
use super::transition::{Expr, Transition};
use super::*;
use crate::event_expr::{Expression, Registers, product};
const NOTES: [&str; 7] = [
    "Reset values are included in every abstract domain.",
    "Transfer uses only feasibility-proven event-boundary source transitions.",
    "Unrepresentable guard correlations are ignored, which widens rather than narrows the domains.",
    "GPIO values are existentially enumerated from expression/guard dependency bits; no GPIO bit numbers are hard-coded.",
    "Natural-width lowering is therefore sound for every concrete execution represented by the source transition relation.",
    "Scheduler reachability, protocol names, transition identity, and basic-block identity are not used to justify state deletion or narrowing.",
    "Sparse encodings are reported as candidates only and are not applied.",
];
pub(super) struct Spec {
    role: &'static str,
    width: u32,
    mask: i64,
    reset: i64,
}
type Domains = Map<String, Set<i64>>;
fn reset(e: &Value) -> Result<i64> {
    if items(e).len() != 2 || e[0] != "CONST" {
        return Err(format!("expected constant reset, got {e}"));
    }
    int(&e[1])
}
fn specs(ir: &Value) -> Result<Map<String, Spec>> {
    let mut out = Map::new();
    let mut add = |name: &str, width: i64, initial: &Value, role| -> Result<()> {
        let width = u32::try_from(width).map_err(|e| e.to_string())?;
        let mask = 1_i64
            .checked_shl(width)
            .filter(|m| *m > 0)
            .ok_or_else(|| format!("unrepresentable state width {width}"))?
            - 1;
        let s = Spec {
            role,
            width,
            mask,
            reset: reset(initial)? & mask,
        };
        if out.insert(name.into(), s).is_some() {
            return Err("duplicate persistent state specification".into());
        }
        Ok(())
    };
    for r in array(&ir["architectural_registers"])? {
        let role = match r["kind"].as_str() {
            Some("PHYSICAL") => "ARCHITECTURAL",
            Some("SEMANTIC") => "SEMANTIC",
            _ => continue,
        };
        add(
            name(&r["provenance"])?,
            int(&r["width"])?,
            &r["reset"],
            role,
        )?;
    }
    for r in items(&ir["scheduler_owned_sources"]) {
        add(
            name(&r["source"])?,
            number(r, "width", 1)?,
            &r["initial_value"],
            "SCHEDULER",
        )?;
    }
    Ok(out)
}
struct Row<'a> {
    tr: &'a Transition,
    filtered: Map<String, Vec<i64>>,
    possible: bool,
}
impl<'a> Row<'a> {
    fn read(tr: &'a Transition, domains: &Domains) -> Result<Self> {
        let mut unary: Map<&str, Vec<_>> = Map::new();
        let empty = Registers::new();
        let mut possible = true;
        for (e, pol) in &tr.constraints {
            if !e.samples.is_empty() {
                continue;
            }
            if e.states.is_empty() {
                if (e.eval(&empty, &empty)? != 0) != *pol {
                    possible = false;
                    break;
                }
            } else if e.states.len() == 1 {
                unary
                    .entry(e.states.first().unwrap())
                    .or_default()
                    .push((e, *pol));
            }
        }
        let mut filtered = Map::new();
        if possible {
            for (s, guards) in unary {
                let Some(values) = domains.get(s) else {
                    continue;
                };
                let mut local = Vec::new();
                'values: for &v in values {
                    let state = Registers::from([(s.to_owned(), v)]);
                    for (e, pol) in &guards {
                        if (e.eval(&state, &empty)? != 0) != *pol {
                            continue 'values;
                        }
                    }
                    local.push(v);
                }
                if local.is_empty() {
                    possible = false;
                    break;
                }
                filtered.insert(s.into(), local);
            }
        }
        Ok(Self {
            tr,
            filtered,
            possible,
        })
    }
    fn outcomes(
        &self,
        expr: &Expr,
        domains: &Domains,
        mask: i64,
        fallbacks: &mut usize,
    ) -> Result<Set<i64>> {
        let names: Set<_> = expr
            .states
            .iter()
            .filter(|s| domains.contains_key(*s))
            .cloned()
            .collect();
        let mut values: Vec<Vec<i64>> = names
            .iter()
            .map(|s| {
                self.filtered
                    .get(s)
                    .cloned()
                    .unwrap_or_else(|| domains[s].iter().copied().collect())
            })
            .collect();
        if values.iter().any(Vec::is_empty) {
            return Ok(Set::new());
        }
        let mut deps = expr.samples.clone();
        let mut local = Vec::new();
        for (g, pol) in &self.tr.constraints {
            if g.states.is_subset(&names) {
                local.push((g, *pol));
                for (s, mask) in &g.samples {
                    *deps.entry(s.clone()).or_default() |= mask;
                }
            }
        }
        let size = values.iter().fold(1usize, |n, d| n.saturating_mul(d.len()));
        let combinations = deps.values().fold(size, |n, b| {
            n.saturating_mul(1usize.checked_shl(b.count_ones()).unwrap_or(usize::MAX))
        });
        if deps.values().any(|v| v.count_ones() > 12) || combinations > 250_000 {
            *fallbacks += 1;
            return Ok((0..=mask).collect());
        }
        for mask in deps.values() {
            let mut words = vec![0];
            for b in 0..32 {
                if mask & (1 << b) != 0 {
                    let len = words.len();
                    for i in 0..len {
                        words.push(words[i] | 1_i64 << b);
                    }
                }
            }
            values.push(words);
        }
        let refs: Vec<_> = values.iter().map(Vec::as_slice).collect();
        let mut results = Set::new();
        product(&refs, |tuple| {
            let states = names.iter().cloned().zip(tuple.iter().copied()).collect();
            let gpio = deps
                .keys()
                .cloned()
                .zip(tuple[names.len()..].iter().copied())
                .collect();
            for (g, pol) in &local {
                if (g.eval(&states, &gpio)? != 0) != *pol {
                    return Ok(());
                }
            }
            results.insert(expr.eval(&states, &gpio)? & mask);
            Ok(())
        })?;
        Ok(results)
    }
}

fn gpio_rows(ir: &Value) -> Result<Vec<Value>> {
    let mask = int(&ir["startup"]["gpio_mask_constant"])?;
    let mut rows = Vec::new();
    for (id, r) in by_id(&ir["architectural_registers"], "id")?
        .into_iter()
        .filter(|(_, r)| r["kind"] == "GPIO")
    {
        let start = reset(&r["reset"])? & mask;
        let mut ops = Vec::new();
        fn gpio_expr(e: &Value, id: &str) -> Result<()> {
            match e[0].as_str() {
                Some("CONST") => Ok(()),
                Some("REG") if e[1] == id => Ok(()),
                Some("OP")
                    if matches!(
                        e[1].as_str(),
                        Some("ADD" | "SUB" | "AND" | "OR" | "XOR" | "SHL" | "SHR")
                    ) =>
                {
                    for a in array(&e[2])? {
                        gpio_expr(a, id)?;
                    }
                    Ok(())
                }
                _ => Err(format!("unsupported GPIO update for {id}: {e}")),
            }
        }
        for rule in array(&ir["update_rules"])?
            .iter()
            .filter(|r| r["target"] == id && truthy(&r["materialize"]))
        {
            gpio_expr(&rule["outcome"], id)?;
            ops.push(Expression::parse(&rule["outcome"])?);
        }
        let mut seen = Set::from([start]);
        let mut pending = vec![start];
        let empty = Registers::new();
        while let Some(v) = pending.pop() {
            let state = Registers::from([(id.to_owned(), v)]);
            for e in &ops {
                let next = e.eval(&state, &empty, 0)? & mask;
                if seen.insert(next) {
                    pending.push(next);
                }
            }
        }
        let (mut vary, mut zeros, mut ones) = (Vec::new(), Vec::new(), Vec::new());
        let any = seen.iter().fold(0, |a, &v| a | v);
        let all = seen.iter().fold(mask, |a, &v| a & v);
        for i in 0..32 {
            let b = 1_i64 << i;
            if mask & b == 0 {
                continue;
            }
            if any & b == 0 {
                zeros.push(i);
            } else if all & b != 0 {
                ones.push(i);
            } else {
                vary.push(i);
            }
        }
        rows.push(json!({"register":id,"mask":mask,"reset_masked":start,"reachable_masked_values":seen,"variable_bits":vary,
            "constant_zero_bits":zeros,"constant_one_bits":ones,"storage_bits":vary.len(),"materialized_rules":ops.len(),
            "notes":["All materialized GPIO update rules were enabled nondeterministically; closure is an over-approximation.","Only startup gpio_mask_constant bits are physical Dedicated HW state."]}));
    }
    Ok(rows)
}

fn analyze(fse: &Value, ir: &Value) -> Result<(Value, String)> {
    let specs = specs(ir)?;
    let mut domains: Domains = specs
        .iter()
        .map(|(n, s)| (n.clone(), Set::from([s.reset])))
        .collect();
    let trs = array(&fse["transition_rows"])?
        .iter()
        .map(|r| Transition::new(r, &specs))
        .collect::<Result<Vec<_>>>()?;
    let mut cross = Set::new();
    let mut state_gpio = Set::new();
    for (g, _) in trs.iter().flat_map(|t| &t.constraints) {
        if g.states.len() > 1 {
            cross.insert(g.raw.to_string());
        }
        if !g.states.is_empty() && !g.samples.is_empty() {
            state_gpio.insert(g.raw.to_string());
        }
    }
    let mut fallbacks = 0;
    let mut iterations = 0;
    let mut final_rows = 0;
    let mut stable = false;
    for _ in 0..512 {
        iterations += 1;
        let mut additions = Domains::new();
        final_rows = 0;
        for tr in &trs {
            let row = Row::read(tr, &domains)?;
            if !row.possible {
                continue;
            }
            final_rows += 1;
            for (id, e) in &tr.changed {
                additions
                    .entry(id.clone())
                    .or_default()
                    .extend(row.outcomes(e, &domains, specs[id].mask, &mut fallbacks)?);
            }
        }
        let mut changed = false;
        for (id, new) in additions {
            let d = domains.get_mut(&id).unwrap();
            let n = d.len();
            d.extend(new);
            changed |= n != d.len();
        }
        if !changed {
            stable = true;
            break;
        }
    }
    if !stable {
        return Err("abstract storage analysis did not converge in 512 iterations".into());
    }
    let mut recurrences: Map<&str, Map<&str, usize>> = Map::new();
    for tr in &trs {
        if Row::read(tr, &domains)?.possible {
            for (id, kind) in &tr.classes {
                *recurrences.entry(id).or_default().entry(kind).or_default() += 1;
            }
        }
    }
    let mut state_rows = Vec::new();
    let mut state_report = String::new();
    let mut original = 0;
    let mut natural = 0;
    let mut log2 = 0.0;
    for (id, s) in &specs {
        let vals: Vec<_> = domains[id].iter().copied().collect();
        let n = vals.len();
        let constant = n == 1;
        let width = if constant {
            0
        } else {
            (i64::BITS - vals.last().unwrap().leading_zeros()).max(1)
        };
        let info = usize::BITS - (n - 1).leading_zeros();
        let sparse = (!constant && info < width).then_some(info);
        original += s.width;
        natural += width;
        log2 += (n as f64).log2();
        let mut notes = Vec::new();
        if width < s.width && !constant {
            notes.push(
                "natural zero-extended width narrowing is proven by Cartesian over-approximation",
            );
        }
        if constant {
            notes.push("constant under Cartesian over-approximation");
        }
        if sparse.is_some() {
            notes.push(
                "sparse encoding is a candidate only; no encoding/decoder is applied automatically",
            );
        }
        let counts = recurrences.entry(id).or_default();
        state_rows.push(json!({"state":id,"role":s.role,"original_width":s.width,"reset":s.reset,"reachable_values_upper_bound":vals,"reachable_value_count_upper_bound":n,
            "natural_width":width,"information_width_lower_bound_candidate":info,"constant":constant,"recurrence_classes":counts,"sparse_encoding_candidate_bits":sparse,"notes":notes}));
        let vs = if n <= 20 {
            format!("{vals:?}")
        } else {
            format!("{:?} ... {:?} ({n} values)", &vals[..8], &vals[n - 3..])
        };
        writeln!(
            state_report,
            "{id:24} role={:13} width={:2} natural={width:2} values={vs}",
            s.role, s.width
        )
        .unwrap();
        if let Some(bits) = sparse {
            writeln!(state_report, "  sparse candidate={bits} bit (NOT APPLIED)").unwrap();
        }
    }
    let gpio = gpio_rows(ir)?;
    let gpio_bits = gpio
        .iter()
        .map(|r| int(&r["storage_bits"]))
        .collect::<Result<Vec<_>>>()?
        .iter()
        .sum::<i64>();
    let total = i64::from(natural) + gpio_bits + 1;
    let payload = json!({"proof_model":MODEL,"source_transitions":trs.len(),"iterations":iterations,"final_potential_transition_rows":final_rows,
        "state_order":specs.keys().collect::<Vec<_>>(),"state_rows":state_rows,"original_storage_bits":original,"natural_storage_bits":natural,
        "cartesian_value_product_log2_upper_bound":if specs.is_empty(){json!(0)}else{json!(log2)},
        "expression_full_domain_fallbacks":fallbacks,"ignored_cross_state_guard_constraints":cross.len(),"ignored_state_gpio_guard_constraints":state_gpio.len(),"notes":NOTES,
        "packed_gpio_state":gpio,"storage_summary":{"non_gpio_scheduler_natural_bits":natural,"packed_gpio_bits":gpio_bits,"active_run_bits":1,"total_natural_bits":total}});
    let mut report = format!(
        "CORRECTED EVENT-BOUNDARY ABSTRACT STORAGE ANALYSIS\n{}\nproof model                         : {MODEL}\nsource transitions                  : {}\niterations                          : {iterations}\nfinal potential transition rows     : {final_rows}\noriginal non-GPIO+scheduler storage : {original} bit\nnatural non-GPIO+scheduler storage  : {natural} bit\npacked GPIO storage                 : {gpio_bits} bit\nactive_run                          : 1 bit\ntotal natural storage               : {total} bit\nfull-domain fallbacks               : {fallbacks}\n\nPersistent state families\n{}\n{state_report}\nPacked GPIO\n{}\n",
        "=".repeat(94),
        trs.len(),
        "-".repeat(94),
        "-".repeat(94)
    );
    for r in gpio {
        let hex = ints(&r["reachable_masked_values"])?
            .iter()
            .map(|v| format!("'{v:#x}'"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            report,
            "{:8} storage={} variable_bits={:?} values=[{hex}]",
            name(&r["register"])?,
            r["storage_bits"],
            ints(&r["variable_bits"])?
        )
        .unwrap();
    }
    writeln!(report, "\nNotes\n{}", "-".repeat(94)).unwrap();
    for note in NOTES {
        writeln!(report, "- {note}").unwrap();
    }
    Ok((payload, report))
}
#[derive(Parser)]
struct Analyze {
    #[arg(long)]
    transitions: PathBuf,
    #[arg(long)]
    dedicated_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Analyze::parse_from(args);
    let (data, report) = analyze(&read_json(&a.transitions)?, &read_json(&a.dedicated_ir)?)?;
    write_text(&a.output, &report)?;
    let mut p = a.output.as_os_str().to_owned();
    p.push(".json");
    write_json(std::path::Path::new(&p), &data)?;
    Ok(format!(
        "{}\n{}\n",
        report.lines().take(10).collect::<Vec<_>>().join("\n"),
        a.output.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unreachable_updates_and_wide_gpio_dependencies_respect_the_storage_proof() {
        let ir = json!({"startup":{"gpio_mask_constant":0},"architectural_registers":[{"id":"P","kind":"PHYSICAL","provenance":"counter","width":3,"reset":["CONST",0]}],"update_rules":[]});
        let fse = json!({"transition_rows":[
            {"constraints":[{"predicate":"('BOOL', False)","polarity":true}],"physical_outcome":[{"state":"counter","expr":["OP","unused_operation",[["STATE","counter"],["CONST",1]]]}]},
            {"constraints":[],"physical_outcome":[{"state":"counter","expr":["GPIO_SAMPLE",0,"pins"]}]}
        ]});
        let (result, _) = analyze(&fse, &ir).unwrap();
        assert_eq!(result["final_potential_transition_rows"], 1);
        assert_eq!(result["iterations"], 2);
        assert_eq!(result["expression_full_domain_fallbacks"], 2);
        assert_eq!(
            result["state_rows"][0]["reachable_values_upper_bound"],
            json!([0, 1, 2, 3, 4, 5, 6, 7])
        );
    }
}
