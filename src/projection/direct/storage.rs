//! Emit real-edge storage banks and prove the asynchronous action of every hard event.
use super::*;
use super::{
    super::bindings::Binding,
    layout::{Layout, View},
};
use sha2::{Digest, Sha256};
pub(super) struct Network<'a> {
    pub ctx: &'a Context<'a>,
    pub phase: &'a Value,
    pub layout: &'a Layout,
    pub iface: Value,
    lowerers: Map<String, Lowerer<'a>>,
}
impl<'a> Network<'a> {
    pub fn new(ctx: &'a Context<'a>, phase: &'a Value, layout: &'a Layout) -> Result<Self> {
        let iface = ctx.interface_binding(Binding::Event, true)?;
        if !truthy(&iface) {
            return Err("no neutral event-interface binding".into());
        }
        Ok(Self {
            ctx,
            phase,
            layout,
            iface,
            lowerers: Map::new(),
        })
    }
    pub fn lowerer(&mut self, event: &str) -> Result<&mut Lowerer<'a>> {
        if !self.lowerers.contains_key(event) {
            let bindings = self.layout.bindings(self.ctx, self.phase, event)?;
            self.lowerers.insert(
                event.into(),
                Lowerer::new(self.ctx, self.phase, event, bindings)?,
            );
        }
        Ok(self.lowerers.get_mut(event).unwrap())
    }
    fn next(&mut self, event: &str, reg: &str, b: i64) -> Result<(Expr, Expr, Vec<String>)> {
        let phase = self.phase;
        self.lowerer(event)?.next(phase, reg, b)
    }
    fn clock(&self, event: &str) -> Result<String> {
        self.ctx.event_clock(self.phase, event, Some(&self.iface))
    }
    fn reset(&self, events: &Set<String>, comb: &mut Map<String, Value>) -> Result<String> {
        if events.is_empty() {
            return Ok("reset".into());
        }
        for group in items(&self.iface["reset_groups"]).iter().rev() {
            if crate::semantic_json::names(&group["events"])?
                .into_iter()
                .collect::<Set<_>>()
                == *events
            {
                return Ok(name(&group["net"])?.into());
            }
        }
        let h = format!(
            "{:x}",
            Sha256::digest(
                events
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("|")
                    .as_bytes()
            )
        );
        let n = format!("nocert_reset_{}", &h[..10]);
        let mut xs = vec![Expr::Var("reset".into())];
        for ev in events {
            xs.push(Expr::Var(name(&self.iface["event_nets"][ev])?.into()));
        }
        comb.insert(n.clone(), word::or(xs).json());
        Ok(n)
    }
    pub fn storage(&mut self) -> Result<Value> {
        let mut comb = Map::new();
        let mut dffs = Vec::new();
        let mut proof = Vec::new();
        let mut inputs = Set::new();
        let mut outputs = Set::new();
        for ((reg, bit), info) in &self.layout.bits {
            let mut targets = Vec::new();
            match &info.view {
                View::Single { event, pins } => targets.push((event, &pins.pos, &pins.neg)),
                View::Multi {
                    high_pos,
                    high_neg,
                    low_pos,
                    low_neg,
                } => {
                    for ev in &info.phase_edges {
                        let d = items(&self.phase["scheduler_detectors"])
                            .iter()
                            .find(|d| d["event_id"] == ev.as_str())
                            .ok_or("unknown phase edge")?;
                        targets.push(if int(&d["phase_after"])? != 0 {
                            (ev, high_pos, high_neg)
                        } else {
                            (ev, low_pos, low_neg)
                        });
                    }
                }
                _ => continue,
            }
            let mut checks = Vec::new();
            let mut reset = Set::new();
            for ev in &self.layout.hard_events {
                if self.iface["event_nets"].get(ev).is_none() {
                    continue;
                }
                let (next, cur, ids) = self.next(ev, reg, *bit)?;
                let class = if equal(&next, &cur)? {
                    "HOLD"
                } else if equal(&next, &Expr::Const(info.start != 0))? {
                    reset.insert(ev.clone());
                    "RESET_TO_STARTUP"
                } else {
                    return Err(format!(
                        "hard event {ev} needs non-reset DFF update for {reg}[{bit}]; no-cert fallback fails closed"
                    ));
                };
                checks.push(json!({"event":ev,"classification":class,"rule_ids":ids}));
            }
            proof
                .push(json!({"semantic_source":reg,"semantic_bit":bit,"hard_event_checks":checks}));
            let reset = self.reset(&reset, &mut comb)?;
            for (ev, pos, neg) in targets {
                let (data, _, ids) = self.next(ev, reg, *bit)?;
                let (q, qb, e) = if info.start == 0 {
                    (pos, neg, data)
                } else {
                    (neg, pos, word::not(data))
                };
                let clock = self.clock(ev)?;
                e.variables(&mut inputs);
                inputs.insert(clock.clone());
                inputs.insert(reset.clone());
                outputs.extend([q, qb]);
                dffs.push(json!({"q":q,"qb":qb,"d_expr":e.json(),"clock":clock,"reset":reset,"cell":"DFFR","semantic_source":reg,"semantic_bit":bit,"semantic_startup":info.start,"semantic_event":ev,"rule_ids":ids}));
            }
        }
        Ok(
            json!({"version":"bio2rtl-phase40-direct-no-cert-storage-contract-v1","status":"PASS","component_class":"phase40_direct_natural_storage","interface_inputs":inputs,"interface_outputs":outputs,
        "combinational_outputs":comb,"dffs":dffs,"latches":[],"primitives":[],"derivation":{"kind":"direct-phase40-bitblast+natural-event-banks","free_running_clock_created":false,"synthetic_polling_phase_created":false},"hard_event_proof":proof}),
        )
    }
    pub fn latches(&mut self) -> Result<Value> {
        let mut latches = Vec::new();
        let mut comb = Map::new();
        let mut proofs = Vec::new();
        let mut used = Set::from(["reset".to_owned()]);
        let mut outputs = Set::new();
        for reg in self.layout.nondff.keys() {
            let bits = self
                .layout
                .bits
                .iter()
                .filter(|((r, _), b)| r == reg && matches!(b.view, View::Latch { .. }))
                .collect::<Vec<_>>();
            let [((_, bit), info)] = bits.as_slice() else {
                return Err(format!(
                    "no-cert latch source {reg} is not exactly one retained bit"
                ));
            };
            let View::Latch { pins } = &info.view else {
                unreachable!()
            };
            let mut terms = [Vec::new(), Vec::new()];
            terms[usize::from(info.start != 0)].push(Expr::Var("reset".into()));
            let mut hard = Vec::new();
            let mut phase_checks = Vec::new();
            for ev in &self.layout.hard_events {
                let Some(net) = self.iface["event_nets"][ev].as_str().map(str::to_owned) else {
                    continue;
                };
                let (next, cur, ids) = self.next(ev, reg, *bit)?;
                let class = if equal(&next, &cur)? {
                    "HOLD"
                } else if equal(&next, &Expr::Const(true))? {
                    terms[1].push(Expr::Var(net));
                    "SET"
                } else if equal(&next, &Expr::Const(false))? {
                    terms[0].push(Expr::Var(net));
                    "RESET"
                } else {
                    return Err(format!(
                        "non-DFF hard event {ev} is not HOLD/SET/RESET for {reg}[{bit}]"
                    ));
                };
                hard.push(json!({"event":ev,"classification":class,"rule_ids":ids}));
            }
            for ev in &self.layout.phase_events {
                let mut on = [Vec::new(), Vec::new()];
                let mut ids = Vec::new();
                for r in items(&self.phase["update_rules"]).iter().filter(|r| {
                    truthy(&r["materialize"]) && r["target"] == *reg && r["event_class"] == *ev
                }) {
                    let id = r["rule_id"].as_str().unwrap_or("None");
                    let out = &r["outcome"];
                    if out[0] != "CONST" {
                        return Err(format!(
                            "non-DFF phase update must be constant set/reset: {reg}/{ev}/{id}"
                        ));
                    }
                    let b = (crate::event_dependencies::word(&out[1])? >> index(*bit)?) & 1;
                    on[b as usize].push(self.lowerer(ev)?.enable(r)?);
                    ids.push(id);
                }
                if ids.is_empty() {
                    continue;
                }
                if on.iter().all(|v| !v.is_empty()) {
                    return Err(format!(
                        "non-DFF state {reg} has both set and reset rules on one physical edge {ev}; fail closed"
                    ));
                }
                let clock = self.clock(ev)?;
                let side = usize::from(!on[1].is_empty());
                terms[side].push(word::and(vec![
                    Expr::Not(Box::new(Expr::Var(clock.clone()))),
                    word::or(std::mem::take(&mut on[side])),
                ]));
                phase_checks.push(json!({"event":ev,"rule_ids":ids,"direction":if side==1{"SET"}else{"RESET"},"edge_clock":clock,"pre_edge_level_qualification":0}));
            }
            if terms.iter().any(Vec::is_empty) {
                return Err(format!(
                    "non-DFF NOR latch {reg} lacks a proven set or reset path"
                ));
            }
            let [reset, set] = terms;
            let mut request = |side: &str, xs| {
                let e = word::or(xs);
                if let Expr::Var(n) = e {
                    return n;
                }
                let n = format!("nocert_{}_{side}_req", layout::stem(reg));
                e.variables(&mut used);
                comb.insert(n.clone(), e.json());
                n
            };
            let sn = request("set", set);
            let rn = request("reset", reset);
            used.extend([sn.clone(), rn.clone()]);
            outputs.extend([&pins.pos, &pins.neg]);
            latches.push(json!({"q":pins.pos,"qb":pins.neg,"implementation_class":"cross_coupled_nor","set_inputs":[sn],"reset_inputs":[rn],"set_input_exprs":{},"reset_input_exprs":{},"semantic_source":reg,"semantic_bit":bit}));
            proofs.push(json!({"semantic_source":reg,"semantic_bit":bit,"startup":info.start,"hard_event_checks":hard,"phase_level_checks":phase_checks,"idempotent_pre_edge_relaxation":true}));
        }
        if latches.is_empty() {
            return Ok(Value::Null);
        }
        Ok(
            json!({"version":"bio2rtl-phase40-direct-no-cert-latch-contract-v1","status":"PASS","component_class":"phase40_direct_non_dff_state","interface_inputs":used,"interface_outputs":outputs,"combinational_outputs":comb,"dffs":[],"latches":latches,"primitives":[],
        "derivation":{"kind":"phase40-constant-event-latch+real-pre-edge-level-qualification","synthetic_polling_phase_created":false},"proof":proofs}),
        )
    }
}
fn equal(a: &Expr, b: &Expr) -> Result<bool> {
    let a = a.clone().canon();
    let b = b.clone().canon();
    if a == b {
        return Ok(true);
    }
    let mut vars = Set::new();
    a.variables(&mut vars);
    b.variables(&mut vars);
    if vars.len() > 16 {
        return Ok(false);
    }
    Ok(crate::boolean::proof::equivalence(&a, &b, 16)?["equivalent"] == true)
}

