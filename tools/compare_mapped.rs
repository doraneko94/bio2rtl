//! Compare verified builds with the fixed same-input, same-technology Python measurements.
mod model_helper_parity;
#[path = "lowering_parity/rv32_shift.rs"]
mod rv32_shift;
mod storage_pass_parity;
mod structural_mutations;
use clap::Parser;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Counts = BTreeMap<String, usize>;

#[derive(Deserialize)]
struct Size {
    count: usize,
    area_um2: f64,
    by_type: Counts,
}

#[derive(Deserialize)]
struct Reference {
    input_sha256: String,
    config_sha256: String,
    mapped_core: Size,
    fullchip_standard_cells: Size,
    support_instances: Counts,
}
#[derive(Deserialize)]
struct Baseline {
    examples: BTreeMap<String, Reference>,
    area_library_sha256: String,
    source_build_archive_sha256: String,
    support_cell_area_supplement: BTreeMap<String, Area>,
}
#[derive(Deserialize)]
struct Area {
    area_um2: f64,
}
#[derive(Deserialize)]
struct Library {
    cell_area_um2: BTreeMap<String, f64>,
}

fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_slice(&fs::read(path)?).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn check_hash(path: &Path, expected: &str) -> Result<()> {
    if bio2rtl::file_hash::sha256(path)? != expected {
        return Err(format!("baseline SHA-256 mismatch: {}", path.display()).into());
    }
    Ok(())
}

struct PythonOutputs(PathBuf);

impl PythonOutputs {
    fn extract(archive: &Path, expected_hash: &str) -> Result<Self> {
        check_hash(archive, expected_hash)?;
        let tmp = Command::new("mktemp")
            .args(["-d", "-t", "bio2rtl-parity.XXXXXXXX"])
            .output()?;
        if !tmp.status.success() {
            return Err("could not create temporary baseline directory".into());
        }
        let temp = Self(PathBuf::from(String::from_utf8(tmp.stdout)?.trim_end()));
        let status = Command::new("tar")
            .arg("-xJf")
            .arg(archive)
            .arg("-C")
            .arg(&temp.0)
            .args(["build/release_regression", "build/example_signal_traces"])
            .status()?;
        if !status.success() {
            return Err("could not extract frozen Python circuit outputs".into());
        }
        Ok(temp)
    }

    fn root(&self) -> PathBuf {
        self.0.join("build/release_regression")
    }
}

impl Drop for PythonOutputs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn exported_files(build: &Path, name: &str) -> Result<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::from([
        format!("{name}.structural.v").into(),
        "physical_dhir_v18_stage7.json".into(),
        "physical_support_inferred.json".into(),
        "io_report.json".into(),
        "GLOBAL_SEMANTIC_MAP_PROOF.json".into(),
        "SELECTED_PHYSICAL_MAP_PROOF.json".into(),
    ]);
    let mut dirs = vec![PathBuf::from("xschem"), PathBuf::from("spice")];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(build.join(&dir))? {
            let entry = entry?;
            let path = dir.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                dirs.push(path);
            } else if path != Path::new("xschem/BIO2RTL_CLI_MANIFEST.json") {
                files.insert(path);
            }
        }
    }
    Ok(files)
}

fn compare_file(expected: &Path, actual: &Path) -> Result<()> {
    if fs::read(expected)? != fs::read(actual)? {
        return Err(format!(
            "output differs from the Python baseline: {}",
            actual.display()
        )
        .into());
    }
    Ok(())
}

