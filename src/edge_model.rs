//! Recover control-flow transitions and persistent next-state expressions at PHI edges.
pub(crate) mod frontend;
use crate::semantic_ssa::systemverilog::Assignments;
pub(crate) use structure::behavior::proof::ProvenWrites;
mod gpio;
pub(crate) mod physical;
pub(crate) mod regions;
mod structure;
use crate::bitwidth::stack;
use crate::integer::eval;
use crate::lower::{IrBlock, IrOp, OpKind};
use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub struct Input {
    blocks: Vec<IrBlock>,
    families: BTreeSet<String>,
    #[serde(default)]
    sampling_regions: Option<regions::Boundaries>,
    register_widths: Option<BTreeMap<String, Number>>,
    physical_state: Option<BTreeMap<String, physical::FamilyInput>>,
    #[serde(default)]
    semantic_verilog: bool,
}

#[derive(Serialize)]
struct Transition {
    source: usize,
    kind: &'static str,
    true_target: Option<usize>,
    false_target: Option<usize>,
    condition: Option<String>,
    address: Option<u64>,
}
#[derive(Serialize)]
struct State {
    state_id: usize,
    operations: Vec<usize>,
    transition: Transition,
}
#[derive(Serialize)]
struct Fsm {
    entry_state: usize,
    states: Vec<State>,
    terminal_states: BTreeSet<usize>,
}

fn fsm(blocks: &[IrBlock]) -> Result<Fsm, String> {
    let index: BTreeMap<_, _> = blocks.iter().map(|b| (b.id, b)).collect();
    let entry = *index
        .keys()
        .next()
        .ok_or("Cannot build FSM from empty CFG")?;
    let mut queue = vec![entry];
    let mut reachable = BTreeSet::new();
    while let Some(i) = queue.pop() {
        if reachable.insert(i) {
            let b = index
                .get(&i)
                .ok_or_else(|| format!("unknown successor BB{i}"))?;
            queue.extend(&b.successors);
        }
    }
    let mut states = Vec::new();
    let mut terminals = BTreeSet::new();
    for i in reachable {
        let b = index[&i];
        let branch = b.ops.iter().rev().find(|p| p.kind == OpKind::Branch);
        let (kind, target, other) = match (branch, &b.successors[..]) {
            (Some(_), [t, f]) => ("BRANCH", Some(*t), Some(*f)),
            (Some(_), s) => {
                return Err(format!(
                    "BB{i}: BRANCH requires exactly 2 successors, got {s:?}"
                ));
            }
            (None, [t]) => ("GOTO", Some(*t), None),
            (None, []) => {
                terminals.insert(i);
                ("TERMINAL", None, None)
            }
            (_, s) => return Err(format!("BB{i}: unsupported successor count {}", s.len())),
        };
        let trans = Transition {
            source: i,
            kind,
            true_target: target,
            false_target: other,
            condition: branch.map(|p| p.comment.clone()),
            address: branch.and_then(|p| p.address),
        };
        let operations = b
            .ops
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                (!matches!(p.kind, OpKind::Branch | OpKind::Jump | OpKind::Return)).then_some(i)
            })
            .collect();
        states.push(State {
            state_id: i,
            operations,
            transition: trans,
        });
    }
    Ok(Fsm {
        entry_state: entry,
        states,
        terminal_states: terminals,
    })
}

#[derive(Clone, Eq, PartialEq, Hash, Serialize)]
#[serde(tag = "kind")]
pub(crate) enum Expr {
    #[serde(rename = "CONST")]
    Const { value: Number },
    #[serde(rename = "STATE")]
    State { state_family: String },
    #[serde(rename = "SEMANTIC")]
    Semantic { semantic_value: String },
    #[serde(rename = "GPIO")]
    Gpio { gpio_value: String },
    #[serde(rename = "OP")]
    Op { operation: OpKind, args: Vec<Expr> },
}
type Defs<'a> = BTreeMap<&'a str, &'a IrOp>;

fn definitions(blocks: &[IrBlock]) -> Defs<'_> {
    blocks
        .iter()
        .flat_map(|b| b.ops.iter())
        .filter_map(|op| op.dst.as_deref().map(|d| (d, op)))
        .collect()
}

pub(crate) type DefinitionWrites = BTreeMap<usize, Vec<(String, Expr)>>;

