//! Emit the shared code register, its OR encoder and the exact SOP decoders.
use super::*;
use crate::truth_minimize::{STAR, primes};
use regex::Regex;
use std::{fmt::Write, fs, sync::LazyLock};
#[derive(Parser)]
struct Apply {
    #[arg(long)]
    source_sv: PathBuf,
    #[arg(long)]
    storage_ir: PathBuf,
    #[arg(long)]
    analysis: PathBuf,
    #[arg(long,value_parser=["max_savings","best_efficiency"])]
    recommendation: String,
    #[arg(long)]
    output_sv: PathBuf,
    #[arg(long)]
    metadata: PathBuf,
    #[arg(long)]
    report: PathBuf,
}

fn decoder(bits: usize, ones: &Set<usize>, used: &Set<usize>) -> Result<String> {
    if ones.is_empty() {
        return Ok("1'b0".into());
    }
    let limit = 1usize
        .checked_shl(bits.try_into().map_err(|_| "invalid code width")?)
        .ok_or("invalid code width")?;
    let allowed = (0..limit)
        .filter(|v| ones.contains(v) || !used.contains(v))
        .map(|v| (0..bits).rev().map(|b| ((v >> b) & 1) as u8).collect())
        .collect();
    let mut cubes: Vec<_> = primes(allowed)
        .into_iter()
        .map(|cube| {
            let cover = ones
                .iter()
                .copied()
                .filter(|v| {
                    cube.iter()
                        .enumerate()
                        .all(|(i, &k)| k == STAR || ((v >> (bits - i - 1)) & 1) == usize::from(k))
                })
                .collect::<Set<_>>();
            let order: Vec<_> = cube
                .iter()
                .map(|&k| if k == STAR { -1 } else { k as i8 })
                .collect();
            (order, cover)
        })
        .filter(|(_, c)| !c.is_empty())
        .collect();
    cubes.sort();
    for size in 1..=cubes.len() {
        let mut best = None;
        combinations::<()>(cubes.len(), size, |ids| {
            let cover: Set<_> = ids
                .iter()
                .flat_map(|&i| cubes[i].1.iter().copied())
                .collect();
            if cover == *ones {
                let cost = ids
                    .iter()
                    .map(|&i| cubes[i].0.iter().filter(|&&k| k >= 0).count())
                    .sum::<usize>();
                if best.as_ref().is_none_or(|(prev, _)| cost < *prev) {
                    best = Some((cost, ids.to_vec()))
                }
            }
            None
        });
        if let Some((_, ids)) = best {
            return Ok(ids
                .iter()
                .map(|&index| {
                    let terms: Vec<_> = cubes[index]
                        .0
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| **v >= 0)
                        .map(|(i, k)| {
                            format!("{}r_corr[{}]", if *k == 0 { "~" } else { "" }, bits - i - 1)
                        })
                        .collect();
                    if terms.is_empty() {
                        "(1'b1)".into()
                    } else {
                        format!("({})", terms.join(" & "))
                    }
                })
                .collect::<Vec<_>>()
                .join(" | "));
        }
    }
    Err("no SOP".into())
}

fn replace(text: &mut String, old: &str, new: &str) -> Result<()> {
    let i = text
        .find(old)
        .ok_or_else(|| format!("missing Verilog text: {old}"))?;
    text.replace_range(i..i + old.len(), new);
    Ok(())
}

