//! Joint Boolean synthesis across the boundaries of the recovered components.
use super::{Area, Cell, Map, Result, Set, Value, audit, json};
use crate::{
    cell_mapper,
    semantic_json::{items, name},
};
use serde::Serialize;

pub(super) struct Candidate {
    pub cells: Vec<Cell>,
    pub area: f64,
    pub audit: Value,
    pub evidence: Value,
}
impl Candidate {
    pub fn json(&self) -> Value {
        let mut v = self.evidence.clone();
        v["cells"] = json!(self.cells);
        v["area_um2"] = json!(self.area);
        v["connectivity_audit"] = self.audit.clone();
        v
    }
}
type Producers<'a> = Map<&'a str, Set<&'a str>>;

pub(super) fn merge_contracts(contracts: &[Value]) -> Result<(Value, Producers<'_>, Vec<&str>)> {
    let merged = crate::mapping_proof::merge(contracts)?;
    let mut owners: Map<&str, Set<&str>> = Map::new();
    let mut comps = Vec::new();
    let mut complements = Map::new();
    for c in contracts {
        let comp = name(&c["component_class"])?;
        comps.push(comp);
        if let Some(outputs) = c["combinational_outputs"].as_object() {
            for n in outputs.keys() {
                owners.entry(n).or_default().insert(comp);
            }
        }
        for s in items(&c["dffs"]).iter().chain(items(&c["latches"])) {
            let q = name(&s["q"])?;
            let qb = name(&s["qb"])?;
            for (a, b) in [(q, qb), (qb, q)] {
                owners.entry(a).or_default().insert(comp);
                complements.insert(a, b);
            }
        }
        for p in items(&c["primitives"]) {
            owners.entry(name(&p["output"])?).or_default().insert(comp);
        }
    }
    comps.sort();
    let contract = json!({"component_class":"global_semantic_core","interface_inputs":merged.inputs,"interface_outputs":merged.outputs,"combinational_outputs":merged.comb,
        "dffs":merged.dffs,"primitives":merged.prims,"latches":merged.latches,"complements":complements});
    Ok((contract, owners, comps))
}

pub(super) fn map(
    contracts: &[Value],
    live: &Value,
    graph: &Value,
    area: &Area,
    primitives: &Value,
) -> Result<Candidate> {
    let (contract, owners, comps) = merge_contracts(contracts)?;
    let graph_inputs = audit::ports(graph, "input")?;
    if contract["interface_inputs"] != json!(graph_inputs) {
        return Err(format!(
            "global semantic external input mismatch contract={} graph={}",
            crate::semantic_literal::repr(&contract["interface_inputs"]),
            crate::semantic_literal::repr(&json!(graph_inputs))
        ));
    }
    let cells = cell_mapper::map_cells(&contract, "global_semantic_core", "gbl", Some(primitives))?;
    let outputs = items(&graph["ports"])
        .iter()
        .filter(|p| p["direction"] == "output")
        .map(|p| name(&p["name"]).map(str::to_owned))
        .collect::<Result<Vec<_>>>()?;
    let audit = audit::connectivity(&cells, &graph_inputs, &outputs, &graph["assignments"])?;
    let cost = super::cell_area(&cells, area)?;
    let evidence = json!({"version":"bio2rtl-global-semantic-map-candidate-v2","status":audit["status"],"assignments":graph["assignments"],"cell_count":cells.len(),
        "contract":contract,"producer_owners":owners,"semantic_liveness":live,"source_components":comps,"component_local_helper_nets_not_assumed_free":true});
    Ok(Candidate {
        cells,
        area: cost,
        audit,
        evidence,
    })
}
/// Keep the mapper's chosen port order in the result returned to legacy Verilog writers.
#[derive(Serialize)]
pub(crate) struct OrderedCandidate {
    cells: Vec<Cell>,
    #[serde(flatten)]
    fields: Value,
}
impl From<Candidate> for OrderedCandidate {
    fn from(c: Candidate) -> Self {
        let mut fields = c.evidence;
        fields["area_um2"] = json!(c.area);
        fields["connectivity_audit"] = c.audit;
        Self {
            cells: c.cells,
            fields,
        }
    }
}
