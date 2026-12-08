//! Interpret current and legacy legal-product edge tuples from recovered phase topology.
use super::{Map, Result, Value, int, name};
use crate::{semantic_json::names, semantic_literal::repr};

pub(crate) struct EdgeSchema {
    pub(crate) fields: Map<String, usize>,
    levels: Map<String, &'static str>,
    sampled_next: std::collections::BTreeSet<String>,
    pub(crate) data: Option<(usize, usize)>,
    sample: Option<usize>,
}
impl EdgeSchema {
    pub(crate) fn new(product: &Value) -> Result<Self> {
        let fields: Map<_, _> = names(&product["edge_tuple"])?
            .into_iter()
            .enumerate()
            .map(|(i, n)| (n, i))
            .collect();
        let mut levels = Map::from([("H".into(), "H"), ("L".into(), "L")]);
        let mut sampled_next = std::collections::BTreeSet::from(["PHEVT_RISE".into()]);
        if let Some(events) = product["topology"]["phase_events"].as_object() {
            let mut reverse = Map::new();
            for (raw, ev) in events {
                let key = raw
                    .parse::<i64>()
                    .map_or_else(|_| raw.clone(), |i| i.to_string());
                let ev = name(ev)?;
                reverse.insert(ev, key.clone());
                if let Some(label) = match ev {
                    "PHEVT_RISE" => Some("L"),
                    "PHEVT_FALL" => Some("H"),
                    _ => None,
                } {
                    levels.insert(key, label);
                }
            }
            sampled_next.extend(
                reverse
                    .into_iter()
                    .filter(|(_, key)| levels.get(key) == Some(&"L"))
                    .map(|(ev, _)| ev.to_owned()),
            );
        }
        let data = [
            ("data", "next_data"),
            ("sampled_data", "next_sampled_data"),
            ("sda", "next_sda"),
        ]
        .into_iter()
        .find_map(|(a, b)| Some((*fields.get(a)?, *fields.get(b)?)));
        let sample = fields
            .get("event_sample")
            .or_else(|| fields.get("event_sda"))
            .copied();
        Ok(Self {
            fields,
            levels,
            sampled_next,
            data,
            sample,
        })
    }
    pub(crate) fn index(&self, k: &str) -> Result<usize> {
        self.fields
            .get(k)
            .copied()
            .ok_or_else(|| format!("missing legal edge field {k}"))
    }
    pub(crate) fn phase(&self, raw: &Value) -> Result<&'static str> {
        let key = int(raw)
            .map(|i| i.to_string())
            .or_else(|_| name(raw).map(str::to_owned))?;
        self.levels.get(&key).copied().ok_or_else(|| {
            format!(
                "legal product phase value {} cannot be classified from topology",
                repr(raw)
            )
        })
    }
    pub(crate) fn sample(&self, e: &Value, ev: &str) -> Result<i64> {
        self.sample
            .or_else(|| {
                self.data
                    .map(|(a, b)| if self.sampled_next.contains(ev) { b } else { a })
            })
            .map_or(Ok(0), |i| int(&e[i]))
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FieldQuery {
    EdgeIndex,
    StateIndex,
    Levels,
    Phase,
    Data,
    Busy,
    Counter,
    Sample,
    Scalars,
}

#[derive(serde::Deserialize)]
pub(crate) struct Query {
    kind: FieldQuery,
    product: Value,
    raw: Option<Value>,
    edge: Option<Value>,
    indices: Option<Map<String, usize>>,
}

pub(crate) fn inspect(q: Query) -> Result<Value> {
    use serde_json::json;
    let schema = EdgeSchema::new(&q.product)?;
    let fields = names(&q.product["edge_tuple"])?;
    let pair = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .find(|(a, b)| schema.fields.contains_key(*a) && schema.fields.contains_key(*b))
            .map_or(json!([null, null]), |p| json!(p))
    };
    Ok(match q.kind {
        FieldQuery::EdgeIndex => json!(schema.fields),
        FieldQuery::StateIndex => json!(
            names(&q.product["state_tuple"])?
                .into_iter()
                .enumerate()
                .map(|(i, n)| (n, i))
                .collect::<Map<_, _>>()
        ),
        FieldQuery::Levels => json!(
            schema
                .levels
                .iter()
                .map(|(key, level)| (
                    key.parse::<i64>().map_or_else(|_| json!(key), |v| json!(v)),
                    level
                ))
                .collect::<Vec<_>>()
        ),
        FieldQuery::Phase => json!(schema.phase(q.raw.as_ref().unwrap_or(&Value::Null))?),
        FieldQuery::Data => schema
            .data
            .map_or(json!([null, null]), |(a, b)| json!([fields[a], fields[b]])),
        FieldQuery::Busy => pair(&[("busy", "next_busy")]),
        FieldQuery::Counter => pair(&[
            ("shared_counter", "next_shared_counter"),
            ("PCOUNT", "next_PCOUNT"),
        ]),
        FieldQuery::Scalars => json!(
            fields
                .into_iter()
                .filter(|s| !s.starts_with("next_")
                    && !matches!(
                        s.as_str(),
                        "class" | "phase" | "event" | "event_sample" | "event_sda"
                    ))
                .collect::<Vec<_>>()
        ),
        FieldQuery::Sample => {
            let e = q.edge.ok_or("missing edge")?;
            let indices = q
                .indices
                .as_ref()
                .filter(|m| !m.is_empty())
                .unwrap_or(&schema.fields);
            let field = |name: &str| -> Result<&Value> {
                let idx = indices.get(name).ok_or_else(|| format!("key:{name}"))?;
                e.get(*idx)
                    .ok_or_else(|| "edge index out of range".to_owned())
            };
            if let Some(i) = indices
                .get("event_sample")
                .or_else(|| indices.get("event_sda"))
            {
                json!(int(&e[*i])?)
            } else if let Some((a, b)) = schema.data {
                let event = name(field("event")?)?;
                let mut high = event == "PHEVT_RISE";
                if !high
                    && let Some(events) = q.product["topology"]["phase_events"].as_object()
                    && let Some((raw, _)) = events.iter().rfind(|(_, v)| *v == event)
                {
                    high = schema.phase(&json!(raw))? == "L";
                }
                json!(int(field(&fields[if high { b } else { a }])?)?)
            } else {
                json!(0)
            }
        }
    })
}
