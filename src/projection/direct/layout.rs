//! Assign retained bits to a latch, constant, single-edge flop, or separate low/high views.
use super::*;
use crate::semantic_literal::repr;
use serde::Serialize;

pub(super) type Key = (String, i64);
type Pin = (String, i64, bool);
pub(super) struct Boundary {
    pub ports: Vec<Value>,
    desired: Map<Pin, String>,
    direct: Map<String, Pin>,
}
impl Boundary {
    pub fn read(ctx: &Context) -> Result<Self> {
        let intent = crate::interface::resolve_with_config(
            ctx.root,
            ctx.config,
            crate::interface::Mode::Intent,
            false,
        )?;
        let mut inputs = Set::from(["reset".to_owned()]);
        let mut desired = Map::new();
        let mut direct = Map::new();
        for pad in items(&intent["pads"]) {
            let bit = int(&pad["gpio"])?;
            let base = crate::interface::slug(name(&pad["name"])?);
            if let Some(n) = pad["input_net"].as_str().filter(|n| !n.is_empty()) {
                inputs.insert(n.into());
            }
            let mut expose = |suffix: &str, reg: &str, positive: bool| {
                let n = format!("{base}_{suffix}");
                let k = (reg.to_owned(), bit, positive);
                desired.insert(k.clone(), n.clone());
                direct.insert(n, k);
            };
            match name(&pad["kind"])? {
                "direct_input" => (),
                "open_drain" => expose("drive_low", "G_DIR", true),
                "bidirectional_gpio" => {
                    expose("out", "G_DATA", true);
                    expose("out_b", "G_DATA", false);
                    expose("oe", "G_DIR", true);
                    expose("oe_b", "G_DIR", false);
                }
                k => {
                    return Err(format!(
                        "unsupported inferred physical pad kind in no-cert fallback: {k}"
                    ));
                }
            }
        }
        let ports = inputs
            .iter()
            .map(|n| json!({"name":n,"direction":"input"}))
            .chain(
                direct
                    .keys()
                    .map(|n| json!({"name":n,"direction":"output"})),
            )
            .collect();
        Ok(Self {
            ports,
            desired,
            direct,
        })
    }
    pub fn assignments(&self, bits: &Map<Key, Bit>) -> Result<Vec<Value>> {
        let mut result = Vec::new();
        for (n, (r, b, pos)) in &self.direct {
            let info = bits.get(&(r.clone(), *b)).ok_or_else(|| {
                format!("physical support needs unstored semantic state {r}[{b}]")
            })?;
            let rhs = match &info.view {
                View::Constant => format!("1'b{}", if *pos { info.start } else { 1 - info.start }),
                View::Multi { .. } => {
                    return Err(format!(
                        "cannot continuously expose dual-edge state {r}[{b}]"
                    ));
                }
                View::Single { pins, .. } | View::Latch { pins } => {
                    if *pos { &pins.pos } else { &pins.neg }.to_owned()
                }
            };
            if &rhs != n {
                result.push(json!({"lhs":n,"rhs":rhs}));
            }
        }
        Ok(result)
    }
}
#[derive(Serialize)]
pub(super) struct Nets {
    pub pos: String,
    pub neg: String,
}
#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub(super) enum View {
    Constant,
    Latch {
        #[serde(flatten)]
        pins: Nets,
    },
    Single {
        event: String,
        #[serde(flatten)]
        pins: Nets,
    },
    Multi {
        low_pos: String,
        low_neg: String,
        high_pos: String,
        high_neg: String,
    },
}
#[derive(Serialize)]
pub(super) struct Bit {
    #[serde(flatten)]
    pub view: View,
    pub start: u8,
    pub phase_edges: Vec<String>,
}
pub(super) fn stem(r: &str) -> String {
    static PUNCT: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new("[^A-Za-z0-9_]+").unwrap());
    let s = PUNCT.replace_all(r, "_");
    let s = s.trim_matches('_').to_ascii_lowercase();
    if s.is_empty() { "state".into() } else { s }
}
pub(super) struct Layout {
    pub bits: Map<Key, Bit>,
    pub nondff: Map<String, Value>,
    pub phase_events: Vec<String>,
    pub hard_events: Vec<String>,
}
impl Layout {
    pub fn read(phase: &Value, arch: &Value, bound: &Boundary) -> Result<Self> {
        let mut startup = Map::new();
        for r in items(&phase["startup"]["register_values"]) {
            let reg = name(&r["register"])?;
            let v = &r["value"];
            if v[0] != "CONST" {
                return Err(format!(
                    "no-cert fallback requires constant startup value for {reg}: {}",
                    repr(v)
                ));
            }
            startup.insert(reg, crate::event_dependencies::word(&v[1])?);
        }
        let mut phase_events = Vec::new();
        let mut hard_events = Vec::new();
        for d in items(&phase["scheduler_detectors"]) {
            let id = d["event_id"].as_str().unwrap_or("");
            let list = match d["kind"].as_str() {
                Some("POLLING_PHASE_COMPLETION") => &mut phase_events,
                Some("QUALIFIED_INPUT_EDGE") => &mut hard_events,
                _ => {
                    return Err(format!(
                        "unsupported scheduler detector in no-cert fallback: {}",
                        repr(d)
                    ));
                }
            };
            if !list.iter().any(|s| s == id) {
                list.push(id.to_owned());
            }
        }
        let mut nondff = Map::new();
        for a in items(&arch["non_dff_state"]) {
            if a.get("bits").map_or(Ok(0), int)? == 1 {
                nondff.insert(name(&a["semantic_source"])?.to_owned(), a.clone());
            }
        }
        let storage = items(&phase["storage_optimization"]["register_storage"])
            .iter()
            .map(|r| Ok((name(&r["register"])?, r)))
            .collect::<Result<Map<_, _>>>()?;
        let mut bits = Map::new();
        for (reg, row) in storage {
            if matches!(
                row["storage_kind"].as_str(),
                Some("DERIVED_EXPR" | "PHASE_LOCAL_ELIDED")
            ) {
                continue;
            }
            let keep = stored(row)?;
            let width = row
                .get("semantic_width")
                .filter(|v| truthy(v))
                .map(int)
                .transpose()?
                .unwrap_or_else(|| keep.iter().max().copied().unwrap_or(0) + 1);
            let mut changed: Map<_, Set<i64>> = Map::new();
            for r in items(&phase["update_rules"])
                .iter()
                .filter(|r| r["target"] == reg && truthy(&r["materialize"]))
            {
                changed.entry(name(&r["event_class"])?).or_default().extend(
                    crate::architecture::inventory::changed_bits(&r["outcome"], reg, width),
                );
            }
            for &b in &keep {
                if changed.get("EVENT_FREE").is_some_and(|c| c.contains(&b)) {
                    return Err(format!(
                        "retained semantic state {reg}[{b}] changes on EVENT_FREE; refusing to invent a hardware clock"
                    ));
                }
                let start = ((startup.get(reg).copied().unwrap_or(0) >> index(b)?) & 1) as u8;
                let base = format!("nocert_{}", stem(reg));
                let pos = bound
                    .desired
                    .get(&(reg.into(), b, true))
                    .cloned()
                    .unwrap_or_else(|| format!("{base}_b{b}"));
                let neg = bound
                    .desired
                    .get(&(reg.into(), b, false))
                    .cloned()
                    .unwrap_or_else(|| format!("{pos}_n"));
                let pins = Nets { pos, neg };
                let edges = phase_events
                    .iter()
                    .filter(|e| changed.get(e.as_str()).is_some_and(|c| c.contains(&b)))
                    .cloned()
                    .collect::<Vec<_>>();
                let view = if nondff.contains_key(reg) {
                    if keep.len() != 1 {
                        return Err(format!(
                            "non-DFF state must be one retained bit in no-cert fallback: {reg}/{}",
                            repr(&json!(keep))
                        ));
                    }
                    View::Latch { pins }
                } else {
                    match edges.as_slice() {
                        [] => View::Constant,
                        [ev] => View::Single {
                            event: ev.clone(),
                            pins,
                        },
                        [_, _] if phase_events.len() == 2 => {
                            if [true, false]
                                .into_iter()
                                .any(|side| bound.desired.contains_key(&(reg.into(), b, side)))
                            {
                                return Err(format!(
                                    "continuous physical-support output {reg}[{b}] is genuinely dual-edge; no hazard-free direct view exists"
                                ));
                            }
                            View::Multi {
                                low_pos: format!("{base}_low_b{b}"),
                                low_neg: format!("{base}_low_b{b}_n"),
                                high_pos: format!("{base}_high_b{b}"),
                                high_neg: format!("{base}_high_b{b}_n"),
                            }
                        }
                        _ => {
                            return Err(format!(
                                "unsupported natural edge domain for {reg}[{b}]: {}",
                                repr(&json!(edges))
                            ));
                        }
                    }
                };
                let phase_edges = if matches!(view, View::Latch { .. }) {
                    Vec::new()
                } else {
                    edges
                };
                bits.insert(
                    (reg.into(), b),
                    Bit {
                        view,
                        start,
                        phase_edges,
                    },
                );
            }
        }
        Ok(Self {
            bits,
            nondff,
            phase_events,
            hard_events,
        })
    }
    pub fn bindings(&self, ctx: &Context, phase: &Value, event: &str) -> Result<Bindings> {
        let before = phase_before(ctx, phase, event)?;
        self.bits.iter().map(|(key,bit)|{
            let expr=match &bit.view{
                View::Constant=>Expr::Const(bit.start!=0),
                View::Single{pins,..}|View::Latch{pins}=>Expr::Var(pins.pos.clone()),
                View::Multi{low_pos,high_pos,..}=>Expr::Var(if before.ok_or_else(||format!("cannot resolve physical phase for multi-edge state at event {event}"))?{high_pos}else{low_pos}.clone())
            };Ok((key.clone(),expr))
        }).collect()
    }
}

pub(super) fn phase_before(ctx: &Context, phase: &Value, event: &str) -> Result<Option<bool>> {
    if let Some(d) = items(&phase["scheduler_detectors"])
        .iter()
        .find(|d| d["event_id"] == event && d["kind"] == "POLLING_PHASE_COMPLETION")
    {
        Ok(Some(int(&d["phase_before"])? != 0))
    } else {
        let active = Event::new(ctx, phase, event)?;
        let states = items(&phase["scheduler_owned_sources"])
            .iter()
            .filter(|s| s["role"] == "POLLING_PHASE_AUTOMATON")
            .filter_map(|s| match active.scheduler.get(s["id"].as_str()?)? {
                Expr::Const(b) => Some(*b),
                _ => None,
            })
            .collect::<Set<_>>();
        if states.len() == 1 {
            Ok(states.first().copied())
        } else {
            Ok(None)
        }
    }
}
