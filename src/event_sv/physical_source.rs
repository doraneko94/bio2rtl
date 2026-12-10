//! Read the physical storage annotation and retained semantic writes used by downstream RTL passes.
use super::*;
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

pub(crate) struct StorageComment {
    pub span: Range<usize>,
    pub original: i64,
    pub current: i64,
}

pub(crate) fn storage_comment(source: &str, original: Option<i64>) -> Option<StorageComment> {
    static PLAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"// Physical storage plan: (\d+) -> (\d+) bits[^\n]*").unwrap()
    });
    PLAN.captures_iter(source).find_map(|c| {
        let n = c[1].parse().ok()?;
        if original.is_some_and(|expected| expected != n) {
            return None;
        }
        Some(StorageComment {
            span: c.get(0)?.range(),
            original: n,
            current: c[2].parse().ok()?,
        })
    })
}

pub(crate) fn physical_writes(ir: &Value) -> Result<Vec<&Value>> {
    let plan = array(&ir["storage_optimization"]["register_storage"])?
        .iter()
        .map(|r| Ok((name(&r["register"])?, name(&r["storage_kind"])?)))
        .collect::<Result<Map<_, _>>>()?;
    let mut rules = Vec::new();
    for r in array(&ir["update_rules"])?
        .iter()
        .filter(|r| truthy(&r["materialize"]))
    {
        let target = name(&r["target"])?;
        let kind = plan
            .get(target)
            .ok_or_else(|| format!("missing storage for {target}"))?;
        if !matches!(*kind, "CONST" | "DERIVED_EXPR" | "PHASE_LOCAL_ELIDED") {
            rules.push(r);
        }
    }
    Ok(rules)
}
