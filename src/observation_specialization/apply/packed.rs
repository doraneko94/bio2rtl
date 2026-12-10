//! Replace only a contiguous suffix, so all retained physical bit indices stay stable.
use super::*;
use crate::event_relation::quoted_name;
use indexmap::IndexMap;

const VERSION: &str = "observation-local-packed-bit-specialized-sv-v1";

fn expression(pattern: String) -> Result<Regex> {
    Regex::new(&pattern).map_err(|e| e.to_string())
}

fn apply_register(
    source: &mut String,
    rid: &str,
    spec: &Value,
    rows: &[&Value],
    widths: &Map<&str, i64>,
    details: &mut String,
) -> Result<Option<(usize, Value)>> {
    let stored = ints(&spec["stored_bits"])?;
    let high = int(&spec["semantic_width"])? - 1;
    let mut formulas = IndexMap::new();
    for r in rows {
        formulas.insert(int(&r["semantic_bit"])?, &r["formula"]);
    }
    let removed: Vec<_> = stored
        .iter()
        .enumerate()
        .filter_map(|(i, b)| formulas.contains_key(b).then_some(i))
        .collect();
    if removed.is_empty() {
        return Ok(None);
    }
    let old = stored.len();
    let new = old - removed.len();
    if removed.iter().copied().ne(new..old) {
        return Err(format!(
            "FAIL non-suffix packed removal unsupported {rid}: {removed:?}"
        ));
    }
    let reg = regex::escape(rid);
    let uses = removed
        .iter()
        .map(|&i| Ok((i, expression(format!(r"\br_{reg}_packed\[{i}\]"))?)))
        .collect::<Result<Vec<_>>>()?;
    let mut terms = Vec::new();
    for (i, bit) in stored[..new].iter().enumerate() {
        let assign = expression(format!(r"(?m)^assign d_{reg}_packed\[{i}\] = (.*?);$"))?;
        let caps = assign
            .captures(source)
            .ok_or_else(|| format!("FAIL missing kept d_{rid}_packed[{i}]"))?;
        if let Some((j, _)) = uses.iter().find(|(_, re)| re.is_match(&caps[1])) {
            return Err(format!("FAIL kept bit reads removed packed index {j}"));
        }
        terms.push(format!("({{{high}'b0, r_{rid}_packed[{i}]}} << {bit})"));
    }
    let mut replacements = Map::new();
    let mut labels = Vec::new();
    for (bit, formula) in formulas {
        let rhs = render(formula, widths)?;
        terms.push(format!("({{{high}'b0, {rhs}}} << {bit})"));
        labels.push(format!("{bit}: {}", quoted_name(&rhs)));
        replacements.insert(bit, rhs);
    }
    let alias = expression(format!(r"(?m)^wire \[{high}:0\] r_{reg} = .*?;$"))?
        .find(source)
        .ok_or_else(|| format!("FAIL semantic alias missing {rid}"))?
        .range();
    source.replace_range(
        alias,
        &format!("wire [{high}:0] r_{rid} = {};", terms.join(" | ")),
    );
    for (ty, prefix, label) in [
        ("logic", "r", "declaration"),
        ("wire", "d", "d declaration"),
    ] {
        let before = format!("{ty} [{}:0] {prefix}_{rid}_packed;", old - 1);
        let start = source
            .find(&before)
            .ok_or_else(|| format!("FAIL packed {label} {rid}"))?;
        source.replace_range(
            start..start + before.len(),
            &format!("{ty} [{}:0] {prefix}_{rid}_packed;", new as i64 - 1),
        );
    }
    for j in removed.iter().rev() {
        remove_one(
            source,
            format!(r"(?m)^assign d_{reg}_packed\[{j}\] = .*?;\n"),
            format!("FAIL remove d packed index {j}"),
        )?;
    }
    let reset = expression(format!(r"r_{reg}_packed\s*<=\s*({old}'d0;)"))?;
    let span = reset
        .captures(source)
        .and_then(|c| c.get(1))
        .ok_or_else(|| format!("FAIL packed reset {rid}"))?
        .range();
    source.replace_range(span, &format!("{new}'d0;"));
    if let Some((j, _)) = uses.iter().find(|(_, re)| re.is_match(source)) {
        return Err(format!("FAIL removed packed index remains {rid}[{j}]"));
    }
    let kept = &stored[..new];
    writeln!(
        details,
        "{rid}: {stored:?} -> {kept:?} replacements={{{}}}",
        labels.join(", ")
    )
    .unwrap();
    Ok(Some((
        removed.len(),
        json!({"register":rid,"removed_semantic_bits":replacements.keys().collect::<Vec<_>>(),"old_stored_bits":stored,"new_stored_bits":kept,"replacements":replacements}),
    )))
}

pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = Apply::parse_from(argv);
    let (mut source, ir, analysis) = a.inputs()?;
    let mut report = format!(
        "BIO2RTL OBSERVATION-LOCAL PACKED-BIT SPECIALIZED SV\n{}\n",
        "=".repeat(96)
    );
    let mut groups: Map<&str, Vec<&Value>> = Map::new();
    for row in items(&analysis["results"]) {
        if row["classification"] == "PASS_OBSERVATION_LOCAL_BIT_ELIMINATION" {
            groups.entry(name(&row["register"])?).or_default().push(row);
        }
    }
    if analysis["n_a"] == true || groups.is_empty() {
        let meta = identity(&source, VERSION, &mut report);
        return a.finish(&source, &meta, report);
    }
    let widths = array(&ir["architectural_registers"])?
        .iter()
        .map(|r| Ok((name(&r["id"])?, int(&r["width"])?)))
        .collect::<Result<Map<_, _>>>()?;
    let store = &ir["storage_optimization"];
    let plans = array(&store["register_storage"])?
        .iter()
        .map(|r| Ok((name(&r["register"])?, r)))
        .collect::<Result<Map<_, _>>>()?;
    let bound = store
        .get("preoptimization_storage_upper_bound_bits")
        .map(int)
        .transpose()?;
    let plan = storage_comment(&source, bound).ok_or("FAIL storage comment missing")?;
    let mut saved = 0;
    let mut applied = Vec::new();
    let mut details = String::new();
    for (r, rows) in groups {
        let spec = plans
            .get(r)
            .ok_or_else(|| format!("missing storage plan for {r}"))?;
        if let Some((n, row)) = apply_register(&mut source, r, spec, &rows, &widths, &mut details)?
        {
            saved += n as i64;
            applied.push(row);
        }
    }
    if applied.is_empty() {
        return Err("FAIL no proven packed-bit specialization applied".into());
    }
    let after = plan.current - saved;
    let span = storage_comment(&source, Some(plan.original))
        .ok_or("FAIL storage comment missing")?
        .span;
    source.replace_range(span,&format!("// Physical storage plan: {} -> {after} bits via proof-backed observation-local packed-bit specialization.",plan.original));
    writeln!(report, "storage: {} -> {after} bits", plan.current).unwrap();
    report.push_str(&details);
    let meta = json!({"version":VERSION,"source_storage_bits":plan.current,"candidate_storage_bits":after,"source_sv_sha256":hash(&a.source_sv)?,"ir_sha256":hash(&a.ir)?,"analysis_sha256":hash(&a.analysis)?,"applied":applied});
    a.finish(&source, &meta, report)
}