#[derive(Deserialize)]
struct StageOutputs {
    seq: usize,
    stage: String,
    fingerprint: String,
    outputs: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct StageManifest {
    stages: Vec<StageOutputs>,
}

impl StageOutputs {
    fn directory(&self, root: &Path) -> Result<PathBuf> {
        let key = self
            .fingerprint
            .get(..20)
            .ok_or("incomplete stage fingerprint")?;
        Ok(root
            .join("semantic_frontend_work/stages")
            .join(format!("{:02}_{}", self.seq, self.stage))
            .join(key))
    }
}

fn compare_predicates(reference: &Path, build: &Path) -> Result<(usize, u64)> {
    use bio2rtl::boolean::{Expr, proof::equivalence};
    let file = "generated_certificates/semantic_predicate_projection.json";
    let expected: Value = load(&reference.join(file))?;
    let mut actual: Value = load(&build.join(file))?;
    let reference_rows = expected["projected"]
        .as_array()
        .ok_or("missing reference predicates")?;
    let rows = actual["projected"]
        .as_array_mut()
        .ok_or("missing projected predicates")?;
    if rows.len() != reference_rows.len() {
        return Err("projected predicate counts differ".into());
    }
    let mut checks = 0;
    for (a, b) in rows.iter_mut().zip(reference_rows) {
        if a["physical_expression"] != b["physical_expression"] {
            let x = Expr::parse(&a["physical_expression"])?;
            let y = Expr::parse(&b["physical_expression"])?;
            let report = equivalence(&x, &y, 20)?;
            if report["equivalent"] != true {
                return Err(format!(
                    "{} predicate {} differs from Python: {}",
                    build.display(),
                    a["predicate_id"],
                    report["counterexample"]
                )
                .into());
            }
            checks += report["checks"]
                .as_u64()
                .ok_or("missing truth table count")?;
            a["physical_expression"] = b["physical_expression"].clone();
        }
    }
    if actual != expected {
        return Err(format!("{} predicate evidence differs from Python", build.display()).into());
    }
    Ok((reference_rows.len(), checks))
}

fn compare_roles(reference: &Path, build: &Path) -> Result<()> {
    let certs = Path::new("generated_certificates");
    for name in [
        "direct_state_advance_role",
        "shift_clock_role",
        "event_latch_residual_clear_role",
        "shared_counter_increment_role",
    ] {
        let file = certs.join(format!("{name}.json"));
        compare_file(&reference.join(&file), &build.join(file))?;
    }
    let file = certs.join("control_branch_roles.json");
    let read = |dir: &Path| -> Result<Value> {
        let mut role: Value = load(&dir.join(&file))?;
        if let Some(anchor) = role["proof_anchor"].as_object_mut() {
            // compare_predicates proves equivalence on the full support of any alternative cover.
            // Bind each report to its actual local input before comparing every other field.
            let hash = anchor
                .remove("semantic_predicate_projection_sha256")
                .ok_or("missing projection hash")?;
            check_hash(
                &dir.join(certs).join("semantic_predicate_projection.json"),
                hash.as_str().ok_or("invalid projection hash")?,
            )?;
        }
        Ok(role)
    };
    if read(reference)? != read(build)? {
        return Err(format!(
            "{} control branch evidence differs from Python",
            build.display()
        )
        .into());
    }
    Ok(())
}

fn compare_component_contracts(reference: &Path, build: &Path) -> Result<usize> {
    let files = |root: &Path| -> Result<BTreeSet<PathBuf>> {
        let dir = Path::new("semantic_neutral_contracts");
        let mut paths = BTreeSet::new();
        for entry in fs::read_dir(root.join(dir))? {
            let path = dir.join(entry?.file_name());
            if path.extension().is_some_and(|ext| ext == "json") {
                paths.insert(path);
            }
        }
        Ok(paths)
    };
    let expected = files(reference)?;
    if expected != files(build)? {
        return Err(format!("{} component set differs from Python", build.display()).into());
    }
    for path in &expected {
        compare_file(&reference.join(path), &build.join(path))?;
    }
    for file in [
        "semantic_component_manifest.json",
        "neutral_component_graph.json",
        "stage9b_semantic_contract_report.json",
    ] {
        compare_file(&reference.join(file), &build.join(file))?;
    }
    Ok(expected.len())
}

fn compare_stages(reference: &Path, build: &Path) -> Result<(usize, usize)> {
    let manifest = "semantic_frontend_work/manifest.json";
    let expected: StageManifest = load(&reference.join(manifest))?;
    let actual: StageManifest = load(&build.join(manifest))?;
    if expected.stages.is_empty() || expected.stages.len() != actual.stages.len() {
        return Err(format!("different stage count in {}", build.display()).into());
    }
    let mut count = 0;
    let mut rv32_changes = 0;
    let shifts = rv32_shift::ShiftFixture::load()?;
    for (before, after) in expected.stages.iter().zip(actual.stages.iter()) {
        if before.seq != after.seq
            || before.stage != after.stage
            || before.outputs.keys().ne(after.outputs.keys())
        {
            return Err(format!(
                "different stage or outputs in {} at {}",
                build.display(),
                before.stage
            )
            .into());
        }
        let expected_dir = before.directory(reference)?;
        let actual_dir = after.directory(build)?;
        for file in before.outputs.keys() {
            let from = expected_dir.join(file);
            let to = actual_dir.join(file);
            if to.extension().is_some_and(|ext| ext == "sv") {
                let old = fs::read(&from)?;
                let new = fs::read(&to)?;
                if !shifts.matches(&new, &rv32_shift::hash(&old)) {
                    return Err(format!(
                        "unexpected intermediate RTL difference: {}",
                        to.display()
                    )
                    .into());
                }
                rv32_changes += usize::from(old != new);
            } else {
                compare_file(&from, &to)?;
            }
            count += 1;
        }
    }
    Ok((count, rv32_changes))
}

fn compare_outputs(
    reference: &Path,
    build: &Path,
    name: &str,
    binary: Option<&Path>,
) -> Result<()> {
    let expected = exported_files(reference, name)?;
    let actual = exported_files(build, name)?;
    if expected != actual {
        return Err(format!(
            "{name}: missing {:?}, extra {:?}",
            expected.difference(&actual),
            actual.difference(&expected)
        )
        .into());
    }
    for path in &expected {
        if path == Path::new("spice/prepare_local_models.py") {
            model_helper_parity::compare(reference, build, name, binary)?;
        } else if path == Path::new("xschem/xschemrc.bio2rtl") {
            let diff = Command::new("diff")
                .args(["-u", "--label", "Python", "--label", "Rust"])
                .arg(reference.join(path))
                .arg(build.join(path))
                .output()?;
            if diff.status.code() != Some(1)
                || diff.stdout != include_bytes!("../docs/baseline/xschemrc-pdk-paths.diff")
            {
                return Err(format!("{name}: unexpected change to Xschem PDK search paths").into());
            }
        } else {
            compare_file(&reference.join(path), &build.join(path))?;
        }
    }
    println!(
        "{name}: {} exported files byte-identical to Python; verified Xschem startup delta and model helper output in four PDK environments",
        expected.len() - 2
    );
    Ok(())
}

fn cells(schematic: &Path, library: &str) -> Result<Vec<String>> {
    let prefix = format!("C {{{library}/");
    let text = fs::read_to_string(schematic)?;
    Ok(text
        .lines()
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|s| {
            s.split_once(".sym}")
                .map(|(cell, _)| cell.to_owned())
                .ok_or_else(|| format!("invalid instance in {}", schematic.display()))
        })
        .collect::<std::result::Result<_, _>>()?)
}

