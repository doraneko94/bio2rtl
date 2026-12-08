//! Enumerate the source classes and their multiplicities in each diagnostic model.
use super::{Map, Result, Set, Value, array, int, items, name, names};
use serde_json::json;
use std::collections::VecDeque;

pub(crate) struct Domain {
    pub sources: Map<String, Map<i64, usize>>,
    pub states: usize,
    pub classes: usize,
    pub edges: usize,
    pub version: Option<Value>,
}

impl Domain {
    pub fn external(legal: &Value) -> Result<Self> {
        if legal["proof_result"] != "PASS" {
            return Err("FAIL legal product is not PASS".into());
        }
        let columns = names(&legal["edge_tuple"])?;
        let event = columns.iter().rposition(|n| n == "event");
        let class = columns.iter().rposition(|n| n == "class");
        let edges = array(&legal["edges"])?;
        let mut sources = Map::<String, Map<i64, usize>>::new();
        let mut classes = Set::new();
        for row in edges {
            let code = int(&row[class.ok_or("missing legal edge column class")?])?;
            classes.insert(code);
            sources
                .entry(name(&row[event.ok_or("missing legal edge column event")?])?.into())
                .or_default()
                .insert(code, 1);
        }
        Ok(Self {
            sources,
            states: items(&legal["states"]).len(),
            classes: classes.len(),
            edges: edges.len(),
            version: Some(legal["version"].clone()),
        })
    }

    // The first diagnostic sampled SCL and SDA. Each reachable (class, phase, SDA)
    // contributes once per event, even when several successors share its class.
    pub fn sampled(table: &Value) -> Result<Self> {
        let reset = int(&table["reset_code"])?;
        let rows = table["rows"]
            .as_object()
            .ok_or("missing direct table rows")?;
        let rows = rows
            .iter()
            .map(|(s, r)| {
                s.parse::<i64>()
                    .map(|id| (id, r))
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<Map<_, _>>>()?;
        let first = (reset, true, true);
        let mut queue = VecDeque::from([first]);
        let mut seen = Set::from([first]);
        let mut sources = Map::<String, Map<i64, usize>>::new();
        let mut successors = Map::new();
        let mut edges = 0;
        while let Some((code, high, data)) = queue.pop_front() {
            let changes = if high {
                [
                    ("PHEVT_FALL", false, data),
                    (if data { "HEVT001" } else { "HEVT002" }, true, !data),
                ]
            } else {
                [("PHEVT_RISE", true, false), ("PHEVT_RISE", true, true)]
            };
            let mut last_event = None;
            for (event, next_phase, next_data) in changes {
                if last_event != Some(event) {
                    *sources
                        .entry(event.into())
                        .or_default()
                        .entry(code)
                        .or_default() += 1;
                    last_event = Some(event);
                }
                let next = match successors.entry((code, event)) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        let mut next = Set::new();
                        if let Some(row) = rows.get(&code) {
                            for branch in items(&row[event]) {
                                for dest in items(&branch["next_map"]) {
                                    next.insert(int(&dest["code"])?);
                                }
                            }
                        }
                        if next.is_empty() {
                            next.insert(code);
                        }
                        entry.insert(next)
                    }
                };
                edges += next.len();
                for &n in next.iter() {
                    let state = (n, next_phase, next_data);
                    if seen.insert(state) {
                        queue.push_back(state);
                    }
                }
            }
        }
        Ok(Self {
            sources,
            states: seen.len(),
            classes: seen.iter().map(|s| s.0).collect::<Set<_>>().len(),
            edges,
            version: None,
        })
    }

    pub fn summary(&self) -> Value {
        let mut result = json!({"edges":self.edges,"reachable_classes":self.classes,"by_event":
            self.sources.iter().map(|(event, counts)| (event,counts.values().sum::<usize>())).collect::<Map<_,_>>()});
        if let Some(version) = &self.version {
            result["version"] = version.clone();
            result["states"] = json!(self.states);
        } else {
            result["reachable_triples"] = json!(self.states);
        }
        result
    }
}
