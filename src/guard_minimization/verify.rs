use super::*;
#[derive(Parser)]
struct Verify {
    #[arg(long)]
    source_ir: PathBuf,
    #[arg(long)]
    minimized_ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
}
fn ids<'a>(rs: impl IntoIterator<Item = &'a Rule<'a>>) -> Vec<Value> {
    rs.into_iter()
        .map(|r| r.row.get("rule_id").cloned().unwrap_or(json!("None")))
        .collect()
}
fn json_line(v: &Value) -> String {
    match v {
        Value::Array(a) => format!(
            "[{}]",
            a.iter().map(json_line).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", json!(k), json_line(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::String(_) => {
            let mut out = String::new();
            for c in v.to_string().chars() {
                if c < '\x7f' {
                    out.push(c);
                } else {
                    for unit in c.encode_utf16(&mut [0; 2]) {
                        write!(out, "\\u{unit:04x}").unwrap();
                    }
                }
            }
            out
        }
        _ => v.to_string(),
    }
}
pub(crate) fn verify(args: &[OsString]) -> Result<String> {
    let a = Verify::parse_from(args);
    let src: Value = read_json(&a.source_ir)?;
    let dst: Value = read_json(&a.minimized_ir)?;
    let rows = items(&src["update_rules"]);
    let grouped = groups(items(&dst["update_rules"]), true)?;
    let mut failures = Vec::new();
    let mut add = |v: Value| {
        if failures.len() < 32 {
            failures.push(v);
        }
    };
    let (mut wrong, mut hold, mut missing, mut cross) = (0, 0, 0, 0);
    for row in rows {
        let event = name(&row["event_class"])?;
        let target = name(&row["target"])?;
        let c = cube(row)?;
        let expected = &row["outcome"];
        let candidates = grouped.get(&(event, target)).map_or(&[][..], Vec::as_slice);
        let overlaps: Vec<_> = candidates
            .iter()
            .filter(|r| overlaps(&r.guard, &c))
            .collect();
        let different = ids(overlaps
            .iter()
            .copied()
            .filter(|r| r.row["outcome"] != *expected));
        let source = row.get("rule_id").cloned().unwrap_or(json!("None"));
        if !different.is_empty() {
            wrong += 1;
            add(
                json!({"source_rule":source,"event":event,"target":target,"reason":"different-outcome minimized rule overlaps source cube","minimized_rules":different}),
            );
        }
        if expected == &json!(["REG", target]) {
            if !overlaps.is_empty() {
                hold += 1;
                add(
                    json!({"source_rule":source,"event":event,"target":target,"reason":"HOLD source cube is updated by minimized rule","minimized_rules":ids(overlaps)}),
                );
            }
        } else if !candidates
            .iter()
            .any(|r| r.row["outcome"] == *expected && subsumes(&r.guard, &c))
        {
            missing += 1;
            add(
                json!({"source_rule":source,"event":event,"target":target,"reason":"non-HOLD source cube has no same-outcome minimized implicant that subsumes it"}),
            );
        }
    }
    for ((event, target), rs) in &grouped {
        for (i, a) in rs.iter().enumerate() {
            for b in &rs[i + 1..] {
                if a.row["outcome"] != b.row["outcome"] && overlaps(&a.guard, &b.guard) {
                    cross += 1;
                    add(
                        json!({"event":event,"target":target,"reason":"two different minimized outcomes overlap globally","minimized_rules":ids([a,b])}),
                    );
                }
            }
        }
    }
    let pass = wrong + hold + missing + cross == 0;
    let label = if pass { "PASS" } else { "FAIL" };
    let materialized = rows.iter().filter(|r| truthy(&r["materialize"])).count();
    let minimized: usize = grouped.values().map(Vec::len).sum();
    let data = json!({"source_relation_rows":rows.len(),"source_materialized_rows":materialized,"minimized_rules":minimized,"checked_source_rows":rows.len(),"uncovered_nonhold_rows":missing,
        "different_outcome_overlap_rows":wrong,"hold_rows_spuriously_updated":hold,"minimized_cross_outcome_overlap_pairs":cross,"semantic_pass":pass,"failure_examples":failures});
    let mut report = format!(
        "DEDICATED EVENT GUARD MINIMIZATION PROOF\n{}\nsource relation rows               : {}\nsource materialized rows           : {materialized}\nminimized rules                    : {minimized}\nchecked source rows                : {}\nuncovered non-HOLD rows            : {missing}\ndifferent-outcome overlap rows     : {wrong}\nHOLD rows spuriously updated       : {hold}\ncross-outcome minimized overlaps   : {cross}\nsemantic pass                      : {label}\n",
        "=".repeat(80),
        rows.len(),
        rows.len()
    );
    if !failures.is_empty() {
        writeln!(report, "\nFailure examples\n{}", "-".repeat(80)).unwrap();
        for e in failures {
            writeln!(report, "{}", json_line(&e)).unwrap();
        }
    }
    write_text(&a.output, &report)?;
    let mut p = a.output.into_os_string();
    p.push(".json");
    write_json(std::path::Path::new(&p), &data)?;
    if pass { Ok(report) } else { Err(report) }
}