fn check_size(
    name: &str,
    old: &Size,
    histogram: &Counts,
    areas: &BTreeMap<String, f64>,
) -> Result<()> {
    let count = histogram.values().sum::<usize>();
    let mut area = 0.0;
    for (cell, n) in histogram {
        area += areas
            .get(cell)
            .ok_or_else(|| format!("unmeasured cell {cell}"))?
            * *n as f64;
    }
    let dc = count as isize - old.count as isize;
    let da = ((area - old.area_um2) * 100.).round() / 100.;
    println!("{name}: {count} cells ({dc:+}), {area:.2} um^2 ({da:+.2})");
    if *histogram != old.by_type {
        println!("  baseline {:?}\n  current  {:?}", old.by_type, histogram);
    }
    if (dc > 0 && da >= 0.) || (da > 0. && dc >= 0) {
        return Err(format!("{name}: size increased without a compensating reduction").into());
    }
    Ok(())
}

#[derive(Parser)]
#[command(about = "Compare generated mapped circuits with the fixed Python build")]
struct Options {
    build_root: PathBuf,
    /// Check the official C-built listing digests and the original TR-1um limits.
    #[arg(long, conflicts_with_all=["timing_baseline","python_stages","python_outputs","python_all"])]
    executable_listings: bool,
    /// Check word-region datapaths using the same executable, contract and TR-1um areas.
    #[arg(long, conflicts_with_all=["timing_baseline","executable_listings","python_outputs","python_stages","python_all","signal_traces","storage_passes"])]
    word_baseline: Option<PathBuf>,
    /// Compare clocked cores, their verified firmware, and their output contracts.
    #[arg(long, conflicts_with_all=["python_outputs","python_stages","python_all","signal_traces","storage_passes"])]
    timing_baseline: Option<PathBuf>,
    #[arg(long, conflicts_with_all=["python_stages","python_all"])]
    python_outputs: bool,
    #[arg(long, conflicts_with = "python_all")]
    python_stages: bool,
    #[arg(long)]
    python_all: bool,
    #[arg(long, value_name = "DIR")]
    signal_traces: Option<PathBuf>,
    /// Replay positive optional storage transformations on the complete archived I²C relation.
    #[arg(long, value_name = "BIO2RTL")]
    storage_passes: Option<PathBuf>,
}
#[derive(Deserialize)]
struct TimedCase {
    #[serde(default)]
    sampled_loop: bool,
    mode: Option<String>,
    project: String,
    input_sha256: String,
    config_sha256: String,
    firmware_sha256: String,
    mapped_core: Size,
}

