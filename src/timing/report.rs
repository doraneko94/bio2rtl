//! Describe the evidence produced by this invocation before publishing its artifacts.
use crate::{physical::Circuit, project::Project};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

fn read<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

type Histogram = BTreeMap<String, usize>;

fn size(counts: &Histogram, areas: &Value) -> Result<Value, String> {
    let mut total = 0.;
    for (kind, &count) in counts {
        total += areas["cell_area_um2"][kind]
            .as_f64()
            .ok_or_else(|| format!("missing TR-1um area for {kind}"))?
            * count as f64;
    }
    Ok(
        json!({"count":counts.values().sum::<usize>(), "by_type":counts,"area_um2":(total*100.).round()/100.}),
    )
}

fn inventory(dir: &Path, cfg: &Project) -> Result<Value, String> {
    let circuit: Circuit = read(&dir.join("physical_dhir_v18_stage7.json"))?;
    let areas: Value = serde_json::from_str(include_str!("../../technology/tr1um_cell_area.json"))
        .map_err(|e| e.to_string())?;
    let mut counts = Histogram::new();
    for cell in circuit.cells {
        *counts.entry(cell.kind).or_default() += 1;
    }
    let core = size(&counts, &areas)?;
    let mut areas = areas;
    let support: BTreeMap<String, Value> = serde_json::from_str(include_str!(
        "../../technology/tr1um_support_cell_area.json"
    ))
    .map_err(|e| e.to_string())?;
    for (name, cell) in support {
        areas["cell_area_um2"][name] = cell["area_um2"].clone();
    }
    let mut fullchip = Value::Null;
    if cfg.physical_support {
        let audit: Value = read(&dir.join("generic_fullchip_export_audit.json"))?;
        for instance in audit["support_instances"]
            .as_array()
            .ok_or("missing support instances")?
        {
            let recipe = instance["recipe"]
                .as_str()
                .ok_or("missing support recipe")?;
            let file = audit["support_recipes"][recipe]["sch"]
                .as_str()
                .ok_or("missing support schematic")?;
            let path = dir.join("xschem/support").join(file);
            let sch = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            for rest in sch
                .lines()
                .filter_map(|l| l.trim_start().strip_prefix("C {TR-1um_5_stdcell/"))
            {
                let (kind, _) = rest.split_once(".sym}").ok_or("invalid schematic cell")?;
                *counts.entry(kind.to_owned()).or_default() += 1;
            }
        }
        fullchip = size(&counts, &areas)?;
    }
    Ok(json!({"library":areas["version"],"core":core,"including_support":fullchip}))
}