pub(crate) fn definition_writes<'a>(
    blocks: &[IrBlock],
    families: &BTreeSet<String>,
    state_family: impl Fn(&str) -> Option<&'a str>,
) -> DefinitionWrites {
    let defs = definitions(blocks);
    let mut writes: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for block in blocks {
        for op in &block.ops {
            if op.kind == OpKind::Assign
                && let [arg] = op.args.as_slice()
                && let Some(family) = op.dst.as_deref().and_then(&state_family)
                && families.contains(family)
                && let Ok(rhs) = expression(arg, &defs, families, &mut BTreeSet::new())
            {
                writes
                    .entry(block.id)
                    .or_default()
                    .push((family.to_owned(), rhs));
            }
        }
    }
    writes
}

fn number(v: &str) -> Option<Number> {
    eval(v)?.to_string().parse().ok()
}

fn expression(
    v: &str,
    defs: &Defs,
    families: &BTreeSet<String>,
    path: &mut BTreeSet<String>,
) -> Result<Expr, String> {
    if v == "x0" {
        return Ok(Expr::Const { value: 0.into() });
    }
    if let Some(value) = number(v) {
        return Ok(Expr::Const { value });
    }
    let state = stack(v).filter(|f| families.contains(*f));
    let Some(&op) = defs.get(v) else {
        return state
            .map(|s| Expr::State {
                state_family: s.into(),
            })
            .ok_or_else(|| format!("Missing expression definition: {v}"));
    };
    if !path.insert(v.into()) {
        return Err(format!("Expression cycle at {v}"));
    }
    let result = match op.kind {
        OpKind::Phi => match state {
            Some(s) => Expr::State {
                state_family: s.into(),
            },
            None => Expr::Semantic {
                semantic_value: v.into(),
            },
        },
        OpKind::Assign => match &op.args[..] {
            [a] => expression(a, defs, families, path)?,
            _ => return Err(format!("ASSIGN requires one argument: {v}")),
        },
        OpKind::Const => Expr::Const {
            value: op
                .args
                .first()
                .and_then(|a| number(a))
                .ok_or_else(|| format!("Cannot evaluate CONST: {v}"))?,
        },
        OpKind::GpioRead => Expr::Gpio {
            gpio_value: v.into(),
        },
        OpKind::Add
        | OpKind::And
        | OpKind::Or
        | OpKind::Xor
        | OpKind::Ult
        | OpKind::Shl
        | OpKind::Shr => {
            let args = op
                .args
                .iter()
                .map(|v| expression(v, defs, families, path))
                .collect::<Result<_, _>>()?;
            Expr::Op {
                operation: op.kind,
                args,
            }
        }
        k => return Err(format!("Unsupported expression operation {k:?} at {v}")),
    };
    path.remove(v);
    Ok(result)
}

