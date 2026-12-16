//! Board observations are evidence about one bench run. A reference artifact
//! narrows the context even when the operator did not identify the flashed bytes.
use super::*;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    firmware_sha256: String,
    config_sha256: String,
    rtl_sha256: String,
    bitstream_sha256: String,
    git_commit: String,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Verdict {
    Pass,
    Fail,
    NotTested,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Measurements {
    voltage_v: Option<f64>,
    input_hz: Option<f64>,
    output_hz: Option<f64>,
    division_ratio: Option<f64>,
    duty_percent: Option<f64>,
    instrument: Option<String>,
    waveform: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Checks {
    reset: Verdict,
    stop: Verdict,
    resume: Verdict,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    schema: String,
    project: String,
    board: String,
    reference_target: String,
    reference: Reference,
    observed_fpga_part: Option<String>,
    board_revision: Option<String>,
    flashed_bitstream: Option<String>,
    flashed_bitstream_sha256: Option<String>,
    flashed_git_commit: Option<String>,
    signal_source: Option<String>,
    measurements: Measurements,
    checks: Checks,
    result: Verdict,
    source: String,
}

fn verify_file(file: &Path, expected: &str, reported: &Value) -> Result<()> {
    if reported != expected || crate::file_hash::sha256(file)? != expected {
        return Err(format!(
            "Hardware observation identity mismatch for {}",
            file.display()
        )
        .into());
    }
    Ok(())
}
fn commit_id(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
impl Observation {
    fn validate(&self) -> Result<()> {
        for digest in [
            &self.reference.firmware_sha256,
            &self.reference.config_sha256,
            &self.reference.rtl_sha256,
            &self.reference.bitstream_sha256,
        ] {
            if digest.len() != 64
                || !digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("Expected a lowercase SHA-256 digest".into());
            }
        }
        let m = &self.measurements;
        if self.schema != "bio2rtl-hardware-v1"
            || self.source.trim().is_empty()
            || !commit_id(&self.reference.git_commit)
            || self
                .flashed_git_commit
                .as_deref()
                .is_some_and(|s| !commit_id(s))
        {
            return Err("Invalid hardware observation schema, source or commit".into());
        }
        let numbers = [
            m.voltage_v,
            m.input_hz,
            m.output_hz,
            m.division_ratio,
            m.duty_percent,
        ];
        if numbers.iter().flatten().any(|&v| !v.is_finite() || v < 0.0)
            || m.duty_percent.is_some_and(|v| v > 100.0)
        {
            return Err("Invalid physical measurement".into());
        }
        if self.result == Verdict::NotTested
            && (numbers.iter().any(Option::is_some)
                || m.waveform.is_some()
                || m.instrument.is_some()
                || self.flashed_bitstream.is_some()
                || self.flashed_bitstream_sha256.is_some()
                || self.flashed_git_commit.is_some()
                || [&self.checks.reset, &self.checks.stop, &self.checks.resume]
                    .iter()
                    .any(|v| **v != Verdict::NotTested))
        {
            return Err("NOT_TESTED observation contains observations from a test".into());
        }
        if self.result == Verdict::Pass
            && [&self.checks.reset, &self.checks.stop, &self.checks.resume]
                .contains(&&Verdict::Fail)
        {
            return Err("Functional PASS conflicts with a failed bench check".into());
        }
        if self
            .flashed_bitstream_sha256
            .as_ref()
            .is_some_and(|s| s != &self.reference.bitstream_sha256)
        {
            return Err("Flashed bitstream differs from the reference".into());
        }
        Ok(())
    }
}

pub(super) fn attach(r: &mut Value, directory: &Path, records: &[PathBuf]) -> Result<()> {
    if records.is_empty() {
        return Ok(());
    }
    let mut seen = BTreeSet::new();
    for path in records {
        let (raw, record_sha) = crate::file_hash::read_json_hashed(path)?;
        let obs: Observation = serde_json::from_value(raw)?;
        obs.validate()?;
        let kind = board::Board::from_str(&obs.board, false)?;
        let (id, target, ..) = kind.profile();
        if !seen.insert(id)
            || obs.reference_target != target
            || r["project"] != obs.project
            || obs
                .observed_fpga_part
                .as_ref()
                .is_some_and(|part| part != target)
            || r["config_sha256"] != obs.reference.config_sha256
        {
            return Err(
                "Observation conflicts with project, target, configuration or another observation"
                    .into(),
            );
        }
        verify_file(
            &directory.join("program.bin"),
            &obs.reference.firmware_sha256,
            &r["firmware_sha256"],
        )?;
        verify_file(
            &directory.join("core.sv"),
            &obs.reference.rtl_sha256,
            &r["portable_rtl"]["sha256"],
        )?;
        let boards = r["boards"].as_array_mut().ok_or("Missing boards")?;
        let b = boards
            .iter_mut()
            .find(|b| b["board"] == id && b["target"] == target)
            .ok_or("Hardware observation requires its board in the deployment")?;
        if b["bitstream"] != "PASS" || b["functional_rtl"]["sha256"] != obs.reference.rtl_sha256 {
            return Err("Missing or inconsistent board build".into());
        }
        verify_file(
            &directory.join(id).join("top.bit"),
            &obs.reference.bitstream_sha256,
            &b["bitstream_sha256"],
        )?;
        let fields = b.as_object_mut().ok_or("Invalid board report")?;
        fields.remove("hardware");
        fields.remove("hardware_observation");
        if obs.result == Verdict::NotTested {
            continue;
        }
        let identified = obs.flashed_bitstream_sha256.is_some();
        if identified {
            b["hardware"] = json!(obs.result);
        }
        let scope = if identified {
            "FLASHED_HASH_MATCH"
        } else {
            "REPORTED_FUNCTION_ONLY"
        };
        let mut record = json!(obs);
        if let Some(checks) = record["checks"].as_object_mut() {
            checks.retain(|_, v| v != "NOT_TESTED");
        }
        b["hardware_observation"] = json!({"scope":scope,"reference_bitstream_file":format!("{id}/top.bit"),"record_sha256":record_sha,"record":record});
    }
    // A historical deployment may contain unobserved boards alongside the
    // supplied records. Keep their digital build results and any real tests.
    for board in r["boards"].as_array_mut().ok_or("Missing boards")? {
        let fields = board.as_object_mut().ok_or("Invalid board report")?;
        if fields.get("hardware").is_some_and(|v| v == "NOT_TESTED") {
            fields.remove("hardware");
        }
        if fields
            .get("hardware_observation")
            .is_some_and(|v| v["record"]["result"] == "NOT_TESTED")
        {
            fields.remove("hardware_observation");
        }
    }
    let boards = list(&r["boards"])?;
    // Summarize only the supplied records, per board. Never turn an observation
    // on one board into a measurement or an approval on all targets.
    let summaries = Value::Object(
        boards
            .iter()
            .filter_map(|b| {
                let event = b.get("hardware_observation")?;
                let mut summary =
                    json!({"functional_result":event["record"]["result"],"scope":event["scope"]});
                if let Some(result) = b.get("hardware").filter(|v| *v != "NOT_TESTED") {
                    summary["exact_bitstream_result"] = result.clone();
                }
                Some((b["board"].as_str()?.into(), summary))
            })
            .collect(),
    );
    let aggregate = if boards
        .iter()
        .any(|b| b["hardware_observation"]["record"]["result"] == "FAIL")
    {
        "REPORTED_FAILURE"
    } else if boards.iter().any(|b| b["hardware"] == "PASS") {
        "PASS_ON_IDENTIFIED_BOARD"
    } else if boards
        .iter()
        .any(|b| b["hardware_observation"]["record"]["result"] == "PASS")
    {
        "REPORTED_FUNCTION_ONLY"
    } else {
        "NOT_TESTED"
    };
    let measured: Vec<_> = boards
        .iter()
        .filter_map(|b| {
            let m = b["hardware_observation"]["record"]["measurements"].as_object()?;
            let values: serde_json::Map<_, _> = m.iter()
                .filter(|(_, value)| value.is_number())
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect();
            if values.is_empty() {
                return None;
            }
            Some(json!({"board":b["board"], "record_sha256":b["hardware_observation"]["record_sha256"],
                "scope":b["hardware_observation"]["scope"], "values":values}))
        }).collect();
    r["specification"]["evidence_types"]["physical_measurement"] = if measured.is_empty() {
        Value::Null
    } else {
        json!(measured)
    };
    let fields = r.as_object_mut().ok_or("Invalid deployment")?;
    fields.remove("physical_board_test");
    fields.remove("physical_board_observations");
    if aggregate != "NOT_TESTED" {
        r["physical_board_test"] = json!(aggregate);
        r["physical_board_observations"] = summaries;
    }
    // Historical reports can be annotated without accepting their retired use-case hints.
    let values = r["product_requirements"]["value"]
        .as_object_mut()
        .ok_or("Missing product limits")?;
    values.remove("function");
    values.remove("properties");
    let product = serde_json::from_value(r["product_requirements"]["value"].clone())?;
    let pins = r["product_requirements"]["minimum_signal_pins_including_requested_reserve"]
        .as_u64()
        .ok_or("Missing product pin budget")? as usize;
    r["candidates"] = selection::select(
        &r["candidates"],
        &product,
        pins,
        list(&r["boards"])?,
        &json!({"firmware_sha256":r["firmware_sha256"],"config_sha256":r["config_sha256"],"portable_rtl_sha256":r["portable_rtl"]["sha256"]}),
        &r["specification"],
    )?;
    Ok(())
}

#[derive(Parser)]
#[command(
    name = "bio2rtl report-hardware",
    about = "Write updated JSON and HTML from an existing deployment and board observations"
)]
struct ReportArgs {
    deployment: PathBuf,
    #[arg(long, required = true)]
    record: Vec<PathBuf>,
    /// New destination for the two report files. The original deployment is read-only.
    #[arg(short, long)]
    out: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> std::result::Result<String, String> {
    update(ReportArgs::parse_from(args)).map_err(|e| e.to_string())
}
fn update(a: ReportArgs) -> Result<String> {
    let mut report = read(&a.deployment.join("report.json"))?;
    if report["schema"] != "bio2rtl-deployment-v2" {
        return Err("Unsupported deployment report".into());
    }
    attach(&mut report, &a.deployment, &a.record)?;
    let parent = a
        .out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = crate::build_cli::TempDir::new(parent)?;
    let destination = parent
        .canonicalize()?
        .join(a.out.file_name().ok_or("Expected output directory name")?);
    let _lock = crate::build_cli::locks(&[&destination])?;
    if destination.exists() {
        return Err("Report output must be a new directory".into());
    }
    report::html(&temp.path, &report)?;
    write_json(&temp.path.join("report.json"), &report)?;
    fs::rename(&temp.path, &destination)?;
    Ok(format!("{}\n", a.out.join("report.html").display()))
}
