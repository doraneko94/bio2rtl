//! Exhaustively split a segment on sampled input bits. Mask selection affects
//! runtime only: the checked cases cover every value of sampled and every cut.
use super::*;

pub(super) fn signals(sites: &BTreeMap<u32, Site>) -> Vec<u32> {
    let mut frequency = BTreeMap::<u32, usize>::new();
    for site in sites.values() {
        // An RV32 ANDI with a one-bit positive immediate proposes a split.
        // The register need not be a pad: an irrelevant split is still sound.
        let mask = ((site.word as i32) >> 20) as u32;
        if site.word & 0x707f == 0x7013 && mask.is_power_of_two() {
            *frequency.entry(mask).or_default() += 1;
        }
    }
    let mut ranked: Vec<_> = frequency.into_iter().collect();
    ranked.sort_by_key(|&(mask, uses)| (std::cmp::Reverse(uses), mask));
    ranked.into_iter().take(2).map(|(mask, _)| mask).collect()
}

pub(super) fn bypassed(start: u32, reads: &BTreeSet<u32>, edges: &Edges, cut: u32) -> bool {
    let mut visited = BTreeSet::new();
    let mut pending = vec![start];
    while let Some(pc) = pending.pop() {
        if pc == cut || !visited.insert(pc) {
            continue;
        }
        for next in &edges[&pc] {
            if reads.contains(next) {
                return true;
            }
            pending.push(*next);
        }
    }
    false
}

pub(super) fn prove(
    dir: &Path,
    solver: &Path,
    top: &str,
    bits: &[u32],
    width: usize,
) -> Result<()> {
    if bits.is_empty()
        || bits.len() > 2
        || (width == 0 && top != "word_contract")
        || bits.iter().any(|b| !b.is_power_of_two())
        || bits.iter().collect::<BTreeSet<_>>().len() != bits.len()
    {
        return Err("invalid segment partition".into());
    }
    // AIG rewriting of the complete combinational miter shares equivalent
    // cones across the instruction rules and the independent word transfer.
    // Keep every output obligation and every primary input in the miter.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let abc = ["berkeley-abc", "yosys-abc"]
        .into_iter()
        .find(|exe| std::env::split_paths(&path).any(|dir| dir.join(exe).is_file()));
    let normalize = abc.map_or_else(
        || "opt -full; techmap; opt -full".to_owned(),
        |exe| format!("opt -fast; techmap; opt_clean; abc -exe {exe} -g AND; opt_clean"),
    );
    let mask = bits.iter().fold(0, |a, b| a | b);
    for case in 0..1usize << bits.len() {
        let value = bits
            .iter()
            .enumerate()
            .filter(|(j, _)| case >> j & 1 != 0)
            .fold(0, |a, (_, b)| a | b);
        let stem = format!("{top}_case{case}");
        let (source, wrapper) = if top == "word_contract" {
            (
                "word_contract.v",
                format!(
                    "module sliced(input [639:0] raw,output ok); {top} original({{(raw[639:608] & ~32'h{mask:08x}) | 32'h{value:08x},raw[607:0]}},ok); endmodule\n"
                ),
            )
        } else {
            (
                "composed.v",
                format!(
                    "module sliced(input [575:0] initial_words,unrelated_words,input [31:0] sampled,input [{}:0] cuts,output ok); {top} original(initial_words,unrelated_words,(sampled & ~32'h{mask:08x}) | 32'h{value:08x},cuts,ok); endmodule\n",
                    width - 1
                ),
            )
        };
        fs::write(dir.join(format!("{stem}.v")), wrapper)?;
        let script = format!(
            "read_verilog {source} {stem}.v; hierarchy -check -top sliced; proc; flatten; {normalize}; check -assert; sat -timeout 40 -prove ok 1 -verify"
        );
        let log = fs::File::create(dir.join(format!("{stem}.log")))?;
        if !Command::new(solver)
            .current_dir(dir)
            .args(["-Q", "-p", &script])
            .stdout(log.try_clone()?)
            .stderr(log)
            .status()?
            .success()
        {
            return Err(format!(
                "unproved sampled input partition mask={mask:#x} value={value:#x}"
            )
            .into());
        }
    }
    fs::write(
        dir.join(format!("{top}_cases.json")),
        serde_json::to_vec_pretty(
            &json!({"status":"PASS","sampled_mask":mask,"cases":1usize<<bits.len(),"cut_bits":width,"aig_preprocessor":abc}),
        )?,
    )?;
    Ok(())
}
