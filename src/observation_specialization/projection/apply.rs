//! Rebuild a proved shift-history bank using running comparisons and its observed low bits.
use super::*;
use regex::Regex;
use std::fs;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    source: PathBuf,
    #[arg(long)]
    analysis: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    meta: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
const VERSION: &str = "generic-observation-storage-projected-sv-v1";
fn re(pattern: String) -> Result<Regex> {
    Regex::new(&pattern).map_err(|e| e.to_string())
}
fn replace(source: &mut String, pattern: &Regex, new: &str, label: &str) -> Result<()> {
    let span = pattern
        .find(source)
        .ok_or_else(|| format!("{label}: expected one replacement, got 0"))?
        .range();
    source.replace_range(span, new);
    Ok(())
}
fn decl_width(source: &str, net: &str) -> Result<Option<u64>> {
    let reg = re(format!(
        r"(?m)^\s*(?:logic|wire)\s*(?:\[(\d+)\s*:\s*(\d+)\])?\s+{}\s*(?:=|;)",
        regex::escape(net)
    ))?;
    let Some(m) = reg.captures(source) else {
        return Ok(None);
    };
    let num = |s: &str| s.parse::<u64>().map_err(|e| e.to_string());
    Ok(Some(if let Some(hi) = m.get(1) {
        num(hi.as_str())?
            .abs_diff(num(&m[2])?)
            .checked_add(1)
            .ok_or("invalid HDL width")?
    } else {
        1
    }))
}

