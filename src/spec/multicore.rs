//! Read a single simultaneous start in the official simulator command format.
//! Preserve ownership and blocking paths before proposing a shared allocation.
use super::*;
use sha2::{Digest, Sha256};

pub(super) fn read_commands(source: &str) -> Result<Value> {
    // Replace JSONC comments with whitespace while preserving string contents
    // and newlines. serde_json checks the remaining syntax.
    let mut bytes = source.as_bytes().to_vec();
    let mut i = 0;
    let mut string = false;
    while i < bytes.len() {
        if string && bytes[i] == b'\\' {
            i += 2;
        } else if bytes[i] == b'"' {
            string = !string;
            i += 1;
        } else if !string && bytes[i..].starts_with(b"//") {
            while i < bytes.len() && bytes[i] != b'\n' {
                bytes[i] = b' ';
                i += 1;
            }
        } else if !string && bytes[i..].starts_with(b"/*") {
            let n = bytes[i + 2..]
                .windows(2)
                .position(|w| w == b"*/")
                .ok_or("unterminated JSONC comment")?
                + 4;
            for c in &mut bytes[i..i + n] {
                if *c != b'\n' {
                    *c = b' ';
                }
            }
            i += n;
        } else {
            i += 1;
        }
    }
    Ok(serde_json::from_slice(&bytes)?)
}

