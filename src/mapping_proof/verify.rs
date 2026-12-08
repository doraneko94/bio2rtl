//! Check extracted and specified logic independently for each state and primitive boundary.
use super::{Map, Merged, Result, Set, Value, items, json, name};
use crate::{
    boolean::{Expr, proof::equivalence},
    semantic_literal::{repr, tuple_repr},
};

pub(super) struct Report {
    pub checks: u64,
    pub failures: Vec<String>,
    pub details: Vec<Value>,
    comb: Map<String, Expr>,
    qb: Map<String, String>,
}
impl Report {
    fn check(
        &mut self,
        kind: &str,
        net: &str,
        target: &Value,
        got: &Value,
        reason: &str,
    ) -> Result<()> {
        let target = Expr::parse(target)?
            .expand_named(&self.comb)?
            .normalize_complements(&self.qb)?;
        let got = Expr::parse(got)?.normalize_complements(&self.qb)?;
        let mut row = equivalence(&target, &got, 20)?;
        self.checks += row["checks"].as_u64().ok_or("missing truth table size")?;
        if row["equivalent"] != true {
            let ce = &row["counterexample"];
            let message = if matches!(kind, "dff" | "comb") {
                format!(
                    "{reason} {{'env': {}, 'a': {}, 'b': {}}}",
                    repr(&ce["env"]),
                    ce["a"],
                    ce["b"]
                )
            } else {
                reason.to_string()
            };
            self.failures.push(message);
        }
        row["kind"] = json!(kind);
        row["net"] = json!(net);
        self.details.push(row);
        Ok(())
    }
}
fn key(r: &Value, fields: &[&str]) -> Result<Vec<String>> {
    fields
        .iter()
        .map(|k| name(&r[k]).map(str::to_owned))
        .collect()
}
fn index<'a>(rows: &'a [Value], fields: &[&str]) -> Result<Map<Vec<String>, &'a Value>> {
    rows.iter().map(|r| Ok((key(r, fields)?, r))).collect()
}
fn key_list(map: &Map<Vec<String>, &Value>, width: usize) -> String {
    let rows = map
        .keys()
        .map(|k| {
            if width == 1 {
                repr(&json!(k[0]))
            } else {
                tuple_repr(&json!(k))
            }
        })
        .collect::<Vec<_>>();
    format!("[{}]", rows.join(", "))
}
fn paired<'a>(
    report: &mut Report,
    target: &'a [Value],
    actual: &'a [Value],
    fields: &[&str],
    kind: &str,
) -> Result<Vec<(Vec<String>, &'a Value, &'a Value)>> {
    let t = index(target, fields)?;
    let g = index(actual, fields)?;
    if t.keys().ne(g.keys()) {
        report.failures.push(format!(
            "{kind} set mismatch got={} target={}",
            key_list(&g, fields.len()),
            key_list(&t, fields.len())
        ));
    }
    Ok(g.into_iter()
        .filter_map(|(k, a)| t.get(&k).map(|&b| (k, b, a)))
        .collect())
}
pub(super) fn compare(m: &Merged, got: &Value) -> Result<Report> {
    let comb = m
        .comb
        .iter()
        .map(|(s, e)| Ok((s.clone(), Expr::parse(e)?)))
        .collect::<Result<_>>()?;
    let qb = m
        .dffs
        .iter()
        .chain(&m.latches)
        .map(|r| Ok((name(&r["qb"])?.into(), name(&r["q"])?.into())))
        .collect::<Result<_>>()?;
    let mut report = Report {
        failures: Vec::new(),
        details: Vec::new(),
        checks: 0,
        comb,
        qb,
    };
    for (k, t, g) in paired(&mut report, &m.dffs, items(&got["dffs"]), &["q"], "DFF Q")? {
        let q = &k[0];
        if ["clock", "reset", "qb"].iter().any(|f| t[f] != g[f]) {
            report
                .failures
                .push(format!("{q}: clock/reset/QB mismatch"))
        }
        report.check(
            "dff",
            q,
            &t["d_expr"],
            &g["d_expr"],
            &format!("{q}: recurrence mismatch"),
        )?;
    }
    for (n, e) in &m.comb {
        if let Some(a) = got["combinational_outputs"].get(n) {
            report.check("comb", n, e, a, &format!("{n}: comb mismatch"))?;
        } else {
            report
                .failures
                .push(format!("{n}: mapped combinational output missing"));
        }
    }
    for (k, t, g) in paired(
        &mut report,
        &m.prims,
        items(&got["primitives"]),
        &["kind", "implementation_class", "output"],
        "primitive",
    )? {
        let label = tuple_repr(&json!(k));
        if t["input"] != g["input"] {
            report
                .failures
                .push(format!("primitive {label}: input net mismatch"))
        }
        let (te, ge) = (json!(["VAR", t["input"]]), json!(["VAR", g["input"]]));
        report.check(
            "primitive",
            &k[2],
            t.get("input_expr").unwrap_or(&te),
            g.get("input_expr").unwrap_or(&ge),
            &format!("primitive {label}: driver mismatch"),
        )?;
    }
    for (k, t, g) in paired(
        &mut report,
        &m.latches,
        items(&got["latches"]),
        &["q", "qb"],
        "latch",
    )? {
        let label = tuple_repr(&json!(k));
        for side in ["set", "reset"] {
            let field = format!("{side}_input_exprs");
            let gexpr = &g[&field];
            let texpr = &t[&field];
            let actual = gexpr
                .as_object()
                .into_iter()
                .flat_map(|m| m.keys().map(String::as_str))
                .collect::<Set<_>>();
            let target = items(&t[format!("{side}_inputs")])
                .iter()
                .map(name)
                .collect::<Result<Set<_>>>()?;
            if actual != target {
                report.failures.push(format!(
                    "latch {label} {side} input set mismatch got={} target={}",
                    repr(&json!(actual)),
                    repr(&json!(target))
                ));
            }
            for &n in actual.intersection(&target) {
                let var = json!(["VAR", n]);
                let expected = texpr.get(n).or_else(|| m.comb.get(n)).unwrap_or(&var);
                report.check(
                    &format!("latch_{side}"),
                    n,
                    expected,
                    &gexpr[n],
                    &format!("latch {label} {side} {n} mismatch"),
                )?;
            }
        }
    }
    Ok(report)
}