fn project(s: &mut String, row: &Value, analysis_pass: bool) -> Result<Value> {
    let c = &row["candidate"];
    let rid = name(&c["register"])?;
    let w = u32::try_from(int(&c["width"])?).map_err(|_| "invalid proof width")?;
    let k = u32::try_from(int(&c["low_keep_width"])?).map_err(|_| "invalid suffix width")?;
    let consts = ints(&c["match_constants"])?;
    let pr = name(&row["progress_register"])?;
    let saved = int(&c["saved_bits"])?;
    let gpio = int(&c["input_gpio_bit"])?;
    if saved <= 0 || consts.is_empty() {
        return Err("FAIL non-saving/non-match candidate".into());
    }
    let reg = format!("r_{rid}");
    let d = format!("d_{rid}");
    let progress = format!("r_{pr}");
    if decl_width(s, &reg)? != Some(u64::from(w)) || w == 0 || k > w {
        return Err(format!("FAIL source {reg} width is not proof width {w}"));
    }
    if decl_width(s, &progress)?.is_none() {
        return Err(format!("FAIL source progress proxy {progress} absent"));
    }
    let er = regex::escape(&reg);
    let ed = regex::escape(&d);
    let selectors = re(format!(
        r"(?m)^assign\s+{ed}\[0\]\s*=\s*([^?;]+?)\s*\?\s*gpio_in\[{gpio}\]\s*:\s*\(([^?;]+?)\s*\?\s*1'b0\s*:\s*{er}\[0\]\s*\);"
    ))?;
    let m = selectors
        .captures(s)
        .ok_or("FAIL cannot infer SHIFT/CLEAR selectors from source recurrence")?;
    let shift = m[1].trim().to_owned();
    let clear = m[2].trim().to_owned();
    let rec = re(format!(
        r"(?m)^assign\s+{ed}\[(\d+)\]\s*=\s*{}\s*\?\s*{er}\[(\d+)\]\s*:\s*\({}\s*\?\s*1'b0\s*:\s*{er}\[(\d+)\]\s*\);",
        regex::escape(&shift),
        regex::escape(&clear)
    ))?;
    let verified = rec
        .captures_iter(s)
        .filter_map(|m| {
            let i = m[1].parse::<u32>().ok()?;
            (i.checked_sub(1) == m[2].parse().ok() && Some(i) == m[3].parse().ok()).then_some(i)
        })
        .collect::<Set<_>>();
    if let Some(i) = (1..w).find(|i| !verified.contains(i)) {
        return Err(format!("FAIL noncanonical recurrence at {d}[{i}]"));
    }
    let high = w - 1;
    let suffix = if k == 1 {
        "last".into()
    } else {
        format!("low{k}")
    };
    let low = format!("{reg}_{suffix}");
    let dlow = format!("{d}_{suffix}");
    let matches = consts
        .iter()
        .map(|n| format!("{reg}_match{n}"))
        .collect::<Vec<_>>();
    let vector = if k > 1 {
        format!("[{}:0] ", k - 1)
    } else {
        String::new()
    };
    let mut decls = vec![
        "// Generic observation-storage projection: shift history -> observed match/low-bit state."
            .into(),
    ];
    decls.extend(matches.iter().map(|m| format!("logic {m};")));
    if k > 0 {
        decls.push(format!("logic {vector}{low};"));
    }
    let proxy = if k == 0 {
        format!("{w}'d0")
    } else if k == w {
        low.clone()
    } else {
        format!("{{{}'d0, {low}}}", w - k)
    };
    decls.push("// Semantic proxy is exact only for retained low bits; constant-match consumers are redirected below.".into());
    decls.push(format!("wire [{high}:0] {reg} = {proxy};"));
    let old_decl = re(format!(r"(?m)^logic\s+\[{high}:0\]\s+{er}\s*;\s*$"))?;
    replace(s, &old_decl, &decls.join("\n"), "storage declaration")?;
    let mask = (num_bigint::BigUint::from(1u8) << w) - 1u8;
    let mut replaced = Vec::new();
    let mut block = Vec::new();
    let mut reset = Vec::new();
    let mut update = Vec::new();
    for (&n, mn) in consts.iter().zip(&matches) {
        let predicate = re(format!(
            r"(?m)^assign\s+([A-Za-z_$][\w$]*)\s*=\s*\(?\s*\({er}\s*&\s*\d+'d{mask}\)\s*==\s*\d+'d{n}\s*\)?\s*;\s*$"
        ))?;
        let m = predicate.captures(s).ok_or_else(|| {
            format!("FAIL cannot locate match consumer for {rid} mask={mask} const={n}")
        })?;
        let pname = m[1].to_owned();
        s.replace_range(
            m.get(0).unwrap().range(),
            &format!("assign {pname} = {mn};"),
        );
        replaced.push(json!({"constant":n,"consumer_signal":pname,"replacement":mn}));
        let ones = (0..w)
            .filter(|i| {
                n.checked_shr(w - 1 - i)
                    .unwrap_or(if n < 0 { -1 } else { 0 })
                    & 1
                    != 0
            })
            .collect::<Vec<_>>();
        let expected = if ones.is_empty() {
            "1'b0".into()
        } else if ones.len() == w as usize {
            "1'b1".into()
        } else {
            ones.iter()
                .map(|i| format!("({progress} == {i})"))
                .collect::<Vec<_>>()
                .join(" | ")
        };
        let stem = format!("obs_{}_match_{n}", rid.to_lowercase());
        block.extend([
            format!("wire {stem}_expected = {expected};"),
            format!("wire {stem}_ok = ~(gpio_in[{gpio}] ^ {stem}_expected);"),
            format!(
                "wire {d}_match_{n} = {shift} ? ({stem}_ok & (({progress} == 0) | {mn})) : {mn};"
            ),
        ]);
        reset.push(format!("        {mn} <= 1'b0;"));
        update.push(format!("            {mn} <= {d}_match_{n};"));
    }
    if k > 0 {
        let shifted = if k == 1 {
            format!("gpio_in[{gpio}]")
        } else {
            format!("{{{low}[{}:0], gpio_in[{gpio}]}}", k - 2)
        };
        let zero = if k == 1 {
            "1'b0".into()
        } else {
            format!("{k}'d0")
        };
        block.push(format!(
            "wire {vector}{dlow} = {shift} ? {shifted} : ({clear} ? {zero} : {low});"
        ));
        reset.push(format!("        {low} <= {zero};"));
        update.push(format!("            {low} <= {dlow};"));
    }
    let d_block = re(format!(
        r"(?m)^wire\s+\[{high}:0\]\s+{ed}\s*;\n(?:assign\s+{ed}\[\d+\]\s*=.*\n){{{w}}}"
    ))?;
    replace(s, &d_block, &(block.join("\n") + "\n"), "D block")?;
    replace(
        s,
        &re(format!(r"(?m)^\s*{er}\s*<=\s*{w}'d0\s*;\s*$"))?,
        &reset.join("\n"),
        "reset",
    )?;
    replace(
        s,
        &re(format!(r"(?m)^\s*{er}\s*<=\s*{ed}\s*;\s*$"))?,
        &update.join("\n"),
        "update",
    )?;
    let annotation = Regex::new(r"Physical storage plan:\s*(\d+)\s*->\s*(\d+)\s*bits").unwrap();
    let mut before = None;
    let mut after = None;
    if let Some(m) = annotation.captures(s) {
        let bits = m[2].parse::<i64>().map_err(|e| e.to_string())?;
        before = Some(bits);
        after = Some(bits - saved);
        let text = format!("Physical storage plan: {} -> {} bits", &m[1], bits - saved);
        s.replace_range(m.get(0).unwrap().range(), &text);
    }
    let checks = json!({"analysis_pass":analysis_pass,"saved_bits":saved>0,"old_physical_absent":!re(format!(r"(?m)^logic\s+\[{high}:0\]\s+{er}\s*;"))?.is_match(s),"old_d_absent":!re(format!(r"\b{ed}\s*\["))?.is_match(s),"match_state_present":matches.iter().all(|n|s.contains(&format!("logic {n};"))),"low_state_present":k==0 || s.contains(&low),"consumer_replacements":replaced.len()==consts.len()});
    let ok = checks.as_object().unwrap().values().all(|v| v == true);
    Ok(
        json!({"version":VERSION,"candidate":c,"progress_register":pr,"shift_selector":shift,"clear_selector":clear,"consumer_replacements":replaced,"source_storage_bits":before,"candidate_storage_bits":after,"checks":checks,"result":if ok{"PASS"}else{"FAIL"}}),
    )
}