impl Expr {
    fn count(&self, ops: &mut BTreeSet<OpKind>) -> usize {
        match self {
            Self::Op { operation, args } => {
                ops.insert(*operation);
                1 + args.iter().map(|e| e.count(ops)).max().unwrap_or(0)
            }
            _ => 1,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Write {
    pub(crate) source_block: usize,
    pub(crate) target_block: usize,
    pub(crate) family: String,
    phi_destination: String,
    source_value: String,
    kind: &'static str,
    source_family: Option<String>,
    constant: Option<Number>,
    pub(crate) expression: Option<Expr>,
}
#[derive(Serialize)]
pub struct Model {
    #[serde(skip_serializing_if = "Option::is_none")]
    sampling_regions: Option<regions::Regions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    structure: Option<structure::Structure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sampled: Option<Sampled>,
    fsm: Fsm,
    writes: Vec<Write>,
    operation_kinds: BTreeSet<OpKind>,
    max_expression_depth: usize,
}

#[derive(Serialize)]
struct Sampled {
    ssa: crate::semantic_ssa::Model,
    physical: serde_json::Value,
    events: serde_json::Value,
    temporal: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    verilog: Option<String>,
}
impl Expr {
    fn semantic_roots(&self, roots: &mut BTreeSet<String>) {
        match self {
            Self::Semantic { semantic_value } => {
                roots.insert(semantic_value.clone());
            }
            Self::Op { args, .. } => {
                for arg in args {
                    arg.semantic_roots(roots)
                }
            }
            _ => {}
        }
    }
}

struct RecoveredEvents<'a> {
    model: &'a crate::semantic_ssa::Model,
    events: &'a crate::semantic_ssa::events::Analysis,
    physical: &'a physical::Physical,
}

struct Updates {
    writes: Vec<Write>,
    kinds: BTreeSet<OpKind>,
    max_depth: usize,
}

impl Updates {
    fn recover(blocks: &[IrBlock], families: &BTreeSet<String>) -> Result<Self, String> {
        let ids: BTreeSet<_> = blocks.iter().map(|b| b.id).collect();
        let defs = definitions(blocks);
        let mut writes = Vec::new();
        let mut kinds = BTreeSet::new();
        let mut max_depth = 0;
        for b in blocks {
            for op in &b.ops {
                if op.kind != OpKind::Phi {
                    continue;
                }
                let Some(dst) = op.dst.as_deref() else {
                    continue;
                };
                let Some(family) = stack(dst).filter(|f| families.contains(*f)) else {
                    continue;
                };
                for arg in &op.args {
                    let (src, value) = arg
                        .split_once('=')
                        .ok_or_else(|| format!("cannot parse PHI argument {arg}"))?;
                    let pred = src
                        .trim()
                        .strip_prefix("BB")
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|i| ids.contains(i))
                        .ok_or_else(|| format!("invalid PHI predecessor {src}"))?;
                    let value = value.trim();
                    let source_family = stack(value).filter(|f| families.contains(*f));
                    let mut constant = None;
                    let (kind, expr) = if source_family == Some(family) {
                        ("HOLD", None)
                    } else if let Some(n) = if value == "x0" {
                        Some(0.into())
                    } else {
                        number(value)
                    } {
                        constant = Some(n.clone());
                        ("CONST", Some(Expr::Const { value: n }))
                    } else if let Some(f) = source_family {
                        (
                            "STATE_COPY",
                            Some(Expr::State {
                                state_family: f.into(),
                            }),
                        )
                    } else if value.ends_with("_0") {
                        return Err(format!("unhandled LIVEIN edge write: {value}"));
                    } else if defs.contains_key(value) {
                        (
                            "SSA_COMPUTE",
                            Some(expression(value, &defs, families, &mut BTreeSet::new())?),
                        )
                    } else {
                        return Err(format!("unresolved edge write: {value}"));
                    };
                    if let Some(e) = &expr {
                        max_depth = max_depth.max(e.count(&mut kinds));
                    }
                    writes.push(Write {
                        source_block: pred,
                        target_block: b.id,
                        family: family.into(),
                        phi_destination: dst.into(),
                        source_value: value.into(),
                        kind,
                        source_family: source_family.map(Into::into),
                        constant,
                        expression: expr,
                    });
                }
            }
        }
        Ok(Self {
            writes,
            kinds,
            max_depth,
        })
    }
}

fn sampled_source(
    blocks: Vec<IrBlock>,
    fsm: &Fsm,
    regions: &regions::Regions,
    widths: &BTreeMap<String, Number>,
    writes: &[Write],
    controls: bool,
) -> crate::semantic_ssa::Input {
    let branches = fsm
        .states
        .iter()
        .filter(|s| s.transition.kind == "BRANCH")
        .map(|s| (s.state_id, s.transition.condition.clone()))
        .collect();
    let mut roots = BTreeSet::new();
    for w in writes {
        if let Some(e) = &w.expression {
            e.semantic_roots(&mut roots)
        }
    }
    crate::semantic_ssa::Input::collapsed(
        blocks,
        branches,
        regions.samples().clone(),
        widths,
        roots,
        controls,
    )
}

fn event_local(
    blocks: Vec<IrBlock>,
    fsm: &Fsm,
    regions: &regions::Regions,
    widths: BTreeMap<String, Number>,
    enable_path: Option<&std::path::Path>,
) -> Result<(String, structure::Structure, crate::semantic_ssa::Model), String> {
    let families = widths.keys().cloned().collect();
    let updates = Updates::recover(&blocks, &families)?;
    let structure = structure::recover(&blocks, &updates.writes, &widths)?;
    let source = sampled_source(blocks, fsm, regions, &widths, &updates.writes, false);
    let model = crate::semantic_ssa::build(&source)?;
    let design = crate::semantic_ssa::systemverilog::Design::new(
        &model,
        &widths,
        regions.reachable(),
        &updates.writes,
        source.blocks(),
    )?;
    if let Some(path) = enable_path {
        design.write_enables(structure.behavior(&updates.writes).enables(), path)?;
    }
    let rtl = design.render(&BTreeSet::new(), Assignments::Edges)?;
    Ok((rtl, structure, model))
}

pub fn recover(input: Input) -> Result<Model, String> {
    recover_with(input, None)
}

fn recover_with(
    input: Input,
    production: Option<(crate::ssa::SsaProgram, &frontend::Outputs, &mut String)>,
) -> Result<Model, String> {
    let Input {
        blocks,
        families,
        sampling_regions,
        register_widths,
        physical_state,
        semantic_verilog,
    } = input;
    let fsm = fsm(&blocks)?;
    let Updates {
        writes,
        kinds,
        max_depth,
    } = Updates::recover(&blocks, &families)?;
    let sampling_regions = sampling_regions.map(|boundaries| regions::build(&fsm, boundaries));
    let structure = register_widths
        .as_ref()
        .map(|widths| structure::recover(&blocks, &writes, widths))
        .transpose()?;
    let sampled = if let Some(metadata) = physical_state {
        let regions = sampling_regions
            .as_ref()
            .ok_or("missing sampling boundaries for physical diagnostics")?;
        let widths = register_widths.ok_or("missing register widths for physical diagnostics")?;
        let structure = structure.as_ref().ok_or("missing register structure")?;
        if metadata.keys().ne(widths.keys()) {
            return Err("physical families disagree with register widths".into());
        }
        let mut source = sampled_source(blocks, &fsm, regions, &widths, &writes, true);
        let ssa = crate::semantic_ssa::build(&source)?;
        let need_history = production
            .as_ref()
            .is_none_or(|(_, files, _)| files.history_requested());
        let need_physical = need_history
            || production
                .as_ref()
                .is_some_and(|(_, files, _)| files.state_report.is_some());
        let physical = need_physical
            .then(|| physical::analyze(source.blocks(), &writes, structure, &metadata, &ssa))
            .transpose()?;
        let history = need_history.then(|| {
            crate::semantic_ssa::events::analyze(
                &ssa,
                physical
                    .as_ref()
                    .expect("event analysis requires physical state"),
                source.blocks(),
                &writes,
                regions.reachable(),
                6,
            )
        });
        let files = production.as_ref().map(|(_, files, _)| *files);
        let definitions = production
            .as_ref()
            .filter(|(_, files, _)| files.definition_sites_requested())
            .map(|(state, _, _)| {
                definition_writes(&state.program.blocks, &families, |name| {
                    state
                        .definitions
                        .get(name)
                        .filter(|d| d.is_state_write())
                        .map(|d| d.base.as_str())
                })
            });
        let mut design = semantic_verilog
            .then(|| {
                crate::semantic_ssa::systemverilog::Design::new(
                    &ssa,
                    &widths,
                    regions.reachable(),
                    &writes,
                    source.blocks(),
                )
            })
            .transpose()?;
        let mut summary = String::new();
        if files.is_some_and(|f| f.folded()) {
            design
                .as_mut()
                .ok_or("missing folded RTL design")?
                .fold(&mut summary)?;
        }
        let ranges = if files.is_some_and(|f| f.boundary_proof_requested()) {
            Some(
                design
                    .as_ref()
                    .ok_or("missing RTL design")?
                    .boundary_ranges()?,
            )
        } else {
            None
        };
        let zeros = ranges
            .as_ref()
            .filter(|_| files.is_some_and(|f| f.transform_boundaries()))
            .map(|r| r.zero_families())
            .unwrap_or_default();
        if let Some((mut program, files, output)) = production {
            let written: BTreeSet<_> = writes.iter().map(|w| w.family.as_str()).collect();
            if families.iter().any(|f| !written.contains(f.as_str())) {
                return Err("edge-state IR does not cover all final-state families".into());
            }
            regions.validate()?;
            structure.validate(writes.iter().filter(|w| w.expression.is_some()).count())?;
            if files.verbose {
                regions.console(output);
                ssa.console(output)?;
                files.console_assignments(output);
            }
            let reports = structure.assignment_diagnostics(
                files,
                &writes,
                definitions.as_ref(),
                regions,
                source.blocks(),
                history
                    .as_ref()
                    .filter(|_| files.schedule_reports_requested())
                    .zip(physical.as_ref())
                    .map(|(events, physical)| RecoveredEvents {
                        model: &ssa,
                        events,
                        physical,
                    }),
            )?;
            files.write_history(physical.as_ref(), history.as_ref())?;
            reports.write(files)?;
            if let Some(path) = &files.definition_site_equivalence_report {
                let equivalent = design
                    .as_ref()
                    .ok_or("missing RTL design")?
                    .check_definitions(
                        definitions.as_ref().ok_or("missing source definitions")?,
                        path,
                    )?;
                if !equivalent {
                    return Err("definition-site backend symbolic equivalence failed".into());
                }
            }
            if files.verbose {
                files.console_reports(output);
            }
            reports.schedules.write(files)?;
            let events = history.as_ref().map_or(&[][..], |h| h.canonical.as_slice());
            let outcomes = if files.macro_transitions_requested()
                || files.event_macro_full_report.is_some()
                || files.event_liveness_report.is_some()
            {
                Some(
                    design.as_ref().ok_or("missing RTL design")?.event_outcomes(
                        events,
                        &reports.schedules.control_registers,
                        crate::semantic_ssa::systemverilog::EventReports {
                            macro_transitions: files.event_macro_transition_report.is_some(),
                            control: files.control_automaton_report.is_some(),
                            complete: files.event_macro_full_report.is_some(),
                            liveness: definitions
                                .as_ref()
                                .filter(|_| files.event_liveness_report.is_some()),
                        },
                    ),
                )
            } else {
                None
            };
            if let (Some(o), Some(path)) = (&outcomes, &files.event_macro_transition_report) {
                o.macro_report()?.write(path)?;
            }
            if files.verbose {
                files.console_macro_and_ranges(output);
            }
            let optimized = source.blocks().len();
            let event_blocks = files.event_local().then(|| source.take_blocks());
            if let (Some(ranges), Some(path)) = (ranges, &files.boundary_range_report) {
                ranges.write(path)?;
            }
            if let (Some(o), Some(path)) = (&outcomes, &files.control_automaton_report) {
                o.control_report()?.write(path)?;
                files.announce_report(output, path, "control-automaton diagnostic");
            }
            if let (Some(o), Some(path)) = (&outcomes, &files.event_macro_full_report) {
                o.complete_report()?.write(path)?;
                files.announce_report(output, path, "full event macro-transition diagnostic");
            }
            let executor = files
                .transitions
                .feasible_symbolic_executor_report
                .is_some();
            let need_fusion = executor || files.transitions.decisions();
            let intervals = (need_fusion
                || files.hardware_temporal_region_report.is_some()
                || files.fused_events_requested())
            .then(|| regions.intervals(events))
            .transpose()?;
            let fused = if files.fused_events_requested() {
                let regions = intervals.as_ref().ok_or("missing hardware event regions")?;
                Some(
                    design.as_ref().ok_or("missing RTL design")?.fused_events(
                        events,
                        &regions.samples_by_event(),
                        files.hardware_event_transition_report.is_some(),
                        files
                            .event_vector_transition_report
                            .as_ref()
                            .map(|_| crate::semantic_ssa::DIAGNOSTIC_REGION),
                    ),
                )
            } else {
                None
            };
            if let (Some(fused), Some(path)) = (&fused, &files.hardware_event_transition_report) {
                fused.hardware_report()?.write(path)?;
                files.announce_report(output, path, "hardware-event-transition diagnostic");
            }
            if let (Some(intervals), Some(path)) =
                (&intervals, &files.hardware_temporal_region_report)
            {
                crate::semantic_ssa::Report::write_value(&intervals.report()?, path)?;
                files.announce_report(output, path, "hardware-temporal-region diagnostic");
            }
            if let (Some(o), Some(path)) = (&outcomes, &files.event_liveness_report) {
                o.liveness_report()?.write(path)?;
                files.announce_report(output, path, "event-boundary liveness");
            }
            if files.verbose {
                files.console_later_reports(output);
            }
            reports.schedules.write_snapshot(files)?;
            if let (Some(fused), Some(path)) = (&fused, &files.event_vector_transition_report) {
                fused.vector_report()?.write(path)?;
                if files.verbose {
                    use std::fmt::Write;
                    writeln!(
                        output,
                        "event-vector-transition diagnostic: {}",
                        path.display()
                    )
                    .unwrap();
                }
            }
            if files.transitions.requested() {
                source.write_transition_reports(
                    std::mem::take(&mut program.program.blocks),
                    crate::semantic_ssa::TransitionInputs {
                        roles: physical
                            .as_ref()
                            .filter(|_| {
                                files.transitions.event_vector_sequence_dag_report.is_some()
                            })
                            .into_iter()
                            .flat_map(|p| &p.families)
                            .map(|f| (f.family.as_str(), f.structural_role))
                            .collect(),
                        vector_sites: &reports.schedules.vector_sites,
                        original: &ssa,
                        design: design.as_ref().ok_or("missing RTL design")?,
                        definitions: definitions.as_ref(),
                        regions: regions.reachable(),
                        writes: &writes,
                        events,
                        transparent_samples: intervals
                            .filter(|_| need_fusion)
                            .map(|i| i.fused_samples())
                            .unwrap_or_default(),
                        effects: if executor {
                            structure.transition_actions()
                        } else {
                            BTreeMap::new()
                        },
                    },
                    &files.transitions,
                    files.verbose.then_some(&mut *output),
                )?;
            }
            if files.verbose {
                files.console_predicates(output);
            }
            reports.schedules.write_predicates(files)?;
            if files.startup_only {
                let metadata = design
                    .as_ref()
                    .ok_or("missing word transfer model")?
                    .startup_contract()?;
                crate::event_relation::write_json(&files.output, &metadata)?;
            } else {
                let rtl = if let Some(blocks) = event_blocks {
                    if zeros.is_empty() {
                        Err("event-local found no boundary-constant persistent states".into())
                    } else {
                        let kept = widths
                            .iter()
                            .filter(|(f, _)| !zeros.contains(f.as_str()))
                            .map(|(f, w)| (f.clone(), w.clone()))
                            .collect();
                        event_local(
                            blocks,
                            &fsm,
                            regions,
                            kept,
                            files.hardware_enable_report.as_deref(),
                        )
                        .map(|(rtl, structure, model)| {
                            use std::fmt::Write;
                            writeln!(
                            summary,
                            "\nevent-local demoted states : {}\nevent-local state bits      : {}",
                            zeros.iter().copied().collect::<Vec<_>>().join(", "),
                            structure.total_bits()
                        )
                        .unwrap();
                            files.console_backend(&mut summary, &zeros);
                            files.console_result(
                                &mut summary,
                                &program.program,
                                optimized,
                                regions,
                                &structure,
                                &model,
                            );
                            rtl
                        })
                    }
                } else {
                    let design = design.as_ref().ok_or("missing emitted Verilog")?;
                    if let (Some(path), Some(behavior)) =
                        (&files.hardware_enable_report, &reports.behavior)
                    {
                        design.write_enables(behavior.enables(), path)?;
                    }
                    if files.verbose {
                        files.console_backend(&mut summary, &zeros);
                        files.console_result(
                            &mut summary,
                            &program.program,
                            optimized,
                            regions,
                            structure,
                            &ssa,
                        );
                    }
                    reports
                        .assignments(files, definitions.as_ref())
                        .and_then(|a| design.render(&zeros, a))
                };
                crate::event_relation::write_text(&files.output, &rtl?)?;
            }
            output.push_str(&summary);
            None
        } else {
            let verilog = design
                .as_ref()
                .map(|d| d.render(&zeros, Assignments::Edges))
                .transpose()?;
            let physical = physical.expect("sampled model includes physical state");
            let history = history.expect("sampled model includes events");
            Some(Sampled {
                ssa,
                verilog,
                physical: physical.report(),
                events: history.reports(),
                temporal: regions.intervals(&history.canonical)?.report()?,
            })
        }
    } else {
        None
    };
    Ok(Model {
        sampled,
        sampling_regions,
        structure,
        fsm,
        writes,
        operation_kinds: kinds,
        max_expression_depth: max_depth,
    })
}
