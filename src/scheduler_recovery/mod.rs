//! Recover the event scheduler, register layout, and startup contract from frontend reports.
mod startup;
use crate::event_relation::write_json;
use crate::semantic_json::{int, items, name};
use crate::xschem::read_json;
use clap::Parser;
use regex::Regex;
use serde_json::{Value, json};
use startup::Startup;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::{ffi::OsString, fs, path::PathBuf};
type Result<T> = std::result::Result<T, String>;

fn sources<'a>(reports: &'a [Value], field: &str) -> Result<indexmap::IndexSet<(&'a str, u32)>> {
    reports
        .iter()
        .map(|v| {
            Ok((
                name(&v[field])?,
                u32::try_from(int(&v["gpio_bit"])?).map_err(|_| "invalid GPIO bit")?,
            ))
        })
        .collect()
}
fn source_encoding(roles: &[Value], source: &str, bit: u32) -> Result<u32> {
    if let Some(r) = roles.iter().find(|r| r["name"] == source) {
        for e in items(&r["nonself_unique"]) {
            if e[0] != "OP" || e[1] != "AND" {
                continue;
            }
            let args = items(&e[2]);
            if let Some(c) = args.iter().find(|a| a[0] == "CONST")
                && args.iter().any(|a| {
                    matches!(
                        a[0].as_str(),
                        Some("GPIO_SAMPLE" | "GPIO_INPUT" | "GPIO_VALUE")
                    )
                })
                && crate::event_dependencies::word(&c[1])?
                    .checked_shr(bit)
                    .unwrap_or(0)
                    & 1
                    != 0
            {
                return Ok(1 << bit);
            }
        }
    }
    Ok(1)
}
fn entry_constant(role: &Value) -> Result<Option<i64>> {
    let mut constants = Vec::new();
    for inc in items(&role["incoming"]) {
        if let Some([pred, expr]) = inc.as_array().map(Vec::as_slice)
            && expr[0] == "CONST"
        {
            constants.push((int(pred)?, int(&expr[1])?));
        }
    }
    let mut zero = constants.iter().filter(|(pred, _)| *pred == 0);
    if let Some((_, v)) = zero.next()
        && zero.next().is_none()
    {
        return Ok(Some(*v));
    }
    Ok(match constants.as_slice() {
        [(_, v)] => Some(*v),
        _ => None,
    })
}
fn register(id: &str, kind: &str, src: &str, reset: i64, width: i64) -> Value {
    json!({"id":id,"kind":kind,"provenance":src,"reset":["CONST",reset],"width":width})
}
fn recover(
    fse: &Value,
    state: &Value,
    roles: &Value,
    canonical: &Value,
    polling: &Value,
    mut start: Startup,
) -> Result<Value> {
    let edges = items(&canonical["canonical_events"]);
    let polling = items(&polling["rows"]);
    let roles = items(&roles["rows"]);
    let history = sources(edges, "latch")?;
    let phases = sources(polling, "state")?;
    if polling.is_empty() {
        start.wait = None;
    } else if start.wait.is_none() {
        return Err("missing GPIO startup wait contract".into());
    }
    let mut owned = Vec::new();
    for (i, &(src, bit)) in history.iter().enumerate() {
        let init = if let Some(wait) = &start.wait {
            wait.required_level(bit)
                .ok_or_else(|| format!("startup predicate does not determine GPIO bit {bit}"))?
        } else {
            let raw = [
                format!("r_{src}"),
                format!("sem_{src}_storage"),
                format!("sem_{src}"),
            ]
            .iter()
            .find_map(|s| start.resets.get(s))
            .copied()
            .unwrap_or(0);
            u32::from(raw == 1)
        };
        let mut r = json!({"exposed_to_controller":true,"id":format!("H{i:02}"),"initial_value":["CONST",init],"input_bit":bit,
            "maintenance":"CAPTURE_GPIO_INPUT","role":"EDGE_HISTORY_AUX","source":src});
        let enc = source_encoding(roles, src, bit)?;
        if enc != 1 {
            r["source_one_value"] = json!(enc);
        }
        owned.push(r);
    }
    let mut phase_ids = Map::new();
    for (i, &(src, bit)) in phases.iter().enumerate() {
        let id = format!("PH{i:02}");
        phase_ids.insert((src, bit), id.clone());
        let init = start
            .wait
            .as_ref()
            .and_then(|w| w.required_level(bit))
            .unwrap_or(0);
        owned.push(json!({"exposed_to_controller":false,"id":id,"initial_value":["CONST",init],"input_bit":bit,
            "maintenance":"EVENT_PHASE_AUTOMATON","role":"POLLING_PHASE_AUTOMATON","source":src}));
    }
    let mut detectors = Vec::new();
    let mut canonical_ids = Set::new();
    let qualifier = Regex::new(r"^GPIO@[^\[]+\[(\d+)\]=(0|1)$").unwrap();
    for ce in edges {
        let eid = name(&ce["event_id"])?;
        canonical_ids.insert(eid);
        let mut quals = Vec::new();
        for q in items(&ce["qualifiers"]) {
            let m = qualifier
                .captures(name(q)?)
                .ok_or_else(|| format!("unsupported canonical-event qualifier {q}"))?;
            let bit: u32 = m[1].parse().map_err(|_| "invalid GPIO qualifier bit")?;
            quals.push(json!({"bit":bit,"level":u8::from(&m[2]=="1"),"source":"GPIO_INPUT"}));
        }
        detectors.push(
            json!({"edge":name(&ce["edge"])?,"event_id":eid,"input_bit":int(&ce["gpio_bit"])?,
            "kind":"QUALIFIED_INPUT_EDGE","qualifiers":quals,"software_source_removed":true}),
        );
    }
    let mut ids = Set::new();
    let mut counts = Map::<String, usize>::new();
    for tr in items(&fse["transition_rows"]) {
        let mut events: Vec<_> = items(&tr["events"])
            .iter()
            .map(name)
            .collect::<Result<_>>()?;
        events.sort();
        ids.extend(events.iter().copied());
        *counts
            .entry(if events.is_empty() {
                "EVENT_FREE".into()
            } else {
                events.join("+")
            })
            .or_default() += 1;
    }
    let poll_ids: Vec<_> = ids.difference(&canonical_ids).copied().collect();
    for pr in polling {
        let bit = u32::try_from(int(&pr["gpio_bit"])?).map_err(|_| "invalid polling bit")?;
        let id = &phase_ids[&(name(&pr["state"])?, bit)];
        for (edge, from, to) in [("RISE", 0, 1), ("FALL", 1, 0)] {
            let mut choices = poll_ids.iter().filter(|s| s.to_uppercase().contains(edge));
            let event = choices
                .next()
                .filter(|_| choices.next().is_none())
                .ok_or_else(|| {
                    format!("cannot uniquely identify polling {edge} event from {poll_ids:?}")
                })?;
            detectors.push(json!({"edge":edge,"event_id":event,"input_bit":bit,"kind":"POLLING_PHASE_COMPLETION",
                "phase_after":to,"phase_before":from,"phase_state":id,"qualifiers":[],"software_source_removed":true}));
        }
    }
    let history_names: Set<_> = history.iter().map(|(s, _)| *s).collect();
    let phase_names: Set<_> = phases.iter().map(|(s, _)| *s).collect();
    let mut arch = Vec::new();
    for r in items(&state["families"]) {
        let src = name(&r["family"])?;
        if !history_names.contains(src) {
            let id = format!("P{:02}", arch.len());
            arch.push(register(
                &id,
                "PHYSICAL",
                src,
                *start.resets.get(&format!("r_{src}")).unwrap_or(&0),
                int(&r["width"])?,
            ));
        }
    }
    let mut si = 0;
    for r in roles {
        let src = name(&r["name"])?;
        if phase_names.contains(src) || history_names.contains(src) {
            continue;
        }
        let reset = entry_constant(r)?
            .or_else(|| {
                start
                    .resets
                    .get(&format!("sem_{src}_storage"))
                    .or(start.resets.get(&format!("sem_{src}")))
                    .copied()
            })
            .unwrap_or(0);
        arch.push(register(
            &format!("S{si:02}"),
            "SEMANTIC",
            src,
            reset,
            *start.widths.get(src).unwrap_or(&1),
        ));
        si += 1;
    }
    let [mask, data, dir] = start.gpio;
    arch.push(register("G_DATA", "GPIO", "gpio_data", i64::from(data), 32));
    arch.push(register(
        "G_DIR",
        "GPIO",
        "gpio_direction",
        i64::from(dir),
        32,
    ));
    let inits = arch
        .iter()
        .map(|r| json!({"register":r["id"],"value":r["reset"]}))
        .collect::<Vec<_>>();
    let predicate = |pol| {
        start.wait.as_ref().map_or_else(
            || json!([]),
            |w| json!([[{"expression":w.expression(),"polarity":pol}]]),
        )
    };
    let startup = json!({"gpio_mask_constant":mask,"register_values":inits,"startup_run_predicates":predicate(false),"startup_wait_predicates":predicate(true)});
    let mut sorted: Vec<_> = counts.into_iter().collect();
    sorted.sort_by_key(|(n, _)| n != "EVENT_FREE");
    let detector_ids = detectors
        .iter()
        .map(|d| name(&d["event_id"]))
        .collect::<Result<Vec<_>>>()?;
    let mut classes = Vec::new();
    for (e, n) in sorted {
        let free = e == "EVENT_FREE";
        let required: Vec<_> = if free { vec![] } else { e.split('+').collect() };
        let mut forbidden: Vec<_> = detector_ids
            .iter()
            .filter(|s| !required.contains(s))
            .collect();
        forbidden.sort();
        classes.push(json!({"event_class":e,"forbidden_detectors":forbidden,"required_detectors":required,"scheduler_only":free,"transition_count":n}));
    }
    let mut recovery = json!({"fixture_free":true,"history_sources":history.len(),"phase_sources":phases.len(),"architectural_registers":arch.len(),"event_classes":classes.len()});
    if edges.is_empty() || polling.is_empty() {
        recovery["scheduler_mode"] = json!(if !history.is_empty() {
            "EDGE_ONLY"
        } else if !phases.is_empty() {
            "POLLING_ONLY"
        } else {
            "NONE"
        });
        recovery["startup_barrier"] = json!(!polling.is_empty());
    }
    Ok(
        json!({"version":"dedicated-scheduler-template-v1-auto-recovered","architectural_registers":arch,"scheduler_owned_sources":owned,
        "scheduler_detectors":detectors,"startup":startup,"event_classes":classes,"recovery":recovery}),
    )
}
#[derive(Parser)]
struct Args {
    #[arg(long)]
    fse: PathBuf,
    #[arg(long)]
    state: PathBuf,
    #[arg(long)]
    state_role: PathBuf,
    #[arg(long)]
    canonical_event: PathBuf,
    #[arg(long)]
    polling: PathBuf,
    #[arg(long)]
    semantic_sv: PathBuf,
    #[arg(long)]
    startup_json: bool,
    #[arg(short, long)]
    output: PathBuf,
}
pub(crate) fn run(args: &[OsString]) -> Result<String> {
    let a = Args::parse_from(args);
    let polling: Value = read_json(&a.polling)?;
    let start = if a.startup_json {
        read_json(&a.semantic_sv)?
    } else {
        Startup::read(
            &fs::read_to_string(&a.semantic_sv).map_err(|e| e.to_string())?,
            !items(&polling["rows"]).is_empty(),
        )?
    };
    let out = recover(
        &read_json(&a.fse)?,
        &read_json(&a.state)?,
        &read_json(&a.state_role)?,
        &read_json(&a.canonical_event)?,
        &polling,
        start,
    )?;
    write_json(&a.output, &out)?;
    Ok(format!(
        "output={}\narchitectural_registers={}\nscheduler_owned_sources={}\nscheduler_detectors={}\nevent_classes={}\nstartup_gpio_mask=0x{:08x}\nfixture_free=PASS\n",
        a.output.display(),
        items(&out["architectural_registers"]).len(),
        items(&out["scheduler_owned_sources"]).len(),
        items(&out["scheduler_detectors"]).len(),
        items(&out["event_classes"]).len(),
        int(&out["startup"]["gpio_mask_constant"])?
    ))
}
