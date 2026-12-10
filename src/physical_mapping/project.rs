//! Resolve the control encoding and map a prepared architecture to the standard-cell library.
use super::*;
use crate::{component_graph, recipe_keys, semantic_json::ints};
pub(crate) fn encoding(
    root: &Path,
    recipes: &Value,
    neutral: &Value,
    keys: &Value,
) -> Result<Value> {
    let component = "phase_factorized_control";
    let wanted = &keys[component];
    if wanted.is_null() {
        return Ok(
            json!({"version":"bio2rtl-no-factorized-control-v1","rise_component_codes":[],"fall_component_codes":[],"bits":{"rise":0,"fall":0},"source":"no factorized control component is applicable","resolved_from":"not_applicable"}),
        );
    }
    let mut plan = recipe_keys::encoding_plan(root)?;
    if truthy(&plan) {
        plan["resolved_from"] = json!("control_encoding_plan_cache");
        return Ok(plan);
    }
    for (entry, source) in [
        (&recipes["recipes"][component], "physical_control_recipe"),
        (&neutral["contracts"][component], "neutral_control_contract"),
    ] {
        if entry["selector_sha256"] == *wanted && truthy(&entry["control_encoding_plan"]) {
            let mut plan = entry["control_encoding_plan"].clone();
            plan["resolved_from"] = json!(source);
            return Ok(plan);
        }
    }
    let ctrl: Value =
        read_json(&root.join("build/generated_certificates/control_factorization.json"))?;
    Ok(
        json!({"version":"bio2rtl-control-physical-encoding-plan-v1-canonical-fallback","rise_component_codes":ints(&ctrl["rise_component_codes"])?,"fall_component_codes":ints(&ctrl["fall_component_codes"])?,
    "bits":{"rise":int(&ctrl["rise_clocked_bits"])?,"fall":int(&ctrl["fall_clocked_bits"])?},"source":"canonical semantic component-code assignment; used only when no mapped control plan exists","resolved_from":"canonical_semantic_fallback"}),
    )
}
#[derive(Deserialize)]
pub(crate) struct Project {
    pub root: PathBuf,
    pub config: PathBuf,
    pub recipe_cache: Option<PathBuf>,
    pub neutral_cache: Option<PathBuf>,
}
pub(crate) fn compile(p: Project, architecture: Value) -> Result<Value> {
    if items(&architecture["physical_state"])
        .iter()
        .any(|s| truthy(&s["requires_phase_split_realization"]))
    {
        return super::direct::compile(&p.root, &p.config, &architecture);
    }
    let tech = p.root.join("technology");
    let path = |arg: Option<PathBuf>, env: &str, file: &str| {
        arg.or_else(|| std::env::var_os(env).map(|v| p.root.join(v)))
            .unwrap_or_else(|| tech.join(file))
    };
    let recipe_cache = path(
        p.recipe_cache,
        "BIO2RTL_RECIPE_CACHE",
        "tr1um_component_recipe_cache_v1.json",
    );
    let neutral_cache = path(
        p.neutral_cache,
        "BIO2RTL_NEUTRAL_CONTRACT_CACHE",
        "neutral_component_contract_cache_v1.json",
    );
    let recipes: Value = read_json(&recipe_cache)?;
    let neutral = if neutral_cache.exists() {
        read_json(&neutral_cache)?
    } else {
        Value::Null
    };
    let keys = recipe_keys::components(&p.root, &p.config)?;
    let encoding_plan = encoding(&p.root, &recipes, &neutral, &keys)?;
    crate::projection::generate_contracts(&p.root, &p.config, &encoding_plan)?;
    let graph = component_graph::emit(&p.root, &p.config)?;
    let cache = serde_json::from_value(recipes).map_err(|e| e.to_string())?;
    finish_with(
        Job {
            root: p.root,
            config: p.config,
            architecture,
            recipe_cache,
            neutral_cache,
            encoding_plan,
            graph,
            keys,
        },
        cache,
        neutral,
    )
}