impl Context<'_> {
    pub(in crate::projection) fn event_clock(
        &self,
        phase: &Value,
        event: &str,
        iface: Option<&Value>,
    ) -> Result<String> {
        let det = items(&phase["scheduler_detectors"])
            .iter()
            .filter(|d| d["event_id"] == event)
            .collect::<Vec<_>>();
        let [d] = det.as_slice() else {
            return Err(format!(
                "event {event} does not have one scheduler detector"
            ));
        };
        let loaded = std::cell::OnceCell::new();
        let interface = || -> Result<&Value> {
            match iface {
                Some(v) => Ok(v),
                None => loaded
                    .get_or_init(|| self.interface_binding(Binding::Event, true))
                    .as_ref()
                    .map_err(Clone::clone),
            }
        };
        if d["kind"] != "POLLING_PHASE_COMPLETION" {
            return interface()?["event_nets"][event]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("event {event} has no neutral event net"));
        }
        let bit = int(&d["input_bit"])?;
        let n = self
            .external(bit)
            .map_err(|_| format!("no project core-input binding for scheduler GPIO bit {bit}"))?;
        match d["edge"].as_str().unwrap_or("").to_uppercase().as_str(){
            "RISE"=>Ok(n),"FALL"=>interface()?["clock_complements"][bit.to_string()].as_str().map(str::to_owned).ok_or_else(||format!("falling scheduler event {event} has no clock complement binding for GPIO bit {bit}")),
            e=>Err(format!("unsupported scheduler event edge {e} for {event}"))
        }
    }
}
