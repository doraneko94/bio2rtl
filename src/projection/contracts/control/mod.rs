//! Derive bank-specific clocked control updates from proved transitions and branch predicates.
mod choice;
mod spec;
use super::*;
use super::{
    super::var,
    natural::substituted,
    sequential::{Banks, net_names, replace_nets, require_plan},
};
use crate::{
    truth_minimize::{Table, minimize},
    xschem::read_json,
};
use indexmap::IndexMap;
struct Block<'a> {
    banks: Banks,
    interface: &'a Value,
}
impl Block<'_> {
    fn dffs<'a>(&self, exprs: impl Iterator<Item = &'a Value>) -> Vec<Value> {
        [("rise",&self.banks.rise),("fall",&self.banks.fall)].into_iter()
        .flat_map(|(bank,nets)|nets.q.iter().zip(&nets.qb).map(move |(q,qb)|(bank,q,qb))).zip(exprs)
        .map(|((bank,q,qb),expr)|json!({"q":q,"qb":qb,"d_expr":expr,"clock":self.interface["banks"][bank]["clock"],"reset":self.interface["reset"],"cell":"DFFR"})).collect()
    }
}
fn role_expr(e: &Value) -> Value {
    if let Some(xs) = e.as_array()
        && let Some((op, args)) = xs.split_first()
    {
        if op == "AND" || op == "OR" {
            let terms = if args.len() == 1 && args[0].is_array() {
                items(&args[0])
            } else {
                args
            };
            return json!([op, terms.iter().map(role_expr).collect::<Vec<_>>()]);
        }
        return Value::Array(
            std::iter::once(op.clone())
                .chain(args.iter().map(role_expr))
                .collect(),
        );
    }
    e.clone()
}
struct Roles {
    helpers: IndexMap<String, Value>,
    inputs: Set<String>,
    complements: Map<String, String>,
    role_alias: Map<String, Value>,
    helper_alias: Map<String, Value>,
}
impl Roles {
    fn new(block: &Block) -> Result<Self> {
        let mut inputs = Set::new();
        let mut role_alias = Map::new();
        let mut helpers: IndexMap<String, Value> = IndexMap::new();
        let mut expressions = Map::new();
        let complements = block.banks.complements();
        let iface = block.interface;
        let roles = ["rise", "fall"]
            .into_iter()
            .flat_map(|b| items(&iface["branch_roles"][b]));
        for role in roles {
            let id = name(&role["id"])?;
            let e = if let Some(e) = role.get("expression") {
                role_expr(e)
            } else if let Some(n) = role.get("net") {
                var(name(n)?)
            } else {
                return Err(format!("branch role {id} has neither expression nor net"));
            };
            inputs.extend(net_names(&e));
            let physical = replace_nets(&e, &complements, None);
            expressions.insert(id, e);
            if physical[0] == "VAR" {
                role_alias.insert(id.into(), physical);
            } else {
                helpers.insert(id.into(), physical);
            }
        }
        let inline = |e: &Value| substituted(e, &role_alias, &mut Set::new());
        for e in helpers.values_mut() {
            *e = inline(e)?;
        }
        for h in items(&iface["helpers"]) {
            let op = h["op"].as_str().unwrap_or("AND").to_uppercase();
            if op != "AND" && op != "OR" {
                return Err(format!("unsupported neutral helper op {op}"));
            }
            let terms = strings(&h["roles"])?
                .iter()
                .map(|id| {
                    expressions
                        .get(id.as_str())
                        .cloned()
                        .ok_or_else(|| format!("unknown helper role {id}"))
                })
                .collect::<Result<Vec<_>>>()?;
            helpers.insert(name(&h["name"])?.into(), inline(&json!([op, terms]))?);
        }
        let helper_alias = helpers
            .iter()
            .filter(|(_, e)| e[0] == "VAR")
            .map(|(k, e)| (k.clone(), e.clone()))
            .collect::<Map<_, _>>();
        if !helper_alias.is_empty() {
            helpers.retain(|k, _| !helper_alias.contains_key(k));
            for e in helpers.values_mut() {
                *e = substituted(e, &helper_alias, &mut Set::new())?;
            }
        }
        Ok(Self {
            helpers,
            inputs,
            complements,
            role_alias,
            helper_alias,
        })
    }
    fn normalize(&self, raw: &Value) -> Result<Value> {
        let expr = replace_nets(
            &substituted(raw, &self.role_alias, &mut Set::new())?,
            &self.complements,
            None,
        );
        if self.helper_alias.is_empty() {
            Ok(expr)
        } else {
            Ok(replace_nets(
                &substituted(&expr, &self.helper_alias, &mut Set::new())?,
                &self.complements,
                None,
            ))
        }
    }
}
impl Context<'_> {
    pub(super) fn factorized_control(&self, plan: &Value) -> Result<Value> {
        let ctrl = self.read("generated_certificates/control_factorization.json")?;
        if ctrl["status"] != "PASS" {
            return Err("control factorization certificate not PASS".into());
        }
        require_plan(plan)?;
        let iface = self.interface_binding(Binding::Control, true)?;
        if !truthy(&iface) {
            return Err(
                "no neutral control-interface binding for this semantic control shape".into(),
            );
        }
        let banks = Banks::read(&iface)?;
        for (name, bank) in [("rise", &banks.rise), ("fall", &banks.fall)] {
            let width = int(&plan["bits"][name])?;
            if bank.q.len() as i64 != width || bank.qb.len() as i64 != width {
                return Err(format!(
                    "control binding width mismatch plan={} binding rise={} fall={}",
                    repr(&plan["bits"]),
                    banks.rise.q.len(),
                    banks.fall.q.len()
                ));
            }
        }
        let block = Block {
            interface: &iface,
            banks,
        };
        let roles = Roles::new(&block)?;
        let spec = spec::build(&ctrl, plan, &iface, &block.banks)?;
        let mut outputs = Vec::new();
        for col in &spec.columns {
            let ones = col
                .iter()
                .filter(|(_, v)| **v != 0)
                .map(|(k, _)| k.clone())
                .collect();
            let dc = predicates::states(spec.variables.len())?
                .filter(|r| !col.contains_key(r))
                .collect();
            let table = Table::new(spec.variables.clone(), ones, dc);
            let primary = minimize(table.clone())?;
            let candidates = minimize(table.with_candidates(32))?;
            let choices = items(&candidates)
                .iter()
                .map(|e| choice::Candidate::new(roles.normalize(e)?))
                .collect::<Result<Vec<_>>>()?;
            outputs.push(choice::Output {
                legacy: choice::Candidate::new(roles.normalize(&primary)?)?,
                fallback: roles.normalize(&replace_nets(&primary, &roles.complements, None))?,
                choices: choice::dedup(choices),
            });
        }
        let area = read_json::<Value>(&self.root.join("technology/tr1um_cell_area.json"))
            .unwrap_or_default();
        let (chosen, selection) =
            choice::select(&block, &outputs, &roles.helpers, &area["cell_area_um2"])?;
        let dffs = block.dffs(chosen.iter());
        let mut ins = roles.inputs.into_iter().collect::<Vec<_>>();
        ins.extend([
            name(&iface["reset"])?.into(),
            name(&iface["banks"]["rise"]["clock"])?.into(),
            name(&iface["banks"]["fall"]["clock"])?.into(),
        ]);
        let mut outs = block.banks.interface();
        ins.extend(outs.clone());
        outs.extend(roles.helpers.keys().cloned());
        let c = "phase_factorized_control";
        Ok(
            json!({"version":"bio2rtl-neutral-boolean-sequential-contract-v3-generic-control","component_class":c,"selector_sha256":self.key(c)?,"control_encoding_plan":plan,
        "neutral_interface_binding":iface,"interface_inputs":unique(ins),"interface_outputs":unique(outs),"combinational_outputs":roles.helpers,"dffs":dffs,
        "derivation":{"kind":"fresh-control-transition-relation+generic-branch-role-binding+truth-minimization","control_certificate_sha256":self.hash_file("generated_certificates/control_factorization.json")?,
        "control_encoding_plan":plan,"semantic_transition_rows_used":spec.transitions,"ambiguous_families":spec.ambiguous,"branch_roles":iface.get("branch_roles").cloned().unwrap_or_else(||json!({})),
        "semantic_register_names_used_as_selection_criteria":false,"protocol_signal_names_embedded_in_lowering_code":false,"joint_minimum_cover_selection":selection}}),
        )
    }
}
