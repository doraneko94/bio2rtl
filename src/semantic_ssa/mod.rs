//! Resolve observable SSA values, keeping boundary PHIs as persistent semantic state.
mod builder;
mod console;
mod controls;
mod decisions;
mod event_classes;
// Public default of the historical standalone diagnostics. The analyses accept any region.
pub(crate) const DIAGNOSTIC_REGION: &str = "SAMPLE_BB006";
pub(crate) mod events;
mod executor;
mod guard_literals;
mod polling;
pub(crate) mod predicates;
mod roles;
pub(crate) mod systemverilog;
use crate::{
    integer::eval,
    lower::{IrBlock, OpKind},
};
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Number;
use serde_json::Value;
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    sync::LazyLock,
};
type Result<T> = std::result::Result<T, String>;
type Id = usize;
#[derive(Clone, Eq, PartialEq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
enum Node {
    Const {
        value: Number,
    },
    State {
        state_family: String,
    },
    SemanticState {
        semantic_state_name: String,
    },
    Livein {
        livein_name: String,
    },
    Gpio {
        gpio_block: usize,
        gpio_value: String,
    },
    Op {
        operation: OpKind,
        args: Vec<Id>,
    },
    Phi {
        phi_block: usize,
        phi_inputs: Vec<(i64, Id)>,
    },
}
#[derive(Serialize)]
struct Definition {
    name: String,
    block_id: usize,
    incoming: Vec<(i64, Id)>,
}
#[derive(Serialize)]
struct Condition {
    operation: &'static str,
    lhs: Id,
    rhs: Id,
}
#[derive(Default, Serialize)]
pub(crate) struct Model {
    #[serde(skip_serializing_if = "Option::is_none")]
    state_roles: Option<Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    controls: Option<controls::Predicates>,
    #[serde(skip_serializing_if = "Option::is_none")]
    executor: Option<Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    polling: Option<Report>,
    nodes: Vec<Node>,
    expressions: IndexMap<String, Id>,
    branch_conditions: Map<usize, Condition>,
    gpio_arguments: Vec<(usize, usize, Id)>,
    semantic_state_definitions: IndexMap<String, Definition>,
    gpio_sample_blocks: Set<usize>,
    roots: Set<String>,
    liveins: Set<String>,
    phi_values: Set<String>,
    semantic_states: Set<String>,
}
#[derive(Serialize)]
pub(crate) struct Report {
    data: Value,
    text: String,
}
impl Report {
    pub(crate) fn from_parts(text: String, data: Value) -> Self {
        Self { text, data }
    }

    pub(crate) fn write(&self, path: &std::path::Path) -> Result<()> {
        Self::write_parts(&self.text, &self.data, path)
    }

    pub(crate) fn write_value(value: &Value, path: &std::path::Path) -> Result<()> {
        Self::write_parts(
            value["text"].as_str().ok_or("missing diagnostic text")?,
            value.get("data").ok_or("missing diagnostic data")?,
            path,
        )
    }

    fn write_parts(text: &str, data: &Value, path: &std::path::Path) -> Result<()> {
        use crate::event_relation::{ascii_json, write_text};
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(".json");
        let json = ascii_json(serde_json::to_string_pretty(data).map_err(|e| e.to_string())?);
        write_text(path, text)?;
        write_text(std::path::Path::new(&sidecar), &json)
    }
}

#[cfg(test)]
// Text and structured output from the fixed Python writers for focused cases outside the shipped corpus.
pub(crate) fn check_reference(
    report: Report,
    text_hash: &str,
    data_hash: &str,
) -> serde_json::Value {
    use sha2::{Digest, Sha256};
    let value = serde_json::to_value(report).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(value["text"].as_str().unwrap())),
        text_hash
    );
    assert_eq!(
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec_pretty(&value["data"]).unwrap())
        ),
        data_hash
    );
    value["data"].clone()
}

