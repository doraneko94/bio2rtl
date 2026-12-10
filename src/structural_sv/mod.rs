//! Generic behavioral SystemVerilog to TR-1um, with an independent structural audit.
pub(crate) mod bdd;
mod dag;
mod mapping;
pub(crate) mod resub;
pub(crate) use mapping::{Mapping, historical};
mod state;
mod syntax;
pub(crate) mod verify;
mod word;
use crate::{
    event_relation::{write_json, write_text},
    semantic_frontend::hash,
};
use clap::Parser;
use serde_json::json;
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;
fn label(r: &str, i: usize) -> String {
    format!("{r}[{i}]")
}
fn qbase(label: &str) -> String {
    let sanitized = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    format!("q_{sanitized}")
}
fn source_circuit(path: &Path) -> Result<(state::StateInfo, dag::Circuit)> {
    let source = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let source = syntax::clean(&source);
    let model = syntax::Model::read(&source)?;
    let state = state::StateInfo::read(&source, &model)?;
    let circuit = dag::Circuit::read(&model, &state)?;
    Ok((state, circuit))
}
#[derive(Parser)]
struct MapArgs {
    #[arg(long)]
    source: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    meta: PathBuf,
    #[arg(long)]
    report: PathBuf,
}
pub(crate) fn run(argv: &[OsString]) -> Result<String> {
    let a = MapArgs::parse_from(argv);
    let (state, circuit) = source_circuit(&a.source)?;
    let (sv, mut meta, details) = mapping::map(&circuit, &state)?;
    write_text(&a.output, &sv)?;
    meta["source"] = json!(a.source);
    meta["source_sha256"] = json!(hash(&a.source)?);
    meta["output"] = json!(a.output);
    meta["output_sha256"] = json!(hash(&a.output)?);
    let text = format!(
        "BIO2RTL GENERIC TR-1um STRUCTURAL MAP\n{}\nsource: {}\n{details}",
        "=".repeat(88),
        a.source.display()
    );
    write_json(&a.meta, &meta)?;
    write_text(&a.report, &text)?;
    Ok(text)
}
