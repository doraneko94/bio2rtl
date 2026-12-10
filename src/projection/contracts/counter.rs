//! Synthesize the proved up/down counter and its retimed event latch.
use super::*;
use super::{
    super::{neg, var},
    sequential::{Banks, net_expr, net_names, require_plan},
};
use crate::semantic_json::ints;
type Codes = Map<&'static str, Set<(i64, i64)>>;
const SEED: &str = "TX_EARLY_SEED_MAX";
const DEC: &str = "TX_EARLY_DEC";
const SYNC: &str = "TX_EXIT_SYNC_CLEAR";
fn operations(fam: &Value, codes: &Map<i64, (i64, i64)>) -> Result<Codes> {
    let missing = [
        SEED,
        DEC,
        SYNC,
        "RX_INC_MOD",
        "RX_TERMINAL_HOLD_MAX",
        "FRAME_RESET",
    ]
    .into_iter()
    .filter(|k| fam.get(*k).is_none())
    .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(format!(
            "shared-counter certificate missing operation families {}",
            repr(&json!(missing))
        ));
    }
    let mut groups = Map::new();
    let mut used = Map::new();
    for op in [SEED, DEC, SYNC] {
        let mut family = Set::new();
        for st in ints(&fam[op]["source_control_states"])? {
            let &(r, f) = codes.get(&st).ok_or("unknown counter control state")?;
            if let Some(old) = used.insert((r, f), op)
                && old != op
            {
                return Err(format!(
                    "counter operation encoding collision ({r}, {f}): {old} vs {op}"
                ));
            }
            family.insert((r, f));
        }
        if family.is_empty() {
            return Err(format!("empty counter operation code family {op}"));
        }
        groups.insert(op, family);
    }
    Ok(groups)
}
fn latch_events(arch: &Value, phase: &Value) -> Result<(String, String, String)> {
    let latches = items(&arch["non_dff_state"])
        .iter()
        .filter(|r| r["role"] == "event_set_reset_latch")
        .collect::<Vec<_>>();
    let [latch] = latches.as_slice() else {
        return Err(format!(
            "expected one proof-backed event latch, got {}",
            latches.len()
        ));
    };
    let src = name(&latch["semantic_source"])?;
    let mut events = [Set::new(), Set::new()];
    for r in items(&phase["update_rules"])
        .iter()
        .filter(|r| r["target"] == src && truthy(&r["materialize"]))
    {
        let out = &r["outcome"];
        if out[0] == "CONST"
            && let n @ (0 | 1) = int(&out[1])?
        {
            events[n as usize].extend(
                r["event_class"]
                    .as_str()
                    .unwrap_or("")
                    .split('+')
                    .filter(|ev| !ev.starts_with("PHEVT_")),
            );
        }
    }
    let [clear, set] = events;
    if set.len() != 1 || clear.len() != 1 {
        return Err(format!(
            "event latch set/clear event ambiguity set={} clear={}",
            repr(&json!(set)),
            repr(&json!(clear))
        ));
    }
    Ok((
        src.into(),
        (*set.first().unwrap()).into(),
        (*clear.first().unwrap()).into(),
    ))
}
impl Context<'_> {
    pub(super) fn shared_counter(&self, plan: &Value) -> Result<Value> {
        let cert = self.read("generated_certificates/shared_counter.json")?;
        let ctrl = self.read("generated_certificates/control_factorization.json")?;
        if cert["status"] != "PASS" || truthy(&cert["counterexamples"]) {
            return Err("shared-counter certificate not PASS".into());
        }
        require_plan(plan)?;
        let sif = self.interface_binding(Binding::SharedCounter, true)?;
        let cif = self.interface_binding(Binding::Control, true)?;
        let eif = self.interface_binding(Binding::Event, true)?;
        if [&sif, &cif, &eif].into_iter().any(|p| !truthy(p)) {
            return Err("missing neutral shared-counter/control/event binding".into());
        }
        let bits = items(&sif["counter_bits"]);
        let width = bits.len();
        if int(&cert["counter_width"])? != width as i64 {
            return Err("shared-counter state binding width mismatch".into());
        }
        let banks = Banks::read(&cif)?;
        if banks.rise.q.len() as i64 != int(&plan["bits"]["rise"])?
            || banks.fall.q.len() as i64 != int(&plan["bits"]["fall"])?
        {
            return Err("shared-counter control bank width mismatch".into());
        }
        let families = &cert["operation_families"];
        let ops = operations(families, &predicates::control_codes(&ctrl, plan)?)?;
        let inc = net_expr(&sif, "increment_enable_expression", "increment_enable")?;
        if 1i64
            .checked_shl(width as u32)
            .and_then(|v| v.checked_sub(1))
            != Some(int(&cert["max_value"])?)
        {
            return Err(
                "shared-counter seed lowering currently requires all-ones seed value".into(),
            );
        }
        let select = |op: &str| {
            predicates::minimize(
                banks.all_q(),
                ops[op].iter().map(|&c| banks.row(c)).collect(),
                Vec::new(),
            )
        };
        let (seed, dec, sync_n) = (
            "shared_counter_seed_enable",
            "shared_counter_dec_enable",
            "shared_counter_sync_clear_n",
        );
        let q = bits
            .iter()
            .map(|b| Ok(name(&b["net"])?.to_owned()))
            .collect::<Result<Vec<_>>>()?;
        let qb = bits
            .iter()
            .map(|b| Ok(name(&b["complement"])?.to_owned()))
            .collect::<Result<Vec<_>>>()?;
        let (src, set, clear) = latch_events(
            &self.read("architecture_ir_v16_stage3_seedless.json")?,
            self.phase()?,
        )?;
        let event_net = |ev: &str| {
            eif["event_nets"][ev]
                .as_str()
                .ok_or("event latch scheduler event has no neutral detector output binding")
        };
        let set_net = event_net(&set)?;
        let clear_net = event_net(&clear)?;
        let frame = strings(&families["FRAME_RESET"]["events"])?
            .into_iter()
            .collect::<Set<_>>();
        let mut resets = Vec::new();
        for group in items(&eif["reset_groups"]) {
            let xs = strings(&group["events"])?;
            if !frame.is_empty() && frame.is_subset(&xs.iter().cloned().collect()) {
                resets.push((xs.len(), name(&group["net"])?));
            }
        }
        let reset = resets
            .into_iter()
            .min_by_key(|(size, _)| *size)
            .ok_or_else(|| {
                format!(
                    "no event reset group covers frame-reset events {}",
                    repr(&json!(frame))
                )
            })?
            .1;
        let clock = name(&sif["clock"])?;
        let sdn = name(&sif["sampled_data_complement"])?;
        let global = name(&sif["global_reset"])?;
        let aux = net_expr(
            &sif,
            "residual_latch_clear_expression",
            "residual_latch_clear",
        )?;
        let mut dffs = Vec::new();
        let mut toggle = json!(["OR", [inc, var(dec)]]);
        for i in 0..width {
            if i == 1 {
                toggle = json!(["MUX", var(&q[0]), var(dec), inc]);
            }
            if i >= 2 {
                toggle = json!(["AND", [toggle, ["XNOR", var(&q[i - 1]), var(&q[i - 2])]]]);
            }
            let next = json!([
                "AND",
                [
                    ["OR", [["XOR", var(&q[i]), toggle], var(seed)]],
                    var(sync_n)
                ]
            ]);
            dffs.push(json!({"q":q[i],"qb":qb[i],"d_expr":next,"clock":clock,"reset":reset,"cell":"DFFR"}));
        }
        let mut inputs = banks.interface();
        inputs.extend(net_names(&inc));
        inputs.extend(q.clone());
        inputs.extend(qb.clone());
        inputs.extend([
            reset.into(),
            clock.into(),
            sdn.into(),
            global.into(),
            clear_net.into(),
        ]);
        inputs.extend(net_names(&aux));
        inputs.push(set_net.into());
        let latch = &sif["latch"];
        let mut outputs = q.clone();
        outputs.push(qb.get(1).or(qb.first()).ok_or("no counter bit")?.clone());
        outputs.push(name(&latch["q"])?.into());
        let mut complements = q.into_iter().zip(qb).collect::<Map<_, _>>();
        complements.extend(banks.complements());
        let c = "shared_counter_and_event_latch";
        Ok(
            json!({"version":"bio2rtl-neutral-shared-counter-latch-contract-v1","component_class":c,"selector_sha256":self.key(c)?,
        "neutral_interface_binding":sif,"control_encoding_plan":plan,"interface_inputs":unique(inputs),"interface_outputs":unique(outputs),"complements":complements,
        "combinational_outputs":{seed:select(SEED)?,dec:select(DEC)?,sync_n:neg(select(SYNC)?),"shared_sampled_latch_clear":neg(json!(["OR",[var(sync_n),var(clock),var(sdn)]])),"shared_latch_base_clear":["OR",[var(global),var(clear_net),aux]]},
        "dffs":dffs,"primitives":[],"latches":[{"implementation_class":"cross_coupled_nor","q":latch["q"],"qb":latch["qb"],"reset_inputs":["shared_latch_base_clear","shared_sampled_latch_clear"],"set_inputs":[set_net]}],
        "derivation":{"kind":"fresh-shared-counter-operation-proof+control-encoding+phase40-event-latch-semantics+generic-retiming-binding","shared_counter_certificate_sha256":self.hash_file("generated_certificates/shared_counter.json")?,
        "counter_operation_codes":ops,"event_latch_semantic_source":src,"set_event":set,"clear_event":clear,"protocol_signal_names_embedded_in_lowering_code":false}}),
        )
    }
}
