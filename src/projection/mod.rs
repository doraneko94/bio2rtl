//! Project architectural values onto proof-backed storage and input nets.
mod banks;
mod bindings;
mod contracts;
mod direct;
pub(crate) use direct::generate as direct_circuit;
pub(crate) mod maturation;
mod natural;
mod observation;
mod pairs;
mod predicates;
mod roles;
use crate::{
    file_hash::sha256,
    project, recipe_keys,
    semantic_json::{int, items, name, truthy},
    xschem::read_json,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    cell::OnceCell,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, String>;
type Pair = (i64, String, String);

pub(crate) fn generate_contracts(root: &Path, config: &Path, plan: &Value) -> Result<Value> {
    Context::new(root, config).generate_contracts(plan)
}

struct Context<'a> {
    root: &'a Path,
    config: &'a Path,
    keys: OnceCell<Result<Value>>,
    project: OnceCell<Result<project::Project>>,
    phase_input: OnceCell<Result<(Value, String)>>,
    legal_input: OnceCell<Result<Value>>,
    quotient_input: OnceCell<Result<Value>>,
    guards: OnceCell<Result<roles::GuardIndex>>,
    // Only the Python object API distinguishes a synthesized tuple from a cached JSON list.
    increment_layout: Option<OnceCell<Value>>,
}
impl<'a> Context<'a> {
    fn new(root: &'a Path, config: &'a Path) -> Self {
        Self {
            root,
            config,
            keys: OnceCell::new(),
            project: OnceCell::new(),
            phase_input: OnceCell::new(),
            legal_input: OnceCell::new(),
            quotient_input: OnceCell::new(),
            guards: OnceCell::new(),
            increment_layout: None,
        }
    }
    fn read(&self, path: &str) -> Result<Value> {
        let file = self.root.join("build").join(path);
        let input =
            std::fs::File::open(&file).map_err(|err| crate::file_hash::input_error(&file, &err))?;
        serde_json::from_reader(std::io::BufReader::new(input))
            .map_err(|err| format!("{}: {err}", file.display()))
    }
    fn phase_input(&self) -> Result<&(Value, String)> {
        self.phase_input
            .get_or_init(|| {
                crate::file_hash::read_json_hashed(
                    &self.root.join("build/semantic/phase40.ir.json"),
                )
            })
            .as_ref()
            .map_err(Clone::clone)
    }
    fn phase(&self) -> Result<&Value> {
        Ok(&self.phase_input()?.0)
    }
    fn legal_product(&self) -> Result<&Value> {
        self.legal_input
            .get_or_init(|| self.read("semantic/legal_product.json"))
            .as_ref()
            .map_err(Clone::clone)
    }
    fn quotient(&self) -> Result<&Value> {
        self.quotient_input
            .get_or_init(|| self.read("semantic/behavioral_quotient.json"))
            .as_ref()
            .map_err(Clone::clone)
    }
    fn optional(&self, path: &str) -> Result<Value> {
        if self.root.join("build").join(path).exists() {
            self.read(path)
        } else {
            Ok(Value::Null)
        }
    }
    fn cert(&self, n: &str) -> Result<Value> {
        self.optional(&format!("generated_certificates/{n}.json"))
    }
    fn contract(&self, n: &str) -> Result<Value> {
        self.optional(&format!("semantic_neutral_contracts/{n}.json"))
    }
    fn project(&self) -> Result<&project::Project> {
        self.project
            .get_or_init(|| project::load(self.config).map(|(_, p)| p))
            .as_ref()
            .map_err(Clone::clone)
    }
    fn external(&self, bit: i64) -> Result<String> {
        let p = self.project()?;
        p.io.iter()
            .find(|io| i64::from(io.gpio) == bit)
            .map(|io| crate::interface::input_net(p, &io.name))
            .ok_or_else(|| format!("no TOML physical-support input binding for BIO GPIO bit {bit}"))
    }
    fn keys(&self) -> Result<&Value> {
        self.keys
            .get_or_init(|| {
                self.project()?;
                recipe_keys::selectors(self.root)
            })
            .as_ref()
            .map_err(Clone::clone)
    }
    // Only the encoding and bit names are consumed here. The separately proved gates do not
    // affect those fields and may themselves depend on this projection.
    fn binding(&self, component: &str, cache: &str) -> Result<Value> {
        self.cached_plan(
            &format!("neutral_{cache}_interface_binding_cache"),
            &[("component_selector", &self.keys()?[component])],
        )
    }
    fn bit_net(&self, source: &str, bit: i64) -> Result<String> {
        let c = self.contract("shift_observation_quotient")?;
        let plan = if truthy(&c) {
            c["neutral_interface_binding"].clone()
        } else {
            self.binding("shift_observation_quotient", "shift")
                .unwrap_or(Value::Null)
        };
        if !truthy(&plan) {
            return Err("shift quotient interface unavailable".into());
        }
        self.read("generated_certificates/shift_quotient.json")?;
        let phase = self.phase()?;
        for obs in items(&plan["observation_outputs"]) {
            let Some(p) = items(&phase["predicate_basis"])
                .iter()
                .rev()
                .find(|p| p["id"] == obs["predicate_id"])
            else {
                continue;
            };
            let e = &p["expression"];
            if items(e).len() == 3
                && e[0] == "EQ"
                && e[1] == json!(["BIT_VALUE", ["REG", source], bit])
                && e[2][0] == "CONST"
            {
                let invert = truthy(&obs["invert"]);
                if int(&e[2][1])? == i64::from(!invert) {
                    return Ok(name(&obs["net"])?.into());
                }
            }
        }
        Err(format!(
            "no proof-backed quotient observation output for {source}[{bit}]"
        ))
    }
}

