//! A state bank applies the entry/exit transfer once per logical transaction.
//! Exposing all selected words makes equality of the port words an inductive
//! relation, including when some of their bits have constant implementations.
use super::{
    invariant::Bits,
    mapping::{self, Result},
};
use serde_json::{Value, json};
use std::{fmt::Write, fs, path::Path};

fn bank(live: &[u8], bounds: Option<&[Bits; 16]>) -> String {
    let external = (1..16).map(|r| format!("input [31:0] x{r}"));
    let state = live.iter().map(|r| format!("output [31:0] state_x{r}"));
    let ports = external.chain(state).collect::<Vec<_>>().join(",\n");
    let mut v = format!("module bio_word_state(input commit, input initialize, {ports});\n");
    for &r in live {
        writeln!(v, "wire [31:0] first{r}, next{r};").unwrap();
    }
    // A source word read by the initialization block is an external seed.
    // Reads of a live word in the update block use the registered state.
    for (module, prefix) in [("init_words", "first"), ("step_words", "next")] {
        let inputs = (1..16).map(|r| {
            let state = if module == "step_words" && live.contains(&r) {
                "state_"
            } else {
                ""
            };
            format!(".x{r}({state}x{r})")
        });
        let outputs = live.iter().map(|r| format!(".next_x{r}({prefix}{r})"));
        writeln!(
            v,
            "{module} {module}_inst({});",
            inputs.chain(outputs).collect::<Vec<_>>().join(",")
        )
        .unwrap();
    }
    for &r in live {
        writeln!(v, "wire [31:0] d{r} = initialize ? first{r} : next{r};").unwrap();
        if let Some(bounds) = bounds {
            let b = bounds[r as usize];
            for bit in 0..32 {
                let mask = 1u32 << bit;
                if (b.possible ^ b.ones) & mask == 0 {
                    let k = (b.ones >> bit) & 1;
                    writeln!(v, "assign state_x{r}[{bit}] = 1'b{k};").unwrap();
                } else {
                    writeln!(v,"DFFR store_{r}_{bit}(.CK(commit), .RST(1'b0), .D(d{r}[{bit}]), .Q(state_x{r}[{bit}]), .QB());").unwrap();
                }
            }
        } else {
            writeln!(
                v,
                "reg [31:0] q{r};\nalways @(posedge commit) q{r} <= d{r};\nassign state_x{r}=q{r};"
            )
            .unwrap();
        }
    }
    v.push_str("endmodule\n");
    v
}

pub(super) fn run(exe: &Path, parent: &Path, live: &[u8], bounds: &[Bits; 16]) -> Result<()> {
    let exe = if exe.components().count() > 1 {
        exe.canonicalize()?
    } else {
        exe.to_owned()
    };
    let dir = parent.canonicalize()?.join("registered");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("implementation.v"), bank(live, Some(bounds)))?;
    fs::write(dir.join("reference.v"), bank(live, None))?;
    let init = "read_verilog ../initial.v\nrename bio_word_updates init_words\n";
    let rename = "rename bio_word_updates step_words\n";
    let map_script = format!(
        "read_verilog -lib ../cells.v\n{init}read_verilog ../updates.v\n{rename}read_verilog implementation.v\nsynth -top bio_word_state -flatten -noabc\ntechmap -map ../map.v\nclean\ncheck -assert\nwrite_json mapped.json\nwrite_verilog -noattr mapped.v\n"
    );
    let map_seconds = mapping::yosys(&exe, &dir, "map", &map_script)?;
    let map: Value = serde_json::from_slice(&fs::read(dir.join("mapped.json"))?)?;
    let top = &map["modules"]["bio_word_state"];
    let cells = top["cells"]
        .as_object()
        .ok_or("missing mapped state bank")?;
    let (counts, area) = mapping::inventory(cells)?;
    let commit = &top["ports"]["commit"]["bits"];
    if !commit.is_array()
        || cells
            .values()
            .filter(|c| c["type"] == "DFFR")
            .any(|c| c["connections"]["CK"] != *commit || c["connections"]["RST"] != json!(["0"]))
    {
        return Err("mapped state must use the transaction edge with no asynchronous reset".into());
    }
    // Deliberately read the unrestricted step for the reference. Equality is
    // assumed only on prior public words in the induction step. The first
    // initialization edge is checked with unrelated arbitrary prior storage.
    let sat = format!(
        "read_verilog ../cells.v mapped.v\nrename bio_word_state implementation\n{init}read_verilog ../../updates.v\n{rename}read_verilog reference.v\nproc\nmiter -equiv -flatten bio_word_state implementation equivalence\nhierarchy -top equivalence\nproc\nopt\ncheck -assert\nsat -seq 2 -set-at 1 in_initialize 1 -prove-skip 1 -prove trigger 0 -verify\nsat -seq 2 -set-at 1 trigger 0 -prove-skip 1 -prove trigger 0 -verify\n"
    );
    let proof_seconds = mapping::yosys(&exe, &dir, "induction", &sat)?;
    let report = json!({"status":"PASS","scope":"All live words after one initialization edge followed by arbitrarily many logical commit edges. Inputs including initialize are arbitrary on each subsequent edge. Obtaining commit edges and register inputs from the BIO GPIO protocol is a separate obligation.","module":"bio_word_state","clock":"commit (transaction edge)","initialization":"synchronous on commit when initialize=1","full_chip_bio_equivalence":"NOT_PROVED","state_registers":live,"storage_cells":counts.get("DFFR").copied().unwrap_or(0),"tr1um_cells":cells.len(),"area_um2":area,"by_type":counts,"map_seconds":map_seconds,"induction_sat_seconds":proof_seconds,"mapped_sha256":crate::file_hash::sha256(&dir.join("mapped.v"))?,"mapped_json_sha256":crate::file_hash::sha256(&dir.join("mapped.json"))?});
    fs::write(
        dir.join("mapping.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    Ok(())
}
