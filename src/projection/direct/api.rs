//! Evaluate individual Phase40 words with a caller's explicit storage and event bindings.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Query {
    phase: Value,
    event: String,
    #[serde(default)]
    bindings: Vec<(String, i64, Value)>,
    gpio: Option<Vec<Value>>,
    scheduler: Option<Map<String, Value>>,
    #[serde(flatten)]
    action: Action,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Action {
    Context,
    Prepare,
    Register { register: String },
    Expression { expression: Value },
    Predicate { predicate: String },
}

pub(crate) fn evaluate(ctx: &Context, q: Query) -> Result<Value> {
    let active = if let (Some(gpio), Some(scheduler)) = (q.gpio, q.scheduler) {
        let mut word = word::constant(0);
        for (dst, src) in word.iter_mut().zip(gpio) {
            *dst = Expr::parse(&src)?;
        }
        Event {
            gpio: word,
            scheduler: scheduler
                .into_iter()
                .map(|(k, v)| Ok((k, Expr::parse(&v)?)))
                .collect::<Result<_>>()?,
        }
    } else {
        Event::new(ctx, &q.phase, &q.event)?
    };
    if matches!(q.action, Action::Context) {
        return Ok(json!([
            active.gpio.each_ref().map(Expr::json),
            active
                .scheduler
                .iter()
                .map(|(k, v)| (k, v.json()))
                .collect::<Map<_, _>>()
        ]));
    }
    let bindings = q
        .bindings
        .into_iter()
        .map(|(reg, bit, value)| Ok(((reg, bit), binding(&value)?)))
        .collect::<Result<_>>()?;
    let mut lower = Lowerer::with_event(&q.phase, &q.event, bindings, active)?;
    Ok(match q.action {
        Action::Prepare => {
            json!({"storage":lower.storage,"pbasis":lower.predicates,"alias":lower.aliases})
        }
        Action::Register { register } => {
            json!(lower.register(&register)?.each_ref().map(Expr::json))
        }
        Action::Expression { expression } => {
            json!(lower.expr(&expression)?.each_ref().map(Expr::json))
        }
        Action::Predicate { predicate } => lower.basis(&predicate)?.json(),
        Action::Context => unreachable!(),
    })
}

/// Standalone callers can identify inapplicable domains before a full project is available.
pub(crate) fn standalone(
    phase: &Value,
    entry: &Value,
    architecture: Option<&Value>,
) -> Result<Value> {
    fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value> {
        v.get(key).ok_or_else(|| format!("key:{key}"))
    }
    let source = |v: &Value| {
        v.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| crate::semantic_literal::repr(v))
    };
    let reg = source(field(entry, "semantic_source")?);
    if architecture.is_none()
        && items(&field(entry, "natural_update_domain")?["phase_edges"]).len() != 1
    {
        return Ok(json!({"status":"UNSUPPORTED_MULTI_EDGE","semantic_source":reg}));
    }
    let rows = items(field(
        field(phase, "storage_optimization")?,
        "register_storage",
    )?);
    let mut found = false;
    for row in rows {
        if field(row, "register")? == &reg {
            found = true;
            break;
        }
    }
    if !found {
        return Err(format!("missing storage row {reg}"));
    }
    let mode = if let Some(arch) = architecture {
        let mut regs = Set::new();
        for row in rows {
            regs.insert(source(field(row, "register")?));
        }
        for row in items(&arch["physical_state"]) {
            if truthy(&row["requires_phase_split_realization"]) {
                let r = source(field(row, "semantic_source")?);
                if !regs.contains(&r) {
                    return Err(format!("key:{r}"));
                }
            }
        }
        "phase-split"
    } else {
        "single-edge"
    };
    Err(format!(
        "standalone direct {mode} lowering requires project context; use the production no-cert builder"
    ))
}