fn generate(
    mut sv: String,
    ir: &Value,
    analysis: &Value,
    recommendation: &str,
) -> Result<(String, Value, String)> {
    let storage = &ir["storage_optimization"];
    let old = storage
        .get("natural_storage_bits")
        .map(int)
        .transpose()?
        .unwrap_or(0);
    let mut text = format!(
        "BIO2RTL CORRELATED STATE-GROUP ENCODED CANDIDATE\n{}\n",
        "=".repeat(96)
    );
    let mut meta = json!({"version":"correlated-state-group-encoding-v1","recommendation":recommendation,"source_storage_bits":old,"proof_model":analysis["proof_model"]});
    if analysis["n_a"] == true || crate::semantic_json::items(&analysis["candidates"]).is_empty() {
        meta["n_a"] = true.into();
        meta["registers"] = json!([]);
        meta["candidate_storage_bits"] = old.into();
        meta["reason"] = analysis
            .get("n_a_reason")
            .cloned()
            .unwrap_or_else(|| "no candidate".into());
        writeln!(text,"OPTIONAL RESULT          : N/A\nstorage                 : {old} -> {old} bits\nidentity transform       : PASS\nRESULT: CANDIDATE GENERATED").unwrap();
        return Ok((sv, meta, text));
    }
    let c = &analysis["recommendations"][recommendation];
    let regs = names(&c["registers"])?;
    let bits = usize::try_from(int(&c["code_bits"])?).map_err(|_| "invalid code width")?;
    let top = bits.checked_sub(1).ok_or("empty code")?;
    let mut rows = Map::new();
    for r in array(&c["rows"])? {
        let pattern = ints(&r["pattern"])?;
        if pattern.len() != regs.len() {
            return Err("wrong encoded pattern width".into());
        }
        rows.insert(
            pattern,
            usize::try_from(int(&r["code"])?).map_err(|_| "invalid group code")?,
        );
    }
    let used = rows.values().copied().collect();
    let plans = array(&storage["register_storage"])?
        .iter()
        .map(|p| Ok((name(&p["register"])?, p)))
        .collect::<Result<Map<_, _>>>()?;
    let arch = array(&ir["architectural_registers"])?
        .iter()
        .map(|p| Ok((name(&p["id"])?, int(&p["width"])?)))
        .collect::<Result<Map<_, _>>>()?;
    let startup = array(&ir["startup"]["register_values"])?
        .iter()
        .map(|p| Ok((name(&p["register"])?, int(&p["value"][1])?)))
        .collect::<Result<Map<_, _>>>()?;
    let tag = "logic active_run;";
    replace(
        &mut sv,
        tag,
        &format!(
            "{tag}\n// Proof-backed correlated state-group encoding ({recommendation}).\nlogic [{top}:0] r_corr;\nwire [{top}:0] d_corr;"
        ),
    )?;
    let mut suffix = Map::new();
    let mut decoded = Map::new();
    let mut reset = Vec::new();
    for (i, r) in regs.iter().enumerate() {
        let p = plans.get(r.as_str()).ok_or("missing register plan")?;
        let width = *arch
            .get(r.as_str())
            .ok_or("missing architectural register")?;
        let initial = *startup.get(r.as_str()).ok_or("missing initial value")?;
        if width < 1 || int(&p["storage_bits"])? != 1 {
            return Err(format!("FAIL unsupported group member {r}"));
        }
        let ones = rows
            .iter()
            .filter(|(pat, _)| pat[i] != 0)
            .map(|(_, v)| *v)
            .collect();
        let expr = decoder(bits, &ones, &used)?;
        let suffix_r = match name(&p["storage_kind"])? {
            "DIRECT" if width == 1 => "",
            "NARROW_ZERO_EXTEND" => "_store",
            _ => return Err(format!("FAIL unsupported group member {r}")),
        };
        let decl = format!("logic [0:0] r_{r}{suffix_r};");
        let alias = if suffix_r.is_empty() {
            String::new()
        } else {
            format!(
                "\nwire [{}:0] r_{r} = {{{}'d0, r_{r}_store}};",
                width - 1,
                width - 1
            )
        };
        replace(
            &mut sv,
            &format!("{decl}{alias}"),
            &format!("wire [0:0] r_{r}{suffix_r} = {expr};{alias}"),
        )?;
        replace(
            &mut sv,
            &format!("        r_{r}{suffix_r} <= 1'd{};", initial & 1),
            "",
        )?;
        replace(
            &mut sv,
            &format!("            r_{r}{suffix_r} <= d_{r}{suffix_r};"),
            "",
        )?;
        decoded.insert(r, expr);
        suffix.insert(r.as_str(), suffix_r);
        reset.push(initial);
    }
    let mut encoder =
        String::from("// Correlated-group next-code encoder over proof-valid next patterns.\n");
    for (i, feat) in array(&c["features"])?.iter().enumerate() {
        let mut terms = Vec::new();
        for r in names(&feat["registers"])? {
            terms.push(format!(
                "d_{r}{}[0]",
                suffix.get(r.as_str()).ok_or("unknown encoder register")?
            ))
        }
        writeln!(
            encoder,
            "assign d_corr[{}] = {};",
            top.checked_sub(i).ok_or("too many encoder features")?,
            terms.join(" | ")
        )
        .unwrap();
    }
    let marker = "assign gpio_out = r_G_DATA;";
    replace(&mut sv, marker, &format!("{encoder}\n{marker}"))?;
    let reset_code = rows
        .get(&reset)
        .ok_or("FAIL reset group pattern outside proof domain")?;
    let anchor = "        active_run <= 1'b0;\n";
    replace(
        &mut sv,
        anchor,
        &format!("{anchor}        r_corr <= {bits}'d{reset_code};\n"),
    )?;
    let anchor = "        end else begin\n";
    let idx = sv.rfind(anchor).ok_or("FAIL update anchor absent")? + anchor.len();
    sv.insert_str(idx, "            r_corr <= d_corr;\n");
    let new = old - int(&c["saved_bits"])?;
    // The reference input contract is expressed in the IR's original storage
    // width. Carry that width through the generated Verilog provenance line.
    static PLAN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"// Physical storage plan: (\d+) -> \d+ bits[^\n]*").unwrap());
    let declared = storage
        .get("preoptimization_storage_upper_bound_bits")
        .map(int)
        .transpose()?;
    let captures = PLAN
        .captures_iter(&sv)
        .find(|c| declared.is_none_or(|n| c[1].parse::<i64>() == Ok(n)))
        .ok_or("FAIL physical storage comment missing")?;
    let original = captures[1].parse::<i64>().map_err(|e| e.to_string())?;
    let m = captures.get(0).unwrap();
    sv.replace_range(m.range(),&format!("// Physical storage plan: {original} -> {new} bits via proof-backed correlated-group encoding."));
    for field in ["registers", "code_bits", "rows", "features"] {
        meta[field] = c[field].clone()
    }
    meta["candidate_storage_bits"] = new.into();
    meta["reset_pattern"] = json!(reset);
    meta["reset_code"] = json!(reset_code);
    meta["decoder_expressions"] = json!(decoded);
    writeln!(text,"recommendation          : {recommendation}\nregisters               : {}\nstorage                 : {old} -> {new} bits\ngroup storage           : {} -> {bits} bits\nproof patterns          : {}\nencoder features        : {}\ndecoder:",regs.join(","),regs.len(),rows.len(),repr(&c["features"])).unwrap();
    for r in &regs {
        writeln!(text, "  {r} = {}", decoded[r]).unwrap()
    }
    text.push_str("\nNo binary-specific transition fixture is used; the group and code are derived from the proof-backed joint-control domain.\nRESULT: CANDIDATE GENERATED\n");
    Ok((sv, meta, text))
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Apply::parse_from(args);
    let sv = fs::read_to_string(&a.source_sv)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (sv, meta, text) = generate(
        sv,
        &read_json(&a.storage_ir)?,
        &read_json(&a.analysis)?,
        &a.recommendation,
    )?;
    write_text(&a.output_sv, &sv)?;
    write_json(&a.metadata, &meta)?;
    write_text(&a.report, &text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoder_exploits_only_unused_codes_and_chooses_the_first_minimum_cover() {
        let used = Set::from([0, 1, 2]);
        assert_eq!(
            decoder(2, &Set::from([1, 2]), &used).unwrap(),
            "(r_corr[0]) | (r_corr[1])"
        );
        assert_eq!(decoder(2, &Set::new(), &used).unwrap(), "1'b0");
        assert_eq!(decoder(2, &used, &used).unwrap(), "(1'b1)");
    }
}