fn var(n: &str) -> Value {
    json!(["VAR", n])
}
fn neg(e: Value) -> Value {
    json!(["NOT", e])
}
fn combine(op: &str, xs: impl IntoIterator<Item = Value>) -> Value {
    let mut terms = Vec::new();
    for x in xs {
        if x[0] == op && items(&x).len() == 2 && x[1].is_array() {
            terms.extend_from_slice(items(&x[1]));
        } else {
            terms.push(x);
        }
    }
    match terms.len() {
        0 => json!(["CONST", u8::from(op == "AND")]),
        1 => terms.pop().unwrap(),
        _ => json!([op, terms]),
    }
}
/// Project the grouping onto indices so Python can retain the original operand objects.
pub(crate) fn group_operands(op: &str, shapes: Vec<Option<(String, usize)>>) -> Result<Value> {
    if !matches!(op, "AND" | "OR") {
        return Err(format!("unknown Boolean junction {op}"));
    }
    let operands = shapes
        .into_iter()
        .enumerate()
        .map(|(i, shape)| match shape {
            Some((tag, len)) if tag == op => {
                json!([tag, (0..len).map(|j| [i, j]).collect::<Vec<_>>()])
            }
            _ => json!([i]),
        });
    Ok(combine(op, operands))
}

fn normal(e: &Value) -> Value {
    if !e.is_array() {
        return e.clone();
    }
    match e[0].as_str() {
        Some("NOT") => {
            let x = normal(&e[1]);
            if x[0] == "NOT" { x[1].clone() } else { neg(x) }
        }
        Some(op @ ("AND" | "OR")) => {
            let mut xs = Vec::new();
            let terms = items(e);
            let raw = if terms.len() == 2 && e[1].is_array() {
                items(&e[1])
            } else {
                &terms[1..]
            };
            for x in raw {
                let c = normal(x);
                if c[0] == op {
                    xs.extend_from_slice(items(&c[1]))
                } else {
                    xs.push(c)
                }
            }
            xs.sort_by_cached_key(Value::to_string);
            json!([op, xs])
        }
        _ => Value::Array(items(e).iter().map(normal).collect()),
    }
}
impl Context<'_> {
    fn reuse(&self, e: Value) -> Result<Value> {
        let dir = self.root.join("build/semantic_neutral_contracts");
        if !dir.exists() {
            return Ok(e);
        }
        let mut paths = std::fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .map(|r| r.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        paths.sort();
        let mut outputs = std::collections::BTreeMap::new();
        for p in paths
            .iter()
            .filter(|p| p.extension().is_some_and(|s| s == "json"))
        {
            if let Ok(c) = read_json::<Value>(p)
                && let Some(map) = c["combinational_outputs"].as_object()
            {
                outputs.extend(map.clone());
            }
        }
        let want = normal(&e);
        Ok(outputs
            .iter()
            .find(|(_, x)| normal(x) == want)
            .map_or(e, |(n, _)| var(n)))
    }
    fn equal(&self, source: &str, value: i64, banks: &Value, reuse: bool) -> Result<Value> {
        let pairs = self.pairs(source, banks)?;
        if pairs.is_empty() {
            return Err(format!(
                "no semantic->physical state projection for {source}"
            ));
        }
        let width = pairs.len();
        if value < 0 || (width < 63 && value >= 1i64 << width) {
            return Err(format!(
                "{source}=={value} does not fit {width} projected bits"
            ));
        }
        let mut xs = Vec::new();
        for (bit, q, qb) in pairs {
            let bit = u32::try_from(bit).map_err(|_| "negative semantic bit")?;
            xs.push(var(if value.checked_shr(bit).unwrap_or(0) & 1 != 0 {
                &q
            } else {
                &qb
            }));
        }
        let e = combine("AND", xs);
        if reuse { self.reuse(e) } else { Ok(e) }
    }
    fn predicate(&self, p: &Value, banks: &Value, reuse: bool) -> Result<Value> {
        if p["kind"] != "semantic_equality_conjunction" {
            return Err(crate::semantic_literal::repr(p));
        }
        let mut xs = Vec::new();
        for a in items(&p["atoms"]) {
            xs.push(self.equal(name(&a["source"])?, int(&a["value"])?, banks, reuse)?);
        }
        let e = combine("AND", xs);
        if reuse { self.reuse(e) } else { Ok(e) }
    }
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Operation {
    GenerateContracts {
        control_encoding_plan: Value,
    },
    EncodingPlan {
        recipes: Value,
        neutral: Value,
        keys: Value,
    },
    LowerComponent {
        #[serde(flatten)]
        generation: contracts::Generator,
    },
    ObservationTx,
    ProjectInputNets,
    ProjectClockReset,
    ExternalInputNet {
        bit: i64,
    },
    ControlCodes {
        control: Value,
        plan: Value,
    },
    NaturalStorage {
        request: Box<natural::Query>,
    },
    StandaloneDirect {
        phase: Value,
        entry: Value,
        architecture: Option<Value>,
    },
    DirectWord {
        request: Box<direct::api::Query>,
    },
    DirectBitUpdate {
        phase: Option<Value>,
        event: String,
        register: String,
        bit: i64,
        bindings: Vec<(String, i64, Value)>,
    },
    CombinationalBinding {
        component: String,
    },
    InterfaceBinding {
        component: bindings::Binding,
        include_roles: Option<bool>,
    },
    BankShapes,
    ShiftClock,
    SharedIncrement,
    ControlBranches {
        max_features: Option<i64>,
    },
    DirectAdvance,
    EmitRole {
        name: String,
    },
    PrepareRoleSamples {
        role: String,
        event: String,
        phase: Option<String>,
    },
    ProjectedRole {
        #[serde(flatten)]
        spec: roles::Role,
        rows: Vec<roles::LabeledEdge>,
        inputs: Option<roles::RoleInputs>,
    },
    GuardBasis {
        phase: Value,
        table: Value,
        class: i64,
        event: String,
        next_class: i64,
    },
    ClearLatch,
    LegalEdges {
        event: Option<String>,
    },
    ProjectExpression {
        expression: Value,
        predicate_id: Option<String>,
        #[serde(default)]
        python_types: bool,
    },
    ProjectBasis {
        #[serde(default)]
        python_types: bool,
    },
    StatePairs {
        source: String,
        banks: Value,
    },
    LatchPair {
        source: Option<String>,
    },
    BankNames {
        bank: Value,
    },
    Equal {
        source: String,
        value: i64,
        banks: Value,
        reuse: bool,
    },
    Predicate {
        predicate: Value,
        banks: Value,
        reuse: bool,
    },
    Reuse {
        expression: Value,
    },
    ShiftBit {
        source: String,
        bit: i64,
    },
    LoadData {
        bank: Value,
    },
    LoadHold,
}
#[derive(Deserialize)]
pub(crate) struct Query {
    root: PathBuf,
    config: PathBuf,
    #[serde(default)]
    include_expression_layout: bool,
    #[serde(flatten)]
    operation: Operation,
}
pub(crate) fn evaluate(q: Query) -> Result<Value> {
    let mut ctx = Context::new(&q.root, &q.config);
    ctx.increment_layout = q.include_expression_layout.then(OnceCell::new);
    let value = ctx.execute(q.operation)?;
    match ctx.increment_layout {
        Some(layout) => Ok(json!([value, layout.into_inner()])),
        None => Ok(value),
    }
}

impl Context<'_> {
    fn execute(&self, operation: Operation) -> Result<Value> {
        match operation {
            Operation::GenerateContracts {
                control_encoding_plan,
            } => self.generate_contracts(&control_encoding_plan),
            Operation::EncodingPlan {
                recipes,
                neutral,
                keys,
            } => crate::physical_mapping::encoding(self.root, &recipes, &neutral, &keys),
            Operation::LowerComponent { generation } => self.lower_component(generation),
            Operation::ProjectInputNets => {
                let p = self.project()?;
                Ok(json!(
                    p.io.iter()
                        .map(|io| (io.gpio, crate::interface::input_net(p, &io.name)))
                        .collect::<std::collections::BTreeMap<_, _>>()
                ))
            }
            Operation::ProjectClockReset => {
                let p = self.project()?;
                Ok(json!([
                    crate::interface::input_net(p, &p.clock_source),
                    "reset"
                ]))
            }
            Operation::ExternalInputNet { bit } => self.external(bit).map(Value::String),
            Operation::ControlCodes { control, plan } => {
                Ok(json!(predicates::control_codes(&control, &plan)?))
            }
            Operation::NaturalStorage { request } => natural::evaluate(self, *request),
            Operation::StandaloneDirect {
                phase,
                entry,
                architecture,
            } => direct::api::standalone(&phase, &entry, architecture.as_ref()),
            Operation::DirectWord { request } => direct::api::evaluate(self, *request),
            Operation::DirectBitUpdate {
                phase,
                event,
                register,
                bit,
                bindings,
            } => direct::next(self, phase.as_ref(), &event, &register, bit, &bindings),
            Operation::ObservationTx => self.observation_tx(),
            Operation::CombinationalBinding { component } => self.combinational_binding(&component),
            Operation::InterfaceBinding {
                component,
                include_roles,
            } => self.interface_binding(component, include_roles.unwrap_or(true)),
            Operation::BankShapes => self.bank_shapes(),
            Operation::ShiftClock => roles::shift(self),
            Operation::SharedIncrement => roles::increment(self),
            Operation::ControlBranches { max_features } => {
                roles::branches(self, max_features.unwrap_or(6))
            }
            Operation::DirectAdvance => roles::direct(self),
            Operation::EmitRole { name } => maturation::emit_role(self, &name),
            Operation::PrepareRoleSamples { role, event, phase } => {
                roles::prepare_samples(self, &role, &event, phase.as_deref())
            }
            Operation::ProjectedRole { spec, rows, inputs } => match inputs {
                Some(inputs) => roles::fit_samples(spec, inputs, rows),
                None => roles::synthesize(self, spec, || Ok(rows)),
            },
            Operation::GuardBasis {
                phase,
                table,
                class,
                event,
                next_class,
            } => Ok(json!(
                roles::guard_values(&phase, &table)?
                    .remove(&(class, event, next_class))
                    .unwrap_or_default()
            )),
            Operation::ClearLatch => roles::clear_latch(self),
            Operation::LegalEdges { event } => roles::sample_rows(self, event.as_deref()),
            Operation::StatePairs { source, banks } => {
                let pairs = self.pairs(&source, &banks)?;
                Ok(if pairs.is_empty() {
                    Value::Null
                } else {
                    json!(pairs)
                })
            }
            Operation::LatchPair { source } => Ok(json!(self.latch(source.as_deref())?)),
            Operation::BankNames { bank } => Ok(json!(banks::naming(&bank)?)),
            Operation::Equal {
                source,
                value,
                banks,
                reuse,
            } => self.equal(&source, value, &banks, reuse),
            Operation::Predicate {
                predicate,
                banks,
                reuse,
            } => self.predicate(&predicate, &banks, reuse),
            Operation::Reuse { expression } => self.reuse(expression),
            Operation::ShiftBit { source, bit } => self.bit_net(&source, bit).map(Value::String),
            Operation::LoadData { bank } => self.load_data(&bank).map(Value::Array),
            Operation::LoadHold => self.load_hold(),
            Operation::ProjectBasis { python_types } => self.basis(python_types),
            Operation::ProjectExpression {
                expression,
                predicate_id,
                python_types,
            } => {
                let plan = self.load_hold()?;
                Ok(self
                    .project_expression(
                        &expression,
                        predicate_id.as_deref(),
                        &plan["banks"],
                        python_types,
                    )?
                    .unwrap_or(Value::Null))
            }
        }
    }
}
