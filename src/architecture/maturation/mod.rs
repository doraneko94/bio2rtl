//! Refine the recovered storage into independently checked recurrence and projection certificates.
mod direct;
mod load_hold;
mod observation;
mod pipeline;
use crate::event_relation::write_json;
use crate::semantic_json::{int, items, name, names, truthy};
use clap::Parser;
pub(crate) use observation::mirrors;
pub(crate) use pipeline::generate;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::OnceCell,
    collections::BTreeMap as Map,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;
#[derive(Clone)]
enum ProofError {
    Inapplicable(String),
    File(String),
}
impl From<String> for ProofError {
    fn from(message: String) -> Self {
        Self::Inapplicable(message)
    }
}
impl From<&str> for ProofError {
    fn from(message: &str) -> Self {
        Self::Inapplicable(message.into())
    }
}
impl From<ProofError> for String {
    fn from(e: ProofError) -> Self {
        match e {
            ProofError::Inapplicable(message) | ProofError::File(message) => message,
        }
    }
}
type Proof<T> = std::result::Result<T, ProofError>;
fn input_error(path: &Path, err: std::io::Error) -> ProofError {
    let message = crate::file_hash::input_error(path, &err);
    if err.kind() == std::io::ErrorKind::NotFound {
        ProofError::Inapplicable(message)
    } else {
        ProofError::File(message)
    }
}

fn parse(path: &Path, bytes: &[u8]) -> Proof<Value> {
    serde_json::from_slice(bytes)
        .map_err(|e| ProofError::Inapplicable(format!("{}: {e}", path.display())))
}

// The proofs share immutable semantic inputs. Generated certificates are read after their producer writes them.
struct Document {
    path: PathBuf,
    data: OnceCell<Proof<(Value, String)>>,
}
impl Document {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            data: OnceCell::new(),
        }
    }
    fn contents(&self) -> Proof<&(Value, String)> {
        self.data
            .get_or_init(|| {
                let bytes = fs::read(&self.path).map_err(|e| input_error(&self.path, e))?;
                Ok((
                    parse(&self.path, &bytes)?,
                    format!("{:x}", Sha256::digest(&bytes)),
                ))
            })
            .as_ref()
            .map_err(Clone::clone)
    }
    fn value(&self) -> Proof<&Value> {
        Ok(&self.contents()?.0)
    }
    fn hash(&self) -> Proof<&str> {
        Ok(&self.contents()?.1)
    }
    fn into_parts(self) -> Proof<(Value, String)> {
        self.contents()?;
        self.data.into_inner().expect("document was loaded")
    }
}
struct Files<'a> {
    build: &'a Path,
    phase: Document,
    architecture: Document,
    quotient: Document,
    legal: Document,
}
impl<'a> Files<'a> {
    fn new(build: &'a Path) -> Self {
        Self {
            build,
            phase: Document::new(build.join("semantic/phase40.ir.json")),
            architecture: Document::new(build.join("architecture_ir_v16_stage3_seedless.json")),
            quotient: Document::new(build.join("semantic/behavioral_quotient.json")),
            legal: Document::new(build.join("semantic/legal_product.json")),
        }
    }
    fn read(&self, path: &str) -> Proof<Value> {
        let path = self.build.join(path);
        let file = fs::File::open(&path).map_err(|e| input_error(&path, e))?;
        serde_json::from_reader(std::io::BufReader::new(file)).map_err(|e| {
            let message = format!("{}: {e}", path.display());
            if e.is_io() {
                ProofError::File(message)
            } else {
                ProofError::Inapplicable(message)
            }
        })
    }
    fn cert(&self, name: &str) -> Proof<Value> {
        self.read(&format!("generated_certificates/{name}.json"))
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Certificate {
    DirectStateRecurrence,
    ObservationSourceProjection,
    LoadHoldSemanticRecurrence,
}

pub(crate) fn discover(build: &Path, kind: Certificate) -> Result<Value> {
    let files = Files::new(build);
    match kind {
        Certificate::DirectStateRecurrence => direct::discover(&files),
        Certificate::ObservationSourceProjection => Ok(observation::discover(&files)?),
        Certificate::LoadHoldSemanticRecurrence => Ok(load_hold::discover(&files)?),
    }
}
#[derive(Parser)]
struct Args {
    #[arg(long)]
    build: PathBuf,
    #[arg(long)]
    output_dir: Option<PathBuf>,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let f = Files::new(&a.build);
    let out = a
        .output_dir
        .unwrap_or_else(|| a.build.join("generated_certificates"));
    let direct = direct::discover(&f)?;
    write_json(&out.join("direct_state_recurrence.json"), &direct)?;
    let obs = optional(observation::VERSION, observation::discover(&f))?;
    write_json(&out.join("observation_source_projection.json"), &obs)?;
    Ok(format!(
        "direct_state_recurrence={}\nobservation_source_projection={}\n",
        name(&direct["status"])?,
        name(&obs["status"])?
    ))
}
fn optional(version: &str, result: Proof<Value>) -> Result<Value> {
    match result {
        Ok(cert) => Ok(cert),
        Err(ProofError::Inapplicable(reason)) => {
            Ok(json!({"version":version,"status":"N_A","reason":reason}))
        }
        Err(ProofError::File(message)) => Err(message),
    }
}
pub(crate) fn prove_load_hold(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let f = Files::new(&a.build);
    let out = a
        .output_dir
        .unwrap_or_else(|| a.build.join("generated_certificates"));
    let result = optional(load_hold::VERSION, load_hold::discover(&f))?;
    write_json(&out.join("load_hold_semantic_recurrence.json"), &result)?;
    Ok(format!(
        "load_hold_semantic_recurrence={}\n",
        name(&result["status"])?
    ))
}
