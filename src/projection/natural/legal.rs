use super::*;
use crate::semantic_json::array;

pub(super) const BANKS: [(&str, &str, &str); 2] =
    [("PHEVT_RISE", "low", "high"), ("PHEVT_FALL", "high", "low")];
pub(super) const CONTROL: [&str; 4] = ["ctrl_r0", "ctrl_r1", "ctrl_f0", "ctrl_f1"];
pub(super) struct Class {
    pub(super) state: i64,
    pub(super) values: Vec<i64>,
}
pub(super) struct Product<'a> {
    pub(super) product: &'a Value,
    pub(super) tracked: Vec<String>,
    controls: Vec<String>,
    pub(super) classes: Map<i64, Class>,
    codes: Map<i64, (i64, i64)>,
    pub(super) fields: Map<String, usize>,
}
enum ControlError {
    MissingRegister(String),
    MissingPattern(i64, Vec<i64>),
    Invalid(String),
}
impl From<String> for ControlError {
    fn from(e: String) -> Self {
        Self::Invalid(e)
    }
}
impl ControlError {
    fn message(self) -> String {
        match self {
            Self::MissingRegister(reg) => format!("'{}' is not in list", reg),
            Self::MissingPattern(_, p) => format!("unknown control state pattern {p:?}"),
            Self::Invalid(e) => e,
        }
    }
}
impl<'a> Product<'a> {
    fn load(
        ctx: &'a Context,
        plan: &Value,
        ctrl: &Value,
    ) -> std::result::Result<Self, ControlError> {
        let product = ctx.legal_product()?;
        let q = ctx.quotient()?;
        let tracked = names(&q["tracked_registers"])?;
        let controls = names(&ctrl["control_registers"])?;
        let idxs = controls
            .iter()
            .map(|s| {
                tracked
                    .iter()
                    .position(|t| t == s)
                    .ok_or_else(|| ControlError::MissingRegister(s.clone()))
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let patterns = items(&ctrl["state_rows"])
            .iter()
            .map(|r| Ok((ints(&r["pattern"])?, int(&r["state"])?)))
            .collect::<Result<Map<_, _>>>()?;
        let mut classes = Map::new();
        for row in items(&q["classes"]) {
            let values = ints(&row["representative"])?;
            let id = int(&row["code"])?;
            if values.len() != tracked.len() {
                return Err(ControlError::Invalid(
                    "quotient representative width does not match tracked registers".into(),
                ));
            }
            let pat = idxs
                .iter()
                .map(|&i| {
                    values
                        .get(i)
                        .copied()
                        .ok_or("short quotient class".to_owned())
                })
                .collect::<Result<Vec<_>>>()?;
            let state = patterns
                .get(&pat)
                .copied()
                .ok_or(ControlError::MissingPattern(id, pat))?;
            classes.insert(id, Class { state, values });
        }
        let codes = predicates::control_codes(ctrl, plan)?;
        let fields = names(&product["edge_tuple"])?
            .into_iter()
            .enumerate()
            .map(|(i, n)| (n, i))
            .collect();
        Ok(Self {
            product,
            tracked,
            controls,
            classes,
            codes,
            fields,
        })
    }
    pub(super) fn for_proof(ctx: &'a Context, plan: &Value) -> Result<Self> {
        let ctrl = ctx.read("generated_certificates/control_factorization.json")?;
        Self::load(ctx, plan, &ctrl).map_err(ControlError::message)
    }
    pub(super) fn field<'e>(&self, e: &'e Value, key: &str) -> Result<&'e Value> {
        let i = self.fields.get(key).ok_or_else(|| format!("key:{key}"))?;
        e.get(*i)
            .ok_or_else(|| format!("missing edge value for {key}"))
    }
    pub(super) fn class(&self, e: &Value) -> Result<&Class> {
        let id = int(self.field(e, "class")?)?;
        self.classes
            .get(&id)
            .ok_or_else(|| format!("missing quotient class {id}"))
    }
    pub(super) fn column(&self, r: &str) -> Result<usize> {
        self.tracked
            .iter()
            .position(|s| s == r)
            .ok_or_else(|| format!("key:{r}"))
    }
    pub(super) fn control_bits(&self, c: &Class) -> Result<Vec<u8>> {
        let (r, f) = *self
            .codes
            .get(&c.state)
            .ok_or("missing control state encoding")?;
        Ok([predicates::bits(r, 2), predicates::bits(f, 2)].concat())
    }
    fn context(&self, reg: &str, edges: &[&Value]) -> Result<Option<Vec<String>>> {
        let candidates = (0..self.tracked.len())
            .filter(|&i| {
                self.tracked[i] != reg
                    && !self.controls.contains(&self.tracked[i])
                    && self
                        .classes
                        .values()
                        .map(|c| c.values[i])
                        .collect::<Set<_>>()
                        .len()
                        <= 4
            })
            .collect::<Vec<_>>();
        let mut rows = Vec::new();
        for e in edges {
            rows.push((
                self.class(e)?,
                int(self.field(e, reg)?)?,
                int(self.field(e, &format!("next_{reg}"))?)?,
            ));
        }
        // Iterative deepening preserves the original cardinality and register-order tie break.
        for count in 0..=candidates.len() {
            let mut indices = (0..count).collect::<Vec<_>>();
            loop {
                let mut table = Map::new();
                if rows.iter().all(|(c, now, next)| {
                    let key = (
                        c.state,
                        indices
                            .iter()
                            .map(|&i| c.values[candidates[i]])
                            .collect::<Vec<_>>(),
                        now,
                    );
                    table.insert(key, *next).is_none_or(|old| old == *next)
                }) {
                    return Ok(Some(
                        indices
                            .iter()
                            .map(|&i| self.tracked[candidates[i]].clone())
                            .collect(),
                    ));
                }
                let Some(pos) = (0..count)
                    .rev()
                    .find(|&i| indices[i] < candidates.len() - count + i)
                else {
                    break;
                };
                indices[pos] += 1;
                for i in pos + 1..count {
                    indices[i] = indices[i - 1] + 1;
                }
            }
        }
        Ok(None)
    }
}
pub(super) fn derive(
    ctx: &Context,
    entry: &Value,
    plan: &Value,
    reset: &str,
    split: bool,
    explicit: Option<Vec<String>>,
) -> Result<Value> {
    let phase = ctx.phase()?;
    let Some(reg) = entry["semantic_source"].as_str() else {
        return Ok(json!({"status":"UNSUPPORTED","reason":"non-scalar source"}));
    };
    let bits = semantic_bits(entry)?;
    let dom = domain(phase, reg, &bits, entry)?;
    let edges = names(&dom["phase_edges"])?;
    let banks = if split {
        if edges.iter().map(String::as_str).collect::<Set<_>>()
            != Set::from(["PHEVT_RISE", "PHEVT_FALL"])
        {
            return Ok(
                json!({"status":"UNSUPPORTED_NOT_RISE_FALL","semantic_source":reg,"domain":dom}),
            );
        }
        BANKS.to_vec()
    } else {
        let [edge] = edges.as_slice() else {
            return Ok(
                json!({"status":"UNSUPPORTED_MULTI_EDGE","semantic_source":reg,"domain":dom}),
            );
        };
        vec![(edge.as_str(), "", "")]
    };
    let lp = ctx.legal_product()?;
    ctx.quotient()?;
    let ctrl = ctx.read("generated_certificates/control_factorization.json")?;
    let next = format!("next_{reg}");
    if !items(&lp["state_tuple"]).iter().any(|s| s == reg)
        || !items(&lp["edge_tuple"]).iter().any(|s| s == &next)
    {
        return Ok(json!({"status":"UNSUPPORTED_NOT_IN_LEGAL_PRODUCT","semantic_source":reg}));
    }
    let product = match Product::load(ctx, plan, &ctrl) {
        Ok(p) => p,
        Err(ControlError::MissingRegister(_)) if !split => {
            return Ok(json!({"status":"UNSUPPORTED_CONTROL_PROJECTION"}));
        }
        Err(ControlError::MissingPattern(id, pat)) if !split => {
            return Ok(json!({"status":"UNSUPPORTED_CONTROL_CLASS","class":id,"pattern":pat}));
        }
        Err(e) => return Err(e.message()),
    };
    let width = if split {
        bits.len()
    } else {
        usize::try_from(int(&entry["bits"])?).map_err(|_| "negative width")?
    };
    let mut contracts = json!({});
    let mut contexts = json!({});
    for (edge, src, dst) in banks {
        let event = *product.fields.get("event").ok_or("key:event")?;
        let erows = array(&lp["unique_edges"])?
            .iter()
            .filter(|e| e[event] == edge)
            .collect::<Vec<_>>();
        let context = if !split {
            Vec::new()
        } else if let Some(v) = &explicit {
            v.clone()
        } else {
            let Some(v) = product.context(reg, &erows)? else {
                return Ok(
                    json!({"status":"NEEDS_MORE_CONTEXT","semantic_source":reg,"edge":edge}),
                );
            };
            v
        };
        let mut widths = Map::new();
        let mut columns = Vec::new();
        let mut ctxvars = Vec::new();
        for r in &context {
            let i = product.column(r)?;
            let n = product
                .classes
                .values()
                .map(|c| c.values[i])
                .max()
                .ok_or("empty class map")?;
            let w = (u64::BITS - n.unsigned_abs().leading_zeros()).max(1) as usize;
            widths.insert(r, w);
            columns.push((i, w));
            ctxvars.extend((0..w).map(|b| format!("ctx_{r}_b{b}")));
        }
        let qvars = (0..width)
            .map(|i| {
                if split {
                    format!("{reg}_{src}_b{i}")
                } else {
                    format!("{reg}_b{i}")
                }
            })
            .collect::<Vec<_>>();
        let control = CONTROL.map(str::to_owned).to_vec();
        let vars = [control.clone(), ctxvars, qvars.clone()].concat();
        let mut spec = Map::new();
        for e in &erows {
            let c = product.class(e)?;
            let mut key = product.control_bits(c)?;
            for &(i, w) in &columns {
                key.extend(predicates::bits(c.values[i], w));
            }
            key.extend(predicates::bits(int(product.field(e, reg)?)?, width));
            let val = predicates::bits(int(product.field(e, &next)?)?, width);
            if let Some(old) = spec.insert(key.clone(), val.clone())
                && old != val
            {
                return Ok(
                    json!({"status":if split{"NEEDS_MORE_CONTEXT"}else{"NEEDS_MORE_STATE"},"semantic_source":reg,"edge":edge,"key":key,"a":old,"b":val}),
                );
            }
        }
        if !split && spec.is_empty() {
            return Ok(json!({"status":"NO_REACHABLE_EDGE","semantic_source":reg,"edge":edge}));
        }
        let dc = predicates::states(vars.len())?
            .filter(|v| !spec.contains_key(v))
            .collect::<Vec<_>>();
        let clk = ctx.event_clock(phase, edge, None)?;
        let dstq = if split {
            (0..width).map(|i| format!("{reg}_{dst}_b{i}")).collect()
        } else {
            qvars.clone()
        };
        let mut dffs = Vec::new();
        for (i, q) in dstq.iter().enumerate() {
            let ones = spec
                .iter()
                .filter(|(_, v)| v[i] != 0)
                .map(|(k, _)| k.clone())
                .collect();
            let expr = predicates::minimize(vars.clone(), ones, dc.clone())?;
            dffs.push(dff(
                q,
                if split { bits[i] } else { i as i64 },
                expr,
                &clk,
                reset,
            ));
        }
        let mut c = json!({"status":"PASS","semantic_source":reg,"interface_outputs":pins(&dstq),"combinational_outputs":{},"dffs":dffs,"reachable_truth_rows":spec.len(),"legal_transition_rows_seen":erows.len(),"dontcare_rows":dc.len()});
        if !split {
            let inputs = [control, vec![reset.into(), clk.clone()], pins(&qvars)].concat();
            c.as_object_mut().unwrap().extend(json!({"version":"bio2rtl-neutral-natural-storage-legal-product-v1","component_class":"natural_storage","semantic_bits":bits,"clock_domain":edge,"clock":clk,"control_encoding_plan":plan,"interface_inputs":inputs,"derivation":"fresh legal product + behavioral quotient control projection + mapper-selected control encoding; no physical recipe equations"}).as_object().unwrap().clone());
            return Ok(c);
        }
        let inputs = [
            vars,
            vec![reset.into(), clk],
            qvars.iter().map(|q| format!("{q}_n")).collect(),
        ]
        .concat();
        c.as_object_mut().unwrap().extend(json!({"version":"bio2rtl-neutral-phase-split-storage-contract-v1","component_class":format!("phase_split_storage_{}",edge.to_lowercase()),"source_view":src,"destination_view":dst,"context_registers":context,"context_widths":widths,"interface_inputs":inputs}).as_object().unwrap().clone());
        contracts[edge] = c;
        contexts[edge] = json!(context);
    }
    Ok(
        json!({"version":"bio2rtl-phase-split-natural-storage-v1","status":"PASS","semantic_source":reg,"bits":width,"context_by_edge":contexts,"reset_net":reset,"contracts":contracts,
        "view_contract":{"LOW":"fall_bank_Q","HIGH":"rise_bank_Q","no_combinational_phase_mux":true},"proof_note":"each edge bank transition is exact over fresh legal-product reachable rows; consumers must bind to phase-specific view"}),
    )
}
