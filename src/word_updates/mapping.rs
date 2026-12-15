//! Map the live exit words and check the emitted standard-cell network with a
//! combinational miter sharing arbitrary 32-bit inputs at the region boundary.
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, process::Command, time::Instant};
pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) fn yosys(exe: &Path, dir: &Path, name: &str, script: &str) -> Result<f64> {
    let f = fs::File::create(dir.join(format!("{name}.log")))?;
    fs::write(dir.join(format!("{name}.ys")), script)?;
    let start = Instant::now();
    if !Command::new(exe)
        .current_dir(dir)
        .args(["-Q", "-s", &format!("{name}.ys")])
        .stdout(f.try_clone()?)
        .stderr(f)
        .status()?
        .success()
    {
        return Err(format!(
            "failed {name}, see {}",
            dir.join(format!("{name}.log")).display()
        )
        .into());
    }
    Ok(start.elapsed().as_secs_f64())
}
pub(super) fn run(exe: &Path, dir: &Path) -> Result<()> {
    let exe = if exe.components().count() > 1 {
        exe.canonicalize()?
    } else {
        exe.to_owned()
    };
    let dir = dir.canonicalize()?;
    fs::write(dir.join("mapping.json"), "{\"status\":\"INCOMPLETE\"}\n")?;
    fs::write(dir.join("map.v"), include_str!("map.v"))?;
    fs::write(
        dir.join("cells.v"),
        include_str!("../../tools/bio_reference/tr1um_functional.sv"),
    )?;
    let map_time = yosys(
        &exe,
        &dir,
        "map",
        "read_verilog updates.v\nsynth -top bio_word_updates -noabc\nread_verilog -lib cells.v\ntechmap -map map.v\nclean\ncheck -assert\nwrite_json mapped.json\nwrite_verilog -noattr mapped.v\n",
    )?;
    let mapped: Value = serde_json::from_slice(&fs::read(dir.join("mapped.json"))?)?;
    let cells = mapped["modules"]["bio_word_updates"]["cells"]
        .as_object()
        .ok_or("mapped module missing")?;
    let (counts, area) = inventory(cells)?;
    let proof_time = yosys(
        &exe,
        &dir,
        "verify_mapped",
        "read_verilog cells.v mapped.v\nrename bio_word_updates implementation\nread_verilog updates.v\nmiter -equiv -flatten bio_word_updates implementation miter\nhierarchy -top miter\nproc\nopt\nsat -verify -prove trigger 0\n",
    )?;
    let r = json!({"status":"PASS","scope":"All 32 bits of each selected live exit register for arbitrary current entry-register values. Combinational datapath only. Storage, reset sequencing, external pins and official machine execution are separate obligations.",
        "mapped_sha256":crate::file_hash::sha256(&dir.join("mapped.v"))?,"mapped_json_sha256":crate::file_hash::sha256(&dir.join("mapped.json"))?,"updates_sha256":crate::file_hash::sha256(&dir.join("updates.v"))?,
        "tr1um_cells":cells.len(),"by_type":counts,"area_um2":area,"map_seconds":map_time,"mapped_sat_seconds":proof_time});
    fs::write(
        dir.join("mapping.json"),
        serde_json::to_string_pretty(&r)? + "\n",
    )?;
    Ok(())
}

pub(super) fn inventory(
    cells: &serde_json::Map<String, Value>,
) -> Result<(BTreeMap<String, usize>, f64)> {
    let library: Value =
        serde_json::from_str(include_str!("../../technology/tr1um_cell_area.json"))?;
    let mut counts = BTreeMap::<String, usize>::new();
    let mut area = 0.;
    for c in cells.values() {
        let kind = c["type"].as_str().ok_or("missing cell type")?;
        let a = library["cell_area_um2"][kind]
            .as_f64()
            .ok_or_else(|| format!("unmapped cell {kind}"))?;
        *counts.entry(kind.to_owned()).or_default() += 1;
        area += a;
    }
    Ok((counts, (area * 100.).round() / 100.))
}

pub(super) fn inductive(
    exe: &Path,
    dir: &Path,
    live: &[u8],
    bounds: &[super::invariant::Bits; 16],
) -> std::result::Result<(), String> {
    let proof = || -> Result<()> {
        fs::write(dir.join("invariant.json"), "{\"status\":\"INCOMPLETE\"}\n")?;
        run(exe, dir)?;
        let exe = if exe.components().count() > 1 {
            exe.canonicalize()?
        } else {
            exe.to_owned()
        };
        let seconds = yosys(
            &exe,
            dir,
            "prove_invariant",
            "read_verilog initial.v\nrename bio_word_updates initial_words\nread_verilog ../updates.v\nrename bio_word_updates gold_step\nread_verilog cells.v mapped.v\nrename bio_word_updates reduced_step\nread_verilog invariant.v\nhierarchy -check -top invariant\nproc\nflatten\nopt\ncheck -assert\nsat -verify -prove ok 1\n",
        )?;
        let bits = live
            .iter()
            .map(|&r| (format!("x{r}"), bounds[r as usize]))
            .collect::<BTreeMap<_, _>>();
        let report = json!({"status":"PASS","scope":"Initial transfer from arbitrary words, then any number of applications of this step with fresh arbitrary non-live inputs. Admissibility of these cutpoints on physical GPIO transactions is a separate obligation.","known_bits":bits,"sat_seconds":seconds,"reduced_netlist_sha256":crate::file_hash::sha256(&dir.join("mapped.v"))?});
        fs::write(
            dir.join("invariant.json"),
            serde_json::to_string_pretty(&report)? + "\n",
        )?;
        Ok(())
    };
    proof().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_inventory_requires_a_mapped_type_regardless_of_name_or_ports() {
        let cells = json!({"$scopeinfo": {"type": "INV_X1"}});
        let (counts, _) = inventory(cells.as_object().unwrap()).unwrap();
        assert_eq!(counts["INV_X1"], 1);

        for kind in ["$scopeinfo", "$scopeinfo_extra", "$mystery"] {
            let cells = json!({"sampled": {"type": kind, "connections": {}}});
            let error = inventory(cells.as_object().unwrap()).unwrap_err();
            assert_eq!(error.to_string(), format!("unmapped cell {kind}"));
        }
        let cells =
            json!({"$scopeinfo": {"type": "UNMAPPED_LOGIC", "connections": {"A": [2], "Y": [3]}}});
        let error = inventory(cells.as_object().unwrap()).unwrap_err();
        assert_eq!(error.to_string(), "unmapped cell UNMAPPED_LOGIC");
    }
}