#[derive(Deserialize)]
struct TimedBaseline {
    area_library_sha256: String,
    cases: BTreeMap<String, TimedCase>,
}

fn compare_timed(build: &Path, baseline: &Path) -> Result<()> {
    let reference: TimedBaseline = load(baseline)?;
    let area = Path::new(env!("CARGO_MANIFEST_DIR")).join("technology/tr1um_cell_area.json");
    check_hash(&area, &reference.area_library_sha256)?;
    let library: Library = load(&area)?;
    if reference.cases.is_empty() {
        return Err("empty timing regression".into());
    }
    for (name, case) in reference.cases {
        let dir = build.join(&name);
        let manifest: Value = load(&dir.join("xschem/BIO2RTL_CLI_MANIFEST.json"))?;
        let (record, hash) = if case.sampled_loop {
            ("sampled_proof.json", "physical_verilog_sha256")
        } else {
            ("clocked_pad_proof.json", "verilog_sha256")
        };
        let proof: Value = load(&dir.join(record))?;
        if manifest["project"] != case.project
            || manifest["verified"] != true
            || manifest["input_dis_sha256"] != case.input_sha256
            || manifest["config_sha256"] != case.config_sha256
            || proof["status"] != "PASS"
            || proof["mode"] != case.mode.as_deref().unwrap_or("timing-equivalent")
            || proof["firmware_sha256"] != case.firmware_sha256
        {
            return Err(format!("{name}: different clocked input, contract or proof").into());
        }
        check_hash(&dir.join("bio_program.bin"), &case.firmware_sha256)?;
        check_hash(
            &dir.join(format!("{}.structural.v", case.project)),
            proof[hash].as_str().ok_or("missing proof hash")?,
        )?;
        let mut hist = Counts::new();
        for kind in cells(
            &dir.join("xschem")
                .join(format!("{}_core.sch", case.project)),
            "TR-1um_5_stdcell",
        )? {
            *hist.entry(kind).or_default() += 1;
        }
        if hist.is_empty() {
            return Err(format!("{name}: empty clocked schematic").into());
        }
        let mapper: Value = load(&dir.join("stage7_declarative_mapper_report.json"))?;
        if mapper["total_cells"].as_u64() != Some(hist.values().sum::<usize>() as u64) {
            return Err(format!("{name}: schematic and mapper counts differ").into());
        }
        check_size(&name, &case.mapped_core, &hist, &library.cell_area_um2)?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct WordCase {
    firmware_sha256: String,
    state_partitions: Vec<Vec<u8>>,
    regions: BTreeMap<String, Size>,
}
#[derive(Deserialize)]
struct WordBaseline {
    area_library_sha256: String,
    contract_sha256: String,
    registered_contract_sha256: String,
    cases: BTreeMap<String, WordCase>,
}
fn compare_words(build: &Path, file: &Path) -> Result<()> {
    let reference: WordBaseline = load(file)?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    check_hash(
        &repo.join("tests/wide/contract.v"),
        &reference.contract_sha256,
    )?;
    check_hash(
        &repo.join("tests/wide/registered.v"),
        &reference.registered_contract_sha256,
    )?;
    let area = repo.join("technology/tr1um_cell_area.json");
    check_hash(&area, &reference.area_library_sha256)?;
    let lib: Library = load(&area)?;
    if reference.cases.is_empty() {
        return Err("empty word baseline".into());
    }
    for (name, case) in reference.cases {
        let program = build.join(&name);
        check_hash(&program.join("program.bin"), &case.firmware_sha256)?;
        let listing = program.join("program.dis");
        if bio2rtl::disassembly::image_from_listing(&listing)?.bytes
            != fs::read(program.join("program.bin"))?
        {
            return Err(format!("{name}: listing differs from verified executable").into());
        }
        let official: Value = load(&program.join("result.json"))?;
        if official["firmware_sha256"] != case.firmware_sha256 || official["status"] != "PASS" {
            return Err(format!("{name}: finite BIO pin check missing or stale").into());
        }
        check_hash(
            &program.join("official.log"),
            official["pins_sha256"]
                .as_str()
                .ok_or("missing pin trace hash")?,
        )?;
        let step: Value = load(&program.join("step/updates.json"))?;
        if step["state_partitions"] != serde_json::to_value(&case.state_partitions)? {
            return Err(format!("{name}: state dependencies changed").into());
        }
        let proof: Value = load(&program.join("step/inductive/invariant.json"))?;
        if proof["status"] != "PASS" {
            return Err(format!("{name}: missing width induction").into());
        }
        for (region, baseline) in case.regions {
            let dir = program.join(&region);
            let registered = region == "step/inductive/registered";
            let phase = region.split('/').next().ok_or("empty region")?;
            let summary: Value = load(&program.join(phase).join("updates.json"))?;
            check_hash(
                &listing,
                summary["listing_sha256"]
                    .as_str()
                    .ok_or("missing listing hash")?,
            )?;
            let stats: Value = load(&dir.join("mapping.json"))?;
            let mapped: Value = load(&dir.join("mapped.json"))?;
            let digest = stats["mapped_sha256"]
                .as_str()
                .ok_or("missing netlist digest")?;
            check_hash(&dir.join("mapped.v"), digest)?;
            if registered || region == phase {
                let contract = if registered {
                    &reference.registered_contract_sha256
                } else {
                    &reference.contract_sha256
                };
                check_hash(&dir.join("contract.v"), contract)?;
                if fs::read_to_string(dir.join("contract-netlist.sha256"))?.trim() != digest {
                    return Err(format!(
                        "{name}/{region}: independent contract proof missing or stale"
                    )
                    .into());
                }
            }
            check_hash(
                &dir.join("mapped.json"),
                stats["mapped_json_sha256"]
                    .as_str()
                    .ok_or("missing structural inventory hash")?,
            )?;
            if stats["status"] != "PASS"
                || region == "step/inductive" && proof["reduced_netlist_sha256"] != digest
            {
                return Err(format!("{name}/{region}: mapped proof missing or stale").into());
            }
            let module = if registered {
                "bio_word_state"
            } else {
                "bio_word_updates"
            };
            let cells = mapped["modules"][module]["cells"]
                .as_object()
                .ok_or("missing live region cells")?;
            let mut histogram = Counts::new();
            for cell in cells.values() {
                *histogram
                    .entry(cell["type"].as_str().ok_or("missing cell type")?.to_owned())
                    .or_default() += 1;
            }
            check_size(
                &format!("{name}/{region}"),
                &baseline,
                &histogram,
                &lib.cell_area_um2,
            )?;
        }
    }
    Ok(())
}
fn main() -> Result<()> {
    let args = Options::parse();
    if let Some(file) = args.word_baseline.as_ref() {
        return compare_words(&args.build_root, file);
    }
    if let Some(baseline) = args.timing_baseline.as_ref() {
        return compare_timed(&args.build_root, baseline);
    }
    let dir = &args.build_root;
    let parity = args.python_outputs || args.python_all;
    let stages = args.python_stages || args.python_all;
    let signal_traces = args.signal_traces.as_deref();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let reference: Baseline = load(&root.join("docs/baseline/python-dfd4404.json"))?;
    let area_path = root.join("technology/tr1um_cell_area.json");
    check_hash(&area_path, &reference.area_library_sha256)?;
    let output_reference =
        (parity || stages || signal_traces.is_some() || args.storage_passes.is_some())
            .then(|| {
                PythonOutputs::extract(
                    &root.join("docs/baseline/python-dfd4404.tar.xz"),
                    &reference.source_build_archive_sha256,
                )
            })
            .transpose()?;
    let mut areas = load::<Library>(&area_path)?.cell_area_um2;
    areas.extend(
        reference
            .support_cell_area_supplement
            .into_iter()
            .map(|(t, a)| (t, a.area_um2)),
    );
    let executable: Value = if args.executable_listings {
        load(&root.join("docs/baseline/rust-stage1-final.json"))?
    } else {
        Value::Null
    };
    for (name, r) in reference.examples {
        let digest = if args.executable_listings {
            executable["acceptance"]["c_input_rebuild"]["inputs"][&name]["machine_listing_sha256"]
                .as_str()
                .ok_or("missing fixed C listing hash")?
        } else {
            &r.input_sha256
        };
        let path = Path::new(dir).join(&name);
        let xs = path.join("xschem");
        let manifest: Value = load(&xs.join("BIO2RTL_CLI_MANIFEST.json"))?;
        if manifest["input_dis_sha256"] != digest
            || manifest["config_sha256"] != r.config_sha256
            || manifest["project"] != name
            || manifest["verified"] != true
            || manifest["status"] != "PASS"
        {
            return Err(
                format!("{name}: build manifest differs in inputs or verification status").into(),
            );
        }
        for report in [
            "SELECTED_PHYSICAL_MAP_PROOF",
            "GLOBAL_SEMANTIC_MAP_PROOF",
            "generic_fullchip_ready_audit",
        ] {
            let proof: Value = load(&path.join(format!("{report}.json")))?;
            if proof["status"] != "PASS" {
                return Err(format!("{name}: {report} failed").into());
            }
        }
        let mut histogram = Counts::new();
        for cell in cells(&xs.join(format!("{name}_core.sch")), "TR-1um_5_stdcell")? {
            *histogram.entry(cell).or_default() += 1;
        }
        let mapper: Value = load(&path.join("stage7_declarative_mapper_report.json"))?;
        if mapper["total_cells"].as_u64() != Some(histogram.values().sum::<usize>() as u64) {
            return Err(format!("{name}: schematic and mapper counts differ").into());
        }
        if name == "set_after_3_rises" {
            check_counter_export(&path, &mapper)?;
        }
        check_size(&format!("{name} core"), &r.mapped_core, &histogram, &areas)?;
        let mut bindings = Counts::new();
        for module in cells(&xs.join(format!("{name}_fullchip.sch")), "support")? {
            *bindings.entry(module.clone()).or_default() += 1;
            for cell in cells(
                &xs.join("support").join(format!("{module}.sch")),
                "TR-1um_5_stdcell",
            )? {
                *histogram.entry(cell).or_default() += 1;
            }
        }
        if bindings != r.support_instances {
            return Err(format!("{name}: support scope changed").into());
        }
        check_size(
            &format!("{name} with support"),
            &r.fullchip_standard_cells,
            &histogram,
            &areas,
        )?;
        if let Some(reference) = &output_reference {
            let expected = reference.root().join(&name);
            if stages {
                let (count, changes) = compare_stages(&expected, &path)?;
                println!(
                    "{name}: {} intermediate files byte-identical to Python, {changes} with verified RV32 shift masks",
                    count - changes
                );
                let (predicates, checks) = compare_predicates(&expected, &path)?;
                compare_roles(&expected, &path)?;
                let contracts = compare_component_contracts(&expected, &path)?;
                println!(
                    "{name}: {contracts} component contracts, manifest, graph and generation report byte-identical to Python"
                );
                println!(
                    "{name}: {predicates} projected predicates match Python ({checks} truth-table rows checked for alternate expressions)"
                );
            }
            if parity {
                compare_outputs(&expected, &path, &name, args.storage_passes.as_deref())?;
            }
        }
    }
    if let (Some(bin), Some(reference)) = (&args.storage_passes, &output_reference) {
        storage_pass_parity::check(reference, bin, root)?;
    }
    if let (Some(traces), Some(reference)) = (signal_traces, &output_reference) {
        let expected = reference.0.join("build/example_signal_traces");
        for entry in fs::read_dir(expected)? {
            let entry = entry?;
            compare_file(&entry.path(), &traces.join(entry.file_name()))?;
        }
        println!("All four I2C cycle traces byte-identical to Python");
    }
    if let Some(reference) = output_reference.filter(|_| parity) {
        let signals = "example_signal_regression.json";
        compare_file(
            &reference.root().join(signals),
            &Path::new(dir).join(signals),
        )?;
        println!("Example signal regression results byte-identical to Python");
    }
    Ok(())
}

fn check_counter_export(path: &Path, mapper: &Value) -> Result<()> {
    let routed: Value = load(&path.join("routed_xschem_export_audit.json"))?;
    for (field, actual, expected) in [
        ("total_cells", &mapper["total_cells"], serde_json::json!(16)),
        (
            "dangling_comb_outputs",
            &mapper["selected_connectivity_audit"]["dangling_comb_outputs"],
            serde_json::json!([]),
        ),
        (
            "pruned_combinational_outputs",
            &mapper["semantic_liveness"]["pruned_combinational_outputs"],
            serde_json::json!(["evt_hevt001"]),
        ),
        (
            "noconn_count",
            &routed["noconn_count"],
            serde_json::json!(0),
        ),
    ] {
        if *actual != expected {
            return Err(format!(
                "{}: {field} expected {expected}, found {actual}",
                path.display()
            )
            .into());
        }
    }
    Ok(())
}