pub(super) fn analyze(args: Args, out: &Path) -> Result<String> {
    if args.bench_result.is_some() {
        return Err("Attach a bench record to its single-core machine listing".into());
    }
    let source = fs::read_to_string(&args.dis)?;
    let host = read_commands(&source)?;
    let mut images = BTreeMap::new();
    let mut started = None;
    let mut operations = Vec::new();
    for c in host["commands"]
        .as_array()
        .ok_or("expected official BIO simulator commands")?
    {
        match c["cmd"].as_str() {
            Some("load") if started.is_none() => {
                let id = if c.get("core").is_none() {
                    0
                } else {
                    c["core"].as_u64().ok_or("invalid BIO core index")?
                };
                if id >= 4 {
                    return Err("invalid BIO core index".into());
                }
                if images
                    .insert(
                        id,
                        PathBuf::from(c["bin"].as_str().ok_or("missing load binary")?),
                    )
                    .is_some()
                {
                    return Err("multiple loads to one bank need a host timeline".into());
                }
            }
            Some("start") if started.is_none() => {
                let ids = c["cores"]
                    .as_array()
                    .ok_or("expected explicit cores in start")?
                    .iter()
                    .map(|v| v.as_u64().ok_or("invalid started core"))
                    .collect::<std::result::Result<BTreeSet<_>, _>>()?;
                if ids.len() < 2 {
                    return Err("expected at least two started cores".into());
                }
                started = Some(ids);
            }
            Some("io_config" | "clock") if started.is_none() => operations.push(c.clone()),
            Some("poke") if started.is_none() => {
                // A raw APB write can replace a loaded instruction or start a
                // core early. Only preserve named configuration writes here.
                let named_config = matches!(
                    c["name"].as_str(),
                    Some(
                        "sfr_config"
                            | "sfr_extclock"
                            | "sfr_qdiv0"
                            | "sfr_qdiv1"
                            | "sfr_qdiv2"
                            | "sfr_qdiv3"
                    )
                );
                if !(named_config
                    && (c.get("port").is_none() || c["port"] == "sfr")
                    && c.get("offset").is_none()
                    && c.get("value").is_some())
                {
                    return Err(
                        "UNSUPPORTED: raw or execution-affecting host write needs a host timeline"
                            .into(),
                    );
                }
                operations.push(c.clone());
            }
            Some("run") if started.is_some() => (),
            _ => {
                return Err(
                    "UNSUPPORTED: host operation outside a single load/start/run epoch".into(),
                );
            }
        }
    }
    let active = started.ok_or("missing start command")?;
    let mut graph = FunctionGraph::new("Concurrent BIO cores");
    let mut cores = BTreeMap::new();
    let mut drivers = BTreeMap::<u8, BTreeSet<u64>>::new();
    for core in active {
        let binary = images
            .get(&core)
            .ok_or("started core has no loaded image")?;
        // The official simulator resolves load paths from the launch directory.
        let listing = binary.with_extension("dis");
        let dis = disassembly::parse(&fs::read_to_string(&listing)?)?;
        let encoded = disassembly::firmware_image(dis)?;
        let bytes = fs::read(binary)?;
        if bytes.is_empty() || bytes.len() > 4096 {
            return Err(format!("core {core}: empty or oversized instruction bank").into());
        }
        if encoded.bytes != bytes {
            return Err(format!("core {core}: listing does not match loaded bytes").into());
        }
        let folder = out.join(format!("core-{core}"));
        let single = Args {
            emit_models: args.emit_models,
            cpu_paths: args.cpu_paths,
            pico_service: args.pico_service,
            port_packs: args.port_packs.clone(),
            bench_result: None,
            dis: listing,
            out: None,
            config: None,
        };
        let cfg = super::associated(&single)?;
        let (_, sub) = super::analyze(single, &folder, cfg)?;
        let report: Value = serde_json::from_slice(&fs::read(folder.join("report.json"))?)?;
        let label = |id: &str| {
            if sub.features.contains_key(id) || id == "Quantum" {
                format!("C{core}.{id}")
            } else {
                id.into()
            }
        };
        for mut edge in sub.connections {
            for k in ["from", "to"] {
                if let Some(v) = edge[k].as_str() {
                    edge[k] = json!(label(v));
                }
            }
            graph.connections.push(edge);
        }
        for (id, f) in sub.features {
            for pin in f.outputs.keys() {
                drivers.entry(*pin).or_default().insert(core);
            }
            graph.features.insert(format!("C{core}.{id}"), f);
        }
        for issue in sub.residual {
            graph.residual.push(format!("core {core}: {issue}"));
        }
        let mut links = BTreeSet::new();
        for site in report["instruction_timing"]["sites"]
            .as_array()
            .into_iter()
            .flatten()
        {
            for reg in site["reads"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
            {
                if (16..=19).contains(&reg) {
                    links.insert((
                        format!("FIFO{}", reg - 16),
                        format!("core {core}"),
                        "blocking read",
                    ));
                }
                if reg == 30 {
                    links.insert(("BIO events".into(), format!("core {core}"), "event wait"));
                }
            }
            if let Some(reg) = site["writes"].as_u64() {
                if (16..=19).contains(&reg) {
                    links.insert((
                        format!("core {core}"),
                        format!("FIFO{}", reg - 16),
                        "blocking write",
                    ));
                }
                match reg {
                    27 => {
                        links.insert((
                            format!("core {core}"),
                            format!("core {core} event mask"),
                            "mask write",
                        ));
                    }
                    28 | 29 => {
                        links.insert((
                            format!("core {core}"),
                            "BIO events".into(),
                            if reg == 28 {
                                "event set"
                            } else {
                                "event clear"
                            },
                        ));
                    }
                    _ => (),
                }
            }
        }
        for (a, b, k) in links {
            graph
                .connections
                .push(json!({"from":a,"to":b,"role":k,"scope":"possible decoded access"}));
        }
        cores.insert(core,json!({"machine_sha256":report["machine_sha256"],"bytes":bytes.len(),"model":sub.model,"report":format!("core-{core}/report.json")}));
    }
    let contested = drivers.values().any(|owners| owners.len() > 1);
    for (p, owners) in drivers {
        if owners.len() > 1 {
            graph.residual.push(format!(
                "GPIO{p}: multiple potential output drivers on cores {owners:?}"
            ));
        }
    }
    graph.residual.push("Cross-core boot, write masks, event order and simultaneous pad publication require composition. Combined allocations cover the extracted blocks only.".into());
    graph.evidence = json!({"cores":cores,"pre_start_operations":operations,"start":host["commands"].as_array().and_then(|list|list.iter().find(|x|x["cmd"]=="start")),
        "fclk_mhz":host["fclk_mhz"],"scope":"Clock value from host file; no per-core sample rate inferred. Each core report retains its own clock and resource hypotheses."});
    // An independent block assignment could connect two push-pull outputs.
    // Keep each core's evidence, but do not emit that wiring as a proposal.
    let scratch = args.model_scratch()?;
    let model_dir = scratch.as_ref().map(|d| d.path.as_path());
    let mut allocation = if contested {
        json!({"configurations":[],"best_observed":[],"direct_comparisons":[],"search_nodes":0,
            "truncated":false,"scope":"Shared output needs an arbitration model before joint wiring can be proposed."})
    } else {
        allocation::search(&graph, &Value::Null, model_dir.unwrap_or(out))?
    };
    for cfg in allocation["configurations"].as_array_mut().unwrap() {
        if matches!(
            cfg["status"].as_str(),
            Some("MATCH" | "CONDITIONAL MATCH" | "MATCH WITH ADAPTER")
        ) {
            cfg["status"] = json!("PARTIAL MATCH");
        }
    }
    allocation["best_observed"] =
        parts::shortlist(allocation["configurations"].as_array().unwrap()).into();
    let report = json!({"schema":"bio2spec-multicore-v2","host_sha256":format!("{:x}",Sha256::digest(source.as_bytes())),
        "io_supply_mv":3300,"functions":graph,"allocation":allocation,"physical_test":"NOT_TESTED","product_qualification":"NOT_TESTED"});
    let summary = report::write(out, &args.dis, report, None, model_dir)?;
    Ok(format!(
        "{} loaded cores, {} function blocks. {summary} {}\n",
        cores.len(),
        graph.features.len(),
        out.join("report.html").display()
    ))
}

#[cfg(test)]
mod tests {
    use super::read_commands;

    #[test]
    fn simulator_comments_preserve_load_strings_and_reject_bad_host_syntax() {
        let document = r#"{"commands":[/* before load */ {"bin":"dir/a//b.bin","name":"a\"/*b"}] // last command
        }"#;
        let host = read_commands(document).unwrap();
        assert_eq!(host["commands"][0]["bin"], "dir/a//b.bin");
        assert_eq!(host["commands"][0]["name"], "a\"/*b");
        assert!(read_commands("{/* incomplete").is_err());
        assert!(read_commands("{\"a\":1 \"b\":2}").is_err());
    }
}
