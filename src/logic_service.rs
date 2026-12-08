//! Line-oriented calls from semantic passes during the migration to the Rust library.
use crate::{cell_mapper, truth_minimize};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, Write};

#[derive(Deserialize)]
#[serde(tag = "op", content = "input", rename_all = "snake_case")]
enum Request {
    PassDescriptions(()),
    LegacyPassCommands {
        root: std::path::PathBuf,
        interpreter: String,
    },
    ClassifyFailure {
        patterns: Vec<String>,
        message: String,
    },
    RunPasses(crate::architecture::custom::Manager),
    ConfiguredDis {
        root: std::path::PathBuf,
        config: std::path::PathBuf,
        program: Option<String>,
    },
    IoName {
        source: String,
        name: String,
    },
    IoSupport {
        kind: String,
        requested: String,
        name: String,
        bit: i64,
    },
    CoreContext {
        semantic_dir: std::path::PathBuf,
    },
    CoreProof(crate::architecture::core::Query),
    FormatIrOp(Value),
    LegalSchema(crate::legal_product::Query),
    InspectPhysical(crate::physical::Query),
    Inventory(crate::architecture::inventory::comparison::Query),
    DiscoverRecurrence {
        build: std::path::PathBuf,
        kind: crate::architecture::maturation::Certificate,
    },
    MatureArchitecture {
        root: std::path::PathBuf,
        config: std::path::PathBuf,
    },
    ComponentGraph(crate::component_graph::Query),
    SelectRecipe(crate::recipe_keys::Query),
    GroupOperands {
        op: String,
        shapes: Vec<Option<(String, usize)>>,
    },
    ProjectState(crate::projection::Query),
    BooleanProof(crate::boolean::proof::Query),
    MappingProof(crate::mapping_proof::Query),
    DirectMap {
        root: std::path::PathBuf,
        config: std::path::PathBuf,
        dhir: std::path::PathBuf,
        module: String,
        output: std::path::PathBuf,
    },
    MapProject {
        #[serde(flatten)]
        project: crate::physical_mapping::Project,
        #[serde(flatten)]
        source: MappingSource,
    },
    MapPhysical(crate::physical_mapping::Job),
    CollectContracts {
        root: std::path::PathBuf,
        components_only: bool,
    },
    ExportCandidate(crate::physical_mapping::Export),
    GlobalCandidate(crate::physical_mapping::SharedJob),
    MergeContracts {
        root: std::path::PathBuf,
        contracts: Option<Vec<Value>>,
    },
    ConnectivityAudit(crate::physical_mapping::AuditJob),
    Minimize(truth_minimize::Table),
    Synthesize(cell_mapper::Logic),
    ManualPins(Option<Vec<String>>),
    CellArea {
        costs: Vec<serde_json::Number>,
        compensated: bool,
    },
    MapStep(cell_mapper::Step),
    MapContract(cell_mapper::Job),
}
#[derive(Deserialize)]
#[serde(untagged)]
enum MappingSource {
    File {
        architecture_path: std::path::PathBuf,
    },
    Inline {
        architecture: Value,
    },
}
#[derive(Serialize)]
#[serde(untagged)]
enum Response {
    Candidate(crate::physical_mapping::OrderedCandidate),
    Expression(Value),
    Network(cell_mapper::Network),
    MappedStep(cell_mapper::MappedStep),
    Cells(Vec<cell_mapper::Cell>),
}
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum Message {
    Result(Response),
    Error(String),
}
fn evaluate(line: &str) -> Result<Response, String> {
    match serde_json::from_str(line).map_err(|e| e.to_string())? {
        Request::PassDescriptions(()) => Ok(Response::Expression(
            crate::architecture::custom::descriptions(),
        )),
        Request::LegacyPassCommands { root, interpreter } => Ok(Response::Expression(
            crate::architecture::custom::legacy_commands(&root, &interpreter),
        )),
        Request::ClassifyFailure { patterns, message } => Ok(Response::Expression(Value::from(
            crate::architecture::failure_action(&patterns, &message),
        ))),
        Request::RunPasses(job) => crate::architecture::custom::run(job).map(Response::Expression),
        Request::ConfiguredDis {
            root,
            config,
            program,
        } => crate::project::configured_dis(&root, &config, program.as_deref())
            .map(|p| Response::Expression(serde_json::json!(p))),
        Request::IoName { source, name } => Ok(Response::Expression(serde_json::json!(
            crate::interface::input_name(&source, &name)
        ))),
        Request::IoSupport {
            kind,
            requested,
            name,
            bit,
        } => crate::interface::requested_support(&kind, &requested, &name, bit)
            .map(|s| Response::Expression(serde_json::json!(s))),
        Request::CoreContext { semantic_dir } => {
            crate::architecture::core::load_context(&semantic_dir).map(Response::Expression)
        }
        Request::CoreProof(query) => {
            crate::architecture::core::evaluate(query).map(Response::Expression)
        }
        Request::FormatIrOp(op) => {
            crate::lower::display(&op).map(|s| Response::Expression(Value::String(s)))
        }
        Request::LegalSchema(q) => crate::legal_product::inspect(q).map(Response::Expression),
        Request::InspectPhysical(q) => crate::physical::inspect(q).map(Response::Expression),
        Request::Inventory(query) => {
            crate::architecture::inventory::comparison::evaluate(query).map(Response::Expression)
        }
        Request::DiscoverRecurrence { build, kind } => {
            crate::architecture::maturation::discover(&build, kind).map(Response::Expression)
        }
        Request::MatureArchitecture { root, config } => {
            crate::architecture::maturation::generate(&root, &config).map(Response::Expression)
        }
        Request::ComponentGraph(query) => {
            crate::component_graph::evaluate(query).map(Response::Expression)
        }
        Request::DirectMap {
            root,
            config,
            dhir,
            module,
            output,
        } => {
            let arch = crate::xschem::read_json(&dhir)?;
            crate::physical_mapping::compile_named(&root, &config, &arch, &module, &output)
                .map(Response::Expression)
        }
        Request::MapProject { project, source } => {
            let architecture = match source {
                MappingSource::File { architecture_path } => {
                    crate::xschem::read_json(&architecture_path)
                        .map_err(|e| format!("architecture input: {e}"))?
                }
                MappingSource::Inline { architecture } => architecture,
            };
            crate::physical_mapping::compile(project, architecture).map(Response::Expression)
        }
        Request::MapPhysical(job) => crate::physical_mapping::finish(job).map(Response::Expression),
        Request::MergeContracts { root, contracts } => {
            crate::physical_mapping::merged_contracts(&root, contracts).map(Response::Expression)
        }
        Request::CollectContracts {
            root,
            components_only,
        } => crate::physical_mapping::documents(&root, components_only)
            .map(|contracts| Response::Expression(serde_json::json!(contracts))),
        Request::ExportCandidate(job) => {
            crate::physical_mapping::export_candidate(job).map(Response::Expression)
        }
        Request::GlobalCandidate(job) => {
            crate::physical_mapping::shared(job).map(Response::Candidate)
        }
        Request::ConnectivityAudit(job) => {
            crate::physical_mapping::audit(job).map(Response::Expression)
        }
        Request::MappingProof(query) => {
            crate::mapping_proof::evaluate(query).map(Response::Expression)
        }
        Request::BooleanProof(query) => {
            crate::boolean::proof::evaluate(query).map(Response::Expression)
        }
        Request::GroupOperands { op, shapes } => {
            crate::projection::group_operands(&op, shapes).map(Response::Expression)
        }
        Request::ProjectState(query) => {
            crate::projection::evaluate(query).map(Response::Expression)
        }
        Request::SelectRecipe(query) => {
            crate::recipe_keys::evaluate(query).map(Response::Expression)
        }
        Request::Minimize(table) => truth_minimize::minimize(table).map(Response::Expression),
        Request::CellArea { costs, compensated } => Ok(Response::Expression(
            cell_mapper::area::object_total(&costs, compensated),
        )),
        Request::MapStep(step) => cell_mapper::map_step(step).map(Response::MappedStep),
        Request::Synthesize(logic) => cell_mapper::synthesize(logic).map(Response::Network),
        Request::ManualPins(pins) => Ok(Response::Expression(cell_mapper::manual_pins(pins))),
        Request::MapContract(job) => cell_mapper::contract(job).map(Response::Cells),
    }
}

pub fn serve(input: impl BufRead, mut output: impl Write) -> Result<(), String> {
    for line in input.lines() {
        let response = match evaluate(&line.map_err(|e| e.to_string())?) {
            Ok(v) => Message::Result(v),
            Err(e) => Message::Error(e),
        };
        serde_json::to_writer(&mut output, &response).map_err(|e| e.to_string())?;
        writeln!(output)
            .and_then(|_| output.flush())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_request_accepts_either_json_field_order() {
        let input = r#"{"root":".","candidate":{"cells":[{"type":"INV","name":"inv","ports":{"Y":"y","A":"a"}}]},"graph":{"ports":[]},"filename":"candidate.json"}"#;
        for frame in [
            format!(r#"{{"op":"export_candidate","input":{input}}}"#),
            format!(r#"{{"input":{input},"op":"export_candidate"}}"#),
        ] {
            assert!(matches!(
                serde_json::from_str(&frame),
                Ok(Request::ExportCandidate(_))
            ));
        }
    }
}