pub(crate) fn write_spec(
    dir: &Path,
    cfg: &Project,
    dis: &Path,
    compile: Value,
    verify: Option<Value>,
) -> Result<(), String> {
    if cfg.timing.quantum_sampled {
        let proof: Value = read(&dir.join("sampled_proof.json"))?;
        let io: Value = read(&dir.join("io_report.json"))?;
        let cells = inventory(dir, cfg)?;
        let hz = cfg
            .timing
            .bio_clock_hz
            .ok_or("missing clock frequency")?
            .get();
        let desc = "After initialized phase alignment, each rising reference edge advances two input synchronizer stages. Each integer Quantum samples the preceding second-stage value and publishes the preceding sample's output. The host enables snapped input and output on the same running core and leaves the divider unchanged.";
        let md = format!(
            "# {}\n\nClocked sampled circuit, {} Hz on `{}`, {} reference edges per sample. {}\n\n{}\n\n{}\n\nOfficial BIO instruction completion and sample-to-pad timing for arbitrary runs remain unproved. Silicon frequency and propagation delays are uncharacterized.\n\n{} TR-1um cells, {} µm². Cell inventory {}. Compile including SAT {} s, mapped proof {} s, compile peak RSS {} KiB.\n",
            cfg.name,
            hz,
            cfg.clock_source,
            proof["period_clocks"],
            desc,
            proof["scope"].as_str().unwrap_or_default(),
            proof["reset_interface"].as_str().unwrap_or_default(),
            cells["core"]["count"],
            cells["core"]["area_um2"],
            cells["core"]["by_type"],
            compile["elapsed_s"],
            proof["mapped_proof_seconds"],
            compile["peak_rss_kib"]
        );
        let doc = json!({"schema":"bio2rtl-circuit-spec-v1","project":cfg.name,"mode":cfg.mode,"disassembly_sha256":crate::file_hash::sha256(dis).map_err(|e|e.to_string())?,"clock":{"source":cfg.clock_source,"hz":hz,"reason":"Quantum input sampling and deferred output publication"},"timing_requirements":cfg.timing,"contract":desc,"io":io["io"],"mapping":proof,"standard_cells":cells,"official_bio":"NOT_PROVED","requirements_verified":false,"physical_timing":{"status":"NOT_CHARACTERIZED"},"resources":{"compile_including_proof":compile,"artifact_verification":verify}});
        fs::write(dir.join("circuit_specification.md"), md).map_err(|e| e.to_string())?;
        return fs::write(
            dir.join("circuit_specification.json"),
            serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string());
    }
    if cfg.mode != super::Mode::EventEquivalent {
        return timed_spec(dir, cfg, dis, compile, verify);
    }
    let selected: Value = read(&dir.join("SELECTED_PHYSICAL_MAP_PROOF.json"))?;
    let io: Value = read(&dir.join("io_report.json"))?;
    let cells = inventory(dir, cfg)?;
    let analysis: Value = read(&dir.join("instruction_timing_analysis.json"))?;
    let scope = selected["scope"].as_str().unwrap_or("The mapping proof compares the selected cells with the compiler's inferred transition and component contracts.");
    let guarantee = "No envelope for independent BIO pin equivalence has been established for this build. No input pulse width or event spacing is guaranteed.";
    let reset = selected["reset_interface"].as_str().unwrap_or("The generated core has a reset input. BIO startup, GPIO direction during initialization and host reset timing require an independent comparison.");
    let physical = "No physical limits established for maximum frequency, minimum pulse width, propagation delay, setup or hold.";
    let evidence = if verify.is_some() { "PASS" } else { "SKIPPED" };
    let peak = [
        compile["peak_rss_kib"].as_u64(),
        verify.as_ref().and_then(|v| v["peak_rss_kib"].as_u64()),
    ]
    .into_iter()
    .flatten()
    .max();
    let mut specification = json!({
        "schema":"bio2rtl-circuit-spec-v1","project":cfg.name,"mode":cfg.mode,
        "disassembly_sha256":crate::file_hash::sha256(dis).map_err(|e|e.to_string())?,
        "equivalence":{"definition":"Output event order and values, initialization, retained state and correspondence to input events under a declared input contract.",
            "mapping":{"status":selected["status"],"scope":scope}, "artifact_verification":evidence,
            "independent_bio":{"status":"NOT_PROVED","guaranteed_input_conditions":[],"scope":guarantee}},
        "timing_requirements":cfg.timing,"requirements_verified":false,
        "clocks":{"event_source":cfg.clock_source,"cpu_clock_input":false,"reason":"External GPIO events update the dedicated state."},
        "reset":reset,"host":"Host transactions and services have no independent equivalence proof in this build.",
        "io":io["io"],"physical_timing":{"status":"NOT_CHARACTERIZED","scope":physical},
        "standard_cells":cells,"resources":{"compile":compile,"artifact_verification":verify,
            "peak_stage_rss_kib":peak},
        "instruction_analysis":analysis
    });
    let mut md = format!(
        "# {}\n\nGeneration mode **{}**. External event source `{}`. No CPU clock input.\n\n## Equivalence\n\n{}\n\nMapping proof **{}**. {} Final artifact verification **{}**.\n\nIndependent BIO proof **NOT_PROVED**. {}\n\n{}\n\n{}\n\n## Interface and requested timing\n\n",
        cfg.name,
        cfg.mode.name(),
        cfg.clock_source,
        specification["equivalence"]["definition"].as_str().unwrap(),
        selected["status"]
            .as_str()
            .ok_or("missing mapping verdict")?,
        scope,
        evidence,
        guarantee,
        reset,
        specification["host"].as_str().unwrap()
    );
    if let Some(memory) = selected.get("instruction_memory") {
        specification["instruction_memory"] = memory.clone();
        writeln!(
            md,
            "{}\n",
            memory["startup"]
                .as_str()
                .ok_or("missing instruction memory scope")?
        )
        .unwrap();
        for entry in memory["unloaded_sequential_fetch_candidates"]
            .as_array()
            .ok_or("missing fetch candidates")?
        {
            writeln!(
                md,
                "Instruction at {:#x} can prefetch unloaded word {:#x}.\n",
                entry["instruction_pc"]
                    .as_u64()
                    .ok_or("missing instruction PC")?,
                entry["word_address"]
                    .as_u64()
                    .ok_or("missing fetch address")?
            )
            .unwrap();
        }
    }
    for row in io["io"].as_array().ok_or("missing IO report")? {
        writeln!(
            md,
            "- GPIO{} · {} · {}",
            row["bio_gpio"],
            row["name"].as_str().unwrap_or("?"),
            row["electrical_kind"].as_str().unwrap_or("?")
        )
        .unwrap();
    }
    writeln!(md,"\nUser requirements (ps unless indicated). Null means unspecified. Satisfaction has not been proved.\n\n```json\n{}\n```\n\n{}\n\n## TR-1um standard cells\n",serde_json::to_string_pretty(&cfg.timing).unwrap(),physical).unwrap();
    for (label, entry) in [
        ("Core", &cells["core"]),
        ("Including physical support", &cells["including_support"]),
    ] {
        if !entry.is_null() {
            writeln!(
                md,
                "- {label} · {} cells · {} µm² · {}",
                entry["count"], entry["area_um2"], entry["by_type"]
            )
            .unwrap();
        }
    }
    md.push_str("\n## Build measurements\n\n");
    for entry in [Some(&compile), verify.as_ref()].into_iter().flatten() {
        writeln!(
            md,
            "- {} · {:.3} s · peak RSS {} KiB",
            entry["stage"].as_str().unwrap(),
            entry["elapsed_s"].as_f64().unwrap(),
            entry["peak_rss_kib"]
        )
        .unwrap();
    }
    for (name, content) in [
        (
            "circuit_specification.json",
            serde_json::to_string_pretty(&specification).map_err(|e| e.to_string())?,
        ),
        ("circuit_specification.md", md),
    ] {
        fs::write(dir.join(name), content).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

fn timed_spec(
    dir: &Path,
    cfg: &Project,
    dis: &Path,
    compile: Value,
    verify: Option<Value>,
) -> Result<(), String> {
    let proof: Value = read(&dir.join("clocked_pad_proof.json"))?;
    let sizes = inventory(dir, cfg)?;
    let peak = compile["peak_rss_kib"]
        .as_u64()
        .max(verify.as_ref().and_then(|v| v["peak_rss_kib"].as_u64()));
    if cfg.timing.cycle_gpio.is_some() || cfg.timing.sample_filter.is_some() {
        let io: Value = read(&dir.join("io_report.json"))?;
        let reset = if cfg.timing.sample_filter.is_some() {
            "Active-high reset establishes the post-APB-start state. The host remains idle afterwards."
        } else {
            "The reset port initializes the dedicated circuit to cold power-on. The fixed host drives chip reset during boot. After boot the bio_reset port independently drives active-high chip reset before either clock edge."
        };
        let clock = if cfg.timing.sample_filter.is_some() {
            "The external reference clocks the input synchronizer and sets the interval between consecutive samples."
        } else {
            "The external reference clock determines GPIO sampling, clock-gated execution and registered pad updates in the source program."
        };
        let doc = json!({"schema":"bio2rtl-circuit-spec-v1","project":cfg.name,"mode":cfg.mode,
            "disassembly_sha256":crate::file_hash::sha256(dis).map_err(|e|e.to_string())?,
            "equivalence":proof,"reset":reset,"timing_requirements":cfg.timing,"io":io["io"],
            "clock":{"input":cfg.clock_source,"frequency_hz":cfg.timing.bio_clock_hz,"reason":clock},
            "instruction_analysis_file":"instruction_timing_analysis.json","standard_cells":sizes,
            "physical_timing":{"status":"NOT_CHARACTERIZED","scope":"No silicon fmax, setup, hold, propagation delay or minimum pulse width has been measured."},
            "resources":{"compile_including_proof":compile,"mapped_proof_seconds":proof["mapped_proof_seconds"],"artifact_verification":verify,"peak_stage_rss_kib":peak}});
        let mut md = format!(
            "# {}\n\n{} · projected GPIO model **PASS**.\n\n{}\n\nExcluded inputs and environments · {}\n\n{}\n\nExternal clock `{}` at {} Hz. {} Synchronizer bypass mask {}. Output timing tolerance 0 cycles.\n",
            cfg.name,
            cfg.mode.name(),
            format_args!(
                "{}\n\n{}",
                proof["scope"].as_str().unwrap(),
                proof["proof_basis"].as_str().unwrap()
            ),
            proof["excluded"].as_str().unwrap(),
            reset,
            cfg.clock_source,
            cfg.timing.bio_clock_hz.unwrap(),
            clock,
            proof["contract"]["gpio_sync_bypass_mask"]
        );
        if let Some(req) = &cfg.timing.sample_filter {
            writeln!(md,"\nGPIO sampling begins with Low drive on cycle {} (deadline {}). Each sample is {} cycles apart. {} consecutive equal samples change the output on the following boundary. Both GPIO synchronizer stages are included.",proof["synthesis"]["first_drive_cycle"],req.first_drive_by_cycles,proof["synthesis"]["sample_period_cycles"],req.consecutive_samples).unwrap();
        }
        for row in io["io"].as_array().ok_or("missing cycle IO")? {
            writeln!(
                md,
                "\n- GPIO{} · `{}` · {}",
                row["bio_gpio"],
                row["name"].as_str().unwrap(),
                row["electrical_kind"].as_str().unwrap()
            )
            .unwrap();
        }
        writeln!(md,"\nTR-1um core · {} cells · {} µm² · {}.\n\nCells and area by function · {}.\n\n{}\n\nCompilation including proof {} s. Mapped proof {} s. Artifact verification {} s. Peak stage RSS {} KiB.",sizes["core"]["count"],sizes["core"]["area_um2"],sizes["core"]["by_type"],proof["components"],doc["physical_timing"]["scope"].as_str().unwrap(),compile["elapsed_s"],proof["mapped_proof_seconds"],verify.as_ref().map(|v|v["elapsed_s"].to_string()).unwrap_or_else(||"skipped".into()),doc["resources"]["peak_stage_rss_kib"]).unwrap();
        fs::write(dir.join("circuit_specification.md"), md).map_err(|e| e.to_string())?;
        return fs::write(
            dir.join("circuit_specification.json"),
            serde_json::to_string_pretty(&doc).unwrap(),
        )
        .map_err(|e| e.to_string());
    }
    let doc = json!({"schema":"bio2rtl-circuit-spec-v1","project":cfg.name,"mode":cfg.mode,"disassembly_sha256":crate::file_hash::sha256(dis).map_err(|e|e.to_string())?,
        "equivalence":proof,"reset":"Active-high reset restores the post-APB-start state; all observations start on release from that state.",
        "timing_requirements":cfg.timing,"clock":{"input":cfg.clock_source,"frequency_hz":cfg.timing.bio_clock_hz,"reason":"Measure the specified high and low intervals of the autonomous PWM."},
        "gpio":{"pin":cfg.io[0].gpio,"data":cfg.io[0].name,"output_enable":format!("{}_oe",cfg.io[0].name)},
        "instruction_analysis_file":"instruction_timing_analysis.json","standard_cells":sizes,"physical_timing":{"status":"NOT_CHARACTERIZED"},"resources":{"compile_including_proof":compile,"mapped_proof_seconds":proof["mapped_proof_seconds"],"artifact_verification":verify,"peak_stage_rss_kib":peak}});
    let p = cfg
        .timing
        .autonomous_pwm
        .as_ref()
        .ok_or("missing PWM contract")?;
    let md = format!(
        "# {}\n\n{} · projected digital pad model **PASS**.\n\n{}\n\n{}\n\nGPIO{} data `{}`, drive enable `{}_oe`. The dedicated counter uses external `{}` at {} Hz. Reset establishes the post-start state. Drive begins on cycle {}, first High on cycle {}. PWM period {} cycles, High {} cycles; zero cycle width error.\n\nTR-1um core: {} cells, {} µm². Cell counts {}. Timing counter and output logic (count, µm²): {}. Silicon frequency, pulse width, propagation, setup and hold limits are uncharacterized.\n\nCompilation including proof {} s; mapped proof {} s; artifact verification {} s; peak stage RSS {} KiB.\n",
        cfg.name,
        cfg.mode.name(),
        format_args!(
            "{}\n\n{}",
            proof["scope"].as_str().unwrap(),
            proof["proof_basis"].as_str().unwrap()
        ),
        proof["excluded"].as_str().unwrap(),
        cfg.io[0].gpio,
        cfg.io[0].name,
        cfg.io[0].name,
        cfg.clock_source,
        cfg.timing.bio_clock_hz.unwrap(),
        proof["first_drive_cycle"],
        proof["first_high_cycle"],
        p.period_cycles,
        p.high_cycles,
        sizes["core"]["count"],
        sizes["core"]["area_um2"],
        sizes["core"]["by_type"],
        proof["components"],
        compile["elapsed_s"],
        proof["mapped_proof_seconds"],
        verify
            .as_ref()
            .map(|v| v["elapsed_s"].to_string())
            .unwrap_or_else(|| "skipped".into()),
        doc["resources"]["peak_stage_rss_kib"]
    );
    fs::write(dir.join("circuit_specification.md"), md).map_err(|e| e.to_string())?;
    fs::write(
        dir.join("circuit_specification.json"),
        serde_json::to_string_pretty(&doc).unwrap(),
    )
    .map_err(|e| e.to_string())
}
