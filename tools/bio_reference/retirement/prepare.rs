//! Expose exactly the consumers of the official comparator's output. Reconnecting
//! the original result at the cut restores every original fanout.
use super::*;
use std::fmt::Write;
pub(super) fn run(args: &[String]) -> Result<()> {
    let [uncut, split, image, listing, rom, extra @ ..] = args else {
        return Err(
            "expected uncut.json split.json executable.bin listing.dis rom.vh [load-image.bin [--uniform-readback]]"
                .into(),
        );
    };
    let mut ir: Value = serde_json::from_slice(&fs::read(uncut)?)?;
    let m = &mut ir["modules"]["picorv32"];
    let old = m["ports"]["alu_out_0"]["bits"][0]
        .as_u64()
        .ok_or("missing comparator")?;
    let new = m["netnames"]
        .as_object()
        .ok_or("missing net names")?
        .values()
        .flat_map(|p| {
            p["bits"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
        })
        .max()
        .ok_or("empty module")?
        + 1;
    let mut drivers = 0;
    let mut loads = 0;
    for c in m["cells"]
        .as_object_mut()
        .ok_or("missing cells")?
        .values_mut()
    {
        let directions = c["port_directions"].clone();
        for (p, bits) in c["connections"]
            .as_object_mut()
            .ok_or("missing connections")?
        {
            for b in bits.as_array_mut().ok_or("missing pin bits")? {
                if b.as_u64() == Some(old) {
                    match directions[p].as_str() {
                        Some("input") => {
                            *b = json!(new);
                            loads += 1
                        }
                        Some("output") => drivers += 1,
                        _ => return Err("invalid driver direction".into()),
                    }
                }
            }
        }
    }
    if loads == 0 || drivers != 1 {
        return Err("unresolved comparator fanout".into());
    }
    m["ports"]["alu_out_0_cut_i"] = json!({"direction":"input","bits":[new]});
    let bytes = fs::read(image)?;
    if bytes != bio2rtl::disassembly::image_from_listing(Path::new(listing))?.bytes {
        return Err("linked executable and analyzed machine words differ".into());
    }
    if bytes.is_empty() || bytes.len() > 4096 {
        return Err("invalid firmware extent".into());
    }
    let (extra, uniform_readback) = match extra {
        [bank, flag] if flag == "--uniform-readback" => (std::slice::from_ref(bank), true),
        other => (other, false),
    };
    let (bytes, default_word) = match extra {
        [] => (bytes, None),
        [bank] => {
            let bank = fs::read(bank)?;
            if bank.len() > 4096 || !bank.len().is_multiple_of(4) || !bank.starts_with(&bytes) {
                return Err(
                    "load image must preserve the executable and fit the word-addressed bank"
                        .into(),
                );
            }
            let last = u32::from_le_bytes(bank[bank.len() - 4..].try_into()?);
            (bank, Some(last))
        }
        _ => return Err("expected at most one load image".into()),
    };
    let mut v = String::new();
    if default_word.is_some() {
        writeln!(v, "`define VERIFIED_LOAD_WORDS 11'd{}", bytes.len() / 4)?;
    }
    if uniform_readback {
        let (words, _) = bytes.as_chunks::<4>();
        if bytes.len() != 4096 || words.iter().any(|word| word != &words[0]) {
            return Err("uniform readback requires 1,024 identical complete words".into());
        }
        v.push_str("`define UNIFORM_IMEM_READBACK\n");
    }
    v.push_str("function [31:0] instruction(input [31:0] addr,input [31:0] outside); begin case (addr[11:2])\n");
    for (i, w) in bytes.chunks(4).enumerate() {
        let mut padded = [0; 4];
        padded[..w.len()].copy_from_slice(w);
        if w.len() != 4 {
            return Err("this word-aligned proof requires complete instruction words".into());
        }
        let word = u32::from_le_bytes(padded);
        if Some(word) != default_word {
            writeln!(v, "10'd{i}: instruction=32'h{word:08x};")?;
        }
    }
    let default = match default_word {
        Some(w) if bytes.len() == 4096 => format!("32'h{w:08x}"),
        Some(w) => format!(
            "addr[11:2] < 10'd{} ? 32'h{w:08x} : outside",
            bytes.len() / 4
        ),
        None => "outside".into(),
    };
    writeln!(v, "default: instruction={default}; endcase end endfunction")?;
    fs::write(split, serde_json::to_vec(&ir)?)?;
    fs::write(rom, v)?;
    Ok(())
}
