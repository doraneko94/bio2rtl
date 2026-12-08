//! Select an admissible implementation per component using exact TR-1um cell areas.
use super::{Area, Cell, Map, Result, Set, Value, cell_area, json};
use crate::{
    cell_mapper,
    mapping_proof::liveness,
    semantic_json::{items, name},
};
use serde::Deserialize;
#[derive(Deserialize, Default)]
pub(super) struct Recipes {
    pub timescale: Option<String>,
    #[serde(default)]
    recipes: Map<String, Recipe>,
}
#[derive(Deserialize)]
struct Recipe {
    selector_sha256: Option<String>,
    #[serde(default)]
    interface_inputs: Vec<String>,
    #[serde(default)]
    cells: Vec<Cell>,
}
pub(super) struct Evidence {
    pub cells: Vec<Cell>,
    pub selections: Vec<Value>,
    pub fallback: Vec<Value>,
    pub rejected: Vec<Value>,
}
pub(super) struct Inputs<'a> {
    pub graph: &'a Value,
    pub keys: &'a Value,
    pub cache: Recipes,
    pub neutral: &'a Value,
    pub contracts: &'a [Value],
    pub liveness: &'a Value,
    pub primitive: &'a Value,
    pub area: &'a Area,
}
struct Choice {
    source: &'static str,
    cells: Vec<Cell>,
    area: f64,
}
pub(super) fn select(input: Inputs) -> Result<Evidence> {
    let mut ev = Evidence {
        cells: Vec::new(),
        selections: Vec::new(),
        fallback: Vec::new(),
        rejected: Vec::new(),
    };
    let mut misses = Vec::new();
    let mut cache = input.cache.recipes;
    let live = input
        .contracts
        .iter()
        .map(|c| Ok((name(&c["component_class"])?, c)))
        .collect::<Result<Map<_, _>>>()?;
    for (ci, n) in items(&input.graph["component_order"]).iter().enumerate() {
        let comp = name(n)?;
        let key = &input.keys[comp];
        let cached = input.neutral["contracts"]
            .get(comp)
            .cloned()
            .map(|c| liveness::prune(c, input.liveness))
            .transpose()?;
        let contract = live.get(comp).copied().or(cached.as_ref());
        let rec = cache.get_mut(comp);
        let cached_key = rec.as_ref().and_then(|r| r.selector_sha256.clone());
        let mut choices = Vec::new();
        if let Some(r) = rec
            && r.selector_sha256.as_deref() == key.as_str()
        {
            let mut hidden = Set::new();
            if let Some(c) = contract {
                let ins = items(&c["interface_inputs"])
                    .iter()
                    .map(name)
                    .collect::<Result<Set<_>>>()?;
                hidden.extend(
                    r.interface_inputs
                        .iter()
                        .filter(|n| !ins.contains(n.as_str())),
                );
            }
            if hidden.is_empty() {
                choices.push(Choice {
                    source: "physical_recipe",
                    area: cell_area(&r.cells, input.area)?,
                    cells: std::mem::take(&mut r.cells),
                });
            } else {
                ev.rejected
                    .push(json!({"component":comp,"hidden_recipe_inputs":hidden}));
            }
        }
        if let Some(c) = contract
            && c["selector_sha256"] == *key
        {
            let primitives = (!items(&c["primitives"]).is_empty()
                || !items(&c["latches"]).is_empty())
            .then_some(input.primitive);
            let cells = cell_mapper::map_cells(c, comp, &format!("fb{ci:02}"), primitives)?;
            choices.push(Choice {
                source: if live.contains_key(comp) {
                    "semantic_generated"
                } else {
                    "bootstrap_cache"
                },
                area: cell_area(&cells, input.area)?,
                cells,
            });
        }
        if choices.is_empty() {
            misses.push(json!({"component":comp,"wanted":key,"cached":cached_key,"neutral":contract.map(|c|&c["selector_sha256"])}));
            continue;
        }
        let by_area = choices
            .iter()
            .map(|c| (c.source, c.area))
            .collect::<Map<_, _>>();
        // A physical recipe enters first and wins a tie in area.
        let selected = choices
            .into_iter()
            .min_by(|x, y| x.area.total_cmp(&y.area))
            .unwrap();
        ev.selections.push(json!({"component":comp,"selector_sha256":key,"source":selected.source,"cells":selected.cells.len(),"area_um2":selected.area,"candidate_areas_um2":by_area}));
        if selected.source != "physical_recipe" {
            ev.fallback.push(json!({"component":comp,"selector_sha256":key,"cells":selected.cells.len(),"area_um2":selected.area,
            "reason":"semantic/neutral contract maps to a smaller or uniquely available exact implementation","contract_source":selected.source}));
        }
        ev.cells.extend(selected.cells);
    }
    if !misses.is_empty() {
        return Err(format!(
            "TR-1um component mapping unavailable after generic fallback: {}",
            json!(misses)
        ));
    }
    Ok(ev)
}