pub(crate) fn run(argv: &[OsString]) -> Result<(String, u8)> {
    let a = Args::parse_from(argv);
    let analysis: Value = read_json(&a.analysis)?;
    let rows = items(&analysis["results"])
        .iter()
        .filter(|r| r["classification"] == "PASS_SHIFT_OBSERVATION_PROJECTION")
        .collect::<Vec<_>>();
    let mut source = fs::read_to_string(&a.source)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let old_len = source.len();
    let mut lines = vec![
        "BIO2RTL GENERIC OBSERVATION-STORAGE PROJECTED SV".into(),
        "=".repeat(96),
    ];
    let mut meta = match rows.as_slice() {
        [row] => project(&mut source, row, analysis["result"] == "PASS")?,
        _ if rows.is_empty() || analysis["n_a"] == true => {
            lines.extend([
                "OPTIONAL RESULT: N/A".into(),
                "identity transform: PASS".into(),
            ]);
            json!({"version":VERSION,"n_a":true,"result":"PASS","checks":{"identity_transform":true}})
        }
        _ => {
            return Err(format!(
                "FAIL expected exactly one qualifying candidate, got {}",
                rows.len()
            ));
        }
    };
    write_text(&a.output, &source)?;
    meta["output_sha256"] = json!(hash(&a.output)?);
    meta["source_sha256"] = json!(hash(&a.source)?);
    meta["analysis_sha256"] = json!(hash(&a.analysis)?);
    if let Some(c) = meta.get("candidate") {
        lines.extend([
            format!("register       : {}", name(&c["register"])?),
            format!(
                "projection     : {} -> {} bits (save {})",
                c["width"], c["projected_bits"], c["saved_bits"]
            ),
            format!("progress       : {}", name(&meta["progress_register"])?),
            format!("constants      : {}", repr(&c["match_constants"])),
            format!("observed bits  : {}", repr(&c["observed_bits"])),
            format!("source bytes   : {old_len}"),
            format!("output bytes   : {}", source.len()),
            format!("output sha256  : {}", name(&meta["output_sha256"])?),
        ]);
    }
    lines.push(format!("RESULT: {}", name(&meta["result"])?));
    let text = lines.join("\n") + "\n";
    write_json(&a.meta, &meta)?;
    write_text(&a.report, &text)?;
    Ok((text, if meta["result"] == "PASS" { 0 } else { 2 }))
}