#[derive(Deserialize)]
pub(crate) struct Input {
    blocks: Vec<IrBlock>,
    state_nodes: Set<String>,
    sample_blocks: Set<usize>,
    branches: Map<usize, Option<String>>,
    extra_roots: Set<String>,
    collapse_state_versions: bool,
    #[serde(default)]
    state_roles: bool,
    control_widths: Option<Map<String, Option<Number>>>,
    polling: Option<polling::Input>,
    executor: Option<executor::Input>,
}
impl Input {
    pub(crate) fn collapsed(
        blocks: Vec<IrBlock>,
        branches: Map<usize, Option<String>>,
        sample_blocks: Set<usize>,
        widths: &Map<String, Number>,
        extra_roots: Set<String>,
        controls: bool,
    ) -> Self {
        Self {
            blocks,
            branches,
            sample_blocks,
            state_nodes: widths.keys().cloned().collect(),
            extra_roots,
            collapse_state_versions: true,
            state_roles: false,
            polling: None,
            executor: None,
            control_widths: controls.then(|| {
                widths
                    .iter()
                    .map(|(n, w)| (n.clone(), Some(w.clone())))
                    .collect()
            }),
        }
    }
    pub(crate) fn take_blocks(&mut self) -> Vec<IrBlock> {
        std::mem::take(&mut self.blocks)
    }
    pub(crate) fn blocks(&self) -> &[IrBlock] {
        &self.blocks
    }
}
mod transition_reports;
pub(crate) use transition_reports::{TransitionInputs, TransitionOutputs};
impl Model {
    pub(crate) fn family_predicates(&self, family: &str) -> Result<usize> {
        Ok(self
            .controls
            .as_ref()
            .ok_or("physical diagnostics require control dependencies")?
            .per_family_predicates
            .get(family)
            .map_or(0, Set::len))
    }
}
fn constant(v: &str) -> Option<Number> {
    eval(v)?.to_string().parse().ok()
}
pub(crate) fn branch(text: &str) -> Result<(&'static str, &str, &str)> {
    static BRANCH: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"^\s*(.+?)\s*==\s*(.+?)\s*$", "EQ"),
            (r"^\s*(.+?)\s*!=\s*(.+?)\s*$", "NE"),
            (r"^\s*(.+?)\s*<u\s*(.+?)\s*$", "ULT"),
            (r"^\s*(.+?)\s*>=u\s*(.+?)\s*$", "UGE"),
            (r"^\s*signed\((.+?)\)\s*>=\s*signed\((.+?)\)\s*$", "NOT_SLT"),
            (r"^\s*signed\((.+?)\)\s*<\s*signed\((.+?)\)\s*$", "SLT"),
        ]
        .into_iter()
        .map(|(p, k)| (Regex::new(p).unwrap(), k))
        .collect()
    });
    for (pattern, op) in BRANCH.iter() {
        if let Some(cap) = pattern.captures(text) {
            return Ok((
                op,
                cap.get(1).unwrap().as_str().trim(),
                cap.get(2).unwrap().as_str().trim(),
            ));
        }
    }
    Err(format!("unsupported semantic branch condition: {text}"))
}
pub(crate) fn build(input: &Input) -> Result<Model> {
    let mut builder = builder::Builder::new(input);
    let mut branches = Map::new();
    let mut gpio = Vec::new();
    let mut roots = Set::new();
    builder.gpio_reads()?;
    for (&block, text) in &input.branches {
        let (operation, lhs, rhs) = branch(
            text.as_deref()
                .ok_or_else(|| format!("BB{block}: BRANCH without condition"))?,
        )?;
        for text in [lhs, rhs] {
            if constant(text).is_none() {
                roots.insert(text.into());
            }
        }
        branches.insert(
            block,
            Condition {
                operation,
                lhs: builder.value(lhs)?,
                rhs: builder.value(rhs)?,
            },
        );
    }
    for b in &input.blocks {
        for (i, op) in b
            .ops
            .iter()
            .filter(|op| {
                matches!(
                    op.kind,
                    OpKind::GpioWrite
                        | OpKind::GpioSet
                        | OpKind::GpioClearN
                        | OpKind::GpioDirSet
                        | OpKind::GpioDirClear
                        | OpKind::GpioMask
                )
            })
            .enumerate()
        {
            let [arg] = op.args.as_slice() else {
                return Err(format!(
                    "BB{}: {} expected 1 argument",
                    b.id,
                    op.kind.name()
                ));
            };
            let arg = arg.trim();
            if constant(arg).is_none() {
                roots.insert(arg.into());
            }
            gpio.push((b.id, i, builder.value(arg)?));
        }
    }
    for v in &input.extra_roots {
        roots.insert(v.clone());
        builder.value(v)?;
    }
    builder.definitions()?;
    let mut model = builder.model;
    model.roots = roots;
    model.branch_conditions = branches;
    model.gpio_arguments = gpio;
    if let Some(widths) = &input.control_widths {
        model.controls = Some(controls::analyze(&model, widths)?)
    }
    if input.state_roles {
        model.state_roles = Some(roles::analyze(&model));
    }
    if let Some(request) = &input.polling {
        model.polling = Some(polling::analyze(&model, request)?);
    }
    if let Some(request) = &input.executor {
        let regions = &input
            .polling
            .as_ref()
            .ok_or("symbolic execution requires sampling regions")?
            .regions;
        let report = executor::run(
            &model,
            regions,
            &crate::edge_model::definition_writes(&input.blocks, &input.state_nodes, |n| {
                request.definitions.get(n).map(String::as_str)
            }),
            &input.state_nodes,
            request,
            model
                .polling
                .as_ref()
                .ok_or("symbolic execution requires polling diagnostics")?,
        )?;
        if let Some(path) = &request.output {
            report.write(path)?
        } else {
            model.executor = Some(report)
        }
    }
    Ok(model)
}
