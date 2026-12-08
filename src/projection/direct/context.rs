//! Bind GPIO inputs and scheduler history at the real event being evaluated.
use super::*;
pub(super) struct Event {
    pub gpio: Word,
    pub scheduler: Map<String, Expr>,
}
impl Event {
    pub fn new(ctx: &Context, phase: &Value, event: &str) -> Result<Self> {
        let p = ctx.project()?;
        let mut gpio = word::constant(0);
        let mut inputs = Map::new();
        for io in &p.io {
            let bit = usize::from(io.gpio);
            if bit < 32 {
                gpio[bit] = Expr::Var(crate::interface::input_net(p, &io.name));
                inputs.insert(i64::from(io.gpio), gpio[bit].clone());
            }
        }
        let d = items(&phase["scheduler_detectors"])
            .iter()
            .rev()
            .find(|d| d["event_id"] == event)
            .ok_or_else(|| {
                format!("canonical event {event} has no scheduler detector descriptor")
            })?;
        let mut scheduler = Map::new();
        for src in items(&phase["scheduler_owned_sources"]) {
            let id = name(&src["id"])?;
            let bit = src.get("input_bit").map_or(Ok(-1), int)?;
            let same = d.get("input_bit").map_or(Ok(-2), int)? == bit;
            let e = match src["role"].as_str() {
                Some("POLLING_PHASE_AUTOMATON") => {
                    if d["kind"] == "POLLING_PHASE_COMPLETION" && same {
                        Expr::Const(
                            int(d.get("phase_before").ok_or_else(|| {
                                format!("polling event {event} lacks phase_before")
                            })?)?
                                != 0,
                        )
                    } else {
                        let mut levels = Set::new();
                        for q in items(&d["qualifiers"]) {
                            if q["source"] == "GPIO_INPUT"
                                && q.get("bit").map_or(Ok(-2), int)? == bit
                            {
                                levels.insert(int(&q["level"])?);
                            }
                        }
                        if levels.len() != 1 {
                            return Err(format!(
                                "cannot resolve scheduler phase source {id} at event {event}"
                            ));
                        }
                        Expr::Const(*levels.first().unwrap() != 0)
                    }
                }
                Some("EDGE_HISTORY_AUX") if src["maintenance"] == "CAPTURE_GPIO_INPUT" => {
                    let input = inputs.get(&bit).ok_or_else(|| {
                        format!("scheduler history source {id} GPIO bit {bit} is unbound")
                    })?;
                    if d["kind"] == "QUALIFIED_INPUT_EDGE" && same {
                        let edge = d["edge"].as_str().unwrap_or("").to_uppercase();
                        match edge.as_str() {
                            "FALL" => Expr::Const(true),
                            "RISE" => Expr::Const(false),
                            _ => {
                                return Err(format!(
                                    "unsupported qualified edge {edge} for {event}"
                                ));
                            }
                        }
                    } else {
                        input.clone()
                    }
                }
                _ => {
                    return Err(format!(
                        "unsupported scheduler-owned source in physical lowering: {}",
                        crate::semantic_literal::repr(src)
                    ));
                }
            };
            scheduler.insert(id.into(), e);
        }
        Ok(Self { gpio, scheduler })
    }
}
