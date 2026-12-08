//! Identify generated certificates by their proof schema and bind them to their contents.
use crate::{file_hash::sha256, xschem::read_json};
use regex::Regex;
use serde_json::{Value, json};
use std::{collections::BTreeMap, ffi::OsStr, fs, path::Path, sync::LazyLock};

const SCHEMAS: [&str; 10] = [
    "control_factorization",
    "shift_quotient",
    "shared_counter",
    "observation_snapshot",
    "oe_recurrence",
    "storage_relations",
    "canonical_elimination",
    "observation_local_bit_elimination",
    "shared_counter_sync_exit",
    "shared_counter_terminal_hold",
];

static NONZERO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*1\s+iff\s+([A-Za-z_][A-Za-z0-9_]*)\s*!=\s*0\s*$",
    )
    .unwrap()
});

pub(super) fn nonzero(cert: &Value) -> Result<Option<(String, String)>, String> {
    let mut relation = None;
    if let Some(map) = cert.as_object() {
        for item in map.values() {
            if item["status"] != "PASS"
                || item["counterexamples"]
                    .as_array()
                    .is_some_and(|v| !v.is_empty())
            {
                continue;
            }
            if let Some(m) = item["relation"].as_str().and_then(|s| NONZERO.captures(s)) {
                if relation.is_some() {
                    return Err("ambiguous derived NONZERO relations".into());
                }
                relation = Some((m[1].into(), m[2].into()));
            }
        }
    }
    Ok(relation)
}

fn schema(d: &Value) -> Result<Option<&'static str>, String> {
    let has = |ks: &[&str]| ks.iter().all(|&k| d.get(k).is_some());
    let pass = d["status"] == "PASS";
    Ok(
        if pass
            && has(&[
                "total_ff_bits",
                "rise_clocked_bits",
                "fall_clocked_bits",
                "state_rows",
            ])
        {
            Some(SCHEMAS[0])
        } else if pass
            && has(&[
                "quotient_state_count",
                "shift_transition",
                "shift_quotient_well_defined",
            ])
        {
            Some(SCHEMAS[1])
        } else if pass
            && has(&["representation", "lifted_transition_checks"])
            && (has(&["readpoints_by_source"]) || has(&["p06_readpoints", "p10_readpoints"]))
        {
            Some(SCHEMAS[2])
        } else if pass
            && has(&["coverage_ok", "claims", "tx_read_states"])
            && (has(&["load_edges_by_selector"]) || has(&["load_edges_by_p12"]))
        {
            Some(SCHEMAS[3])
        } else if pass && has(&["natural_recurrence", "fall_source_points", "checks"]) {
            Some(SCHEMAS[4])
        } else if pass && has(&["gpio_mirror_fusion", "relation_sha256"]) && nonzero(d)?.is_some() {
            Some(SCHEMAS[5])
        } else if pass && d["result"]["classification"] == "PASS_CANONICAL_ELIMINATION" {
            Some(SCHEMAS[6])
        } else if d["results"].as_array().is_some_and(|a| {
            a.iter()
                .any(|r| r["classification"] == "PASS_OBSERVATION_LOCAL_BIT_ELIMINATION")
        }) {
            Some(SCHEMAS[7])
        } else if pass && has(&["stale_pc_non7_counterexamples", "tx_exit_low_class_phase"]) {
            Some(SCHEMAS[8])
        } else if pass
            && has(&[
                "mismatch_hold_failures",
                "mismatch_lifted_cases",
                "physical_consequence",
            ])
        {
            Some(SCHEMAS[9])
        } else {
            None
        },
    )
}

#[derive(Default)]
pub(super) struct Catalog {
    pub found: BTreeMap<String, Value>,
    pub audit: Vec<Value>,
}
pub(super) fn discover(dir: &Path) -> Result<Catalog, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Catalog::default());
        }
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    let mut paths = entries
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    paths.sort();
    let mut found = BTreeMap::new();
    let mut audit = Vec::new();
    for p in paths {
        if p.extension().is_none_or(|s| s != "json") {
            continue;
        }
        let d: Value = read_json(&p)?;
        if let Some(kind) = schema(&d)? {
            if found.contains_key(kind) {
                return Err(format!(
                    "duplicate certificate schema {kind}: {}",
                    p.display()
                ));
            }
            audit.push(json!({"kind":kind,"path":p.file_name().and_then(OsStr::to_str),"sha256":sha256(&p).map_err(|e|e.to_string())?,"version":d["version"]}));
            found.insert(kind.into(), d);
        }
    }
    Ok(Catalog { found, audit })
}
