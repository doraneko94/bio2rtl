//! Recover the clock of an explicitly loaded, single-core simulator image.
//! A host configuration identifies a configured experiment, not a pad measurement.
use super::*;

fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| {
        let s = v.as_str()?;
        s.strip_prefix("0x")
            .map_or_else(|| s.parse().ok(), |n| u64::from_str_radix(n, 16).ok())
    })
}

fn loads_image(cmd: &Value, dir: &Path, bytes: &[u8]) -> bool {
    let Some(bin) = cmd["bin"].as_str() else {
        return false;
    };
    let file = dir.join(bin);
    fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        && fs::read(file).is_ok_and(|body| body == bytes)
}

fn associated(host: &Value, dir: &Path, bytes: &[u8]) -> Option<Value> {
    let mhz = host["fclk_mhz"].as_number()?.to_string();
    let (whole, frac) = mhz.split_once('.').unwrap_or((&mhz, ""));
    if frac.len() > 6 || !frac.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let hz = format!("{whole}{frac:0<6}")
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0)? as u64;
    let mut loaded = None;
    let mut divider = None;
    let mut snaps = (None, None);
    let mut running = false;
    for c in host["commands"].as_array()? {
        let core = if c.get("core").is_some() {
            number(&c["core"])?
        } else {
            0
        };
        match c["cmd"].as_str()? {
            "load" if !running && loaded.is_none() && core < 4 => {
                if !loads_image(c, dir, bytes) {
                    return None;
                }
                loaded = Some(core);
            }
            "clock" if !running && loaded == Some(core) => {
                let raw = match c["style"].as_str().unwrap_or("frac") {
                    "fixed" => {
                        let n = number(&c["div_int"])?;
                        if n > 65535 || c.get("div_frac").is_some_and(|v| number(v) != Some(0)) {
                            return None;
                        }
                        n.max(1)
                    }
                    "int" | "frac" => {
                        let rate = number(&c["freq_hz"])?;
                        // Only infer settings realized exactly by an integer divisor.
                        if rate == 0 || !hz.is_multiple_of(rate) || hz / rate > 65535 {
                            return None;
                        }
                        hz / rate
                    }
                    _ => return None,
                };
                divider = Some(raw << 16);
            }
            "io_config"
                if !running
                    && c.as_object()?
                        .keys()
                        .all(|k| matches!(k.as_str(), "cmd" | "snap_inputs" | "snap_outputs")) =>
            {
                if c.get("snap_inputs").is_some() {
                    snaps.0 = Some(number(&c["snap_inputs"])?);
                }
                if c.get("snap_outputs").is_some() {
                    snaps.1 = Some(number(&c["snap_outputs"])?);
                }
            }
            "start" if !running && c["cores"] == json!([loaded?]) => running = true,
            "monitor" | "run" | "inject" => (),
            _ => return None,
        }
    }
    if !running || snaps != (loaded, loaded) {
        return None;
    }
    Some(
        json!({"source":"Associated simulator load, snapped GPIO and integer clock configuration","bio_clock_hz":hz,"quantum_divider_raw":divider?,
        "quantum_sampled":true,"core":loaded,"scope":"Configured simulator clock; physical host operating rate unmeasured"}),
    )
}

pub(super) fn discover(listing: &Path, bytes: &[u8]) -> Option<Value> {
    let dir = listing.parent()?;
    let mut matches = Vec::new();
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let file = entry.path();
        if !matches!(
            file.extension().and_then(|s| s.to_str()),
            Some("json" | "jsonc")
        ) || !entry.file_type().ok()?.is_file()
            || entry.metadata().ok()?.len() > 1_048_576
        {
            continue;
        }
        let Some(host) = fs::read_to_string(&file)
            .ok()
            .and_then(|s| multicore::read_commands(&s).ok())
        else {
            continue;
        };
        if !host["commands"].as_array().is_some_and(|cmds| {
            cmds.iter()
                .any(|c| c["cmd"] == "load" && loads_image(c, dir, bytes))
        }) {
            continue;
        }
        let clock=associated(&host,dir,bytes).unwrap_or_else(||json!({"source":"Associated simulator timeline with unresolved clock or GPIO settings"}));
        matches.push((entry.file_name().to_string_lossy().into_owned(), clock));
    }
    matches.sort_by(|a, b| a.0.cmp(&b.0));
    let mut clock = matches.first()?.1.clone();
    if matches.iter().any(|(_, v)| v != &clock) {
        return Some(
            json!({"source":"Conflicting associated simulator clocks","host_files":matches}),
        );
    }
    clock["host_files"] = json!(matches.into_iter().map(|v| v.0).collect::<Vec<_>>());
    Some(clock)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_loaded_image_and_snapped_host_timeline_are_required() {
        let dir = crate::build_cli::TempDir::new(&std::env::temp_dir()).unwrap();
        fs::write(dir.path.join("words.bin"), [1, 2, 3, 4]).unwrap();
        let mut h = json!({"fclk_mhz":12.5,"commands":[{"cmd":"load","bin":"words.bin"},{"cmd":"io_config","snap_inputs":0,"snap_outputs":0},{"cmd":"clock","core":0,"style":"fixed","div_int":125},{"cmd":"start","cores":[0]}]});
        let bytes = [1, 2, 3, 4];
        assert!(associated(&h, &dir.path, &[1, 2, 3, 5]).is_none());
        assert_eq!(
            associated(&h, &dir.path, &bytes).unwrap()["bio_clock_hz"],
            12_500_000
        );
        h["commands"][2]["style"] = json!("external");
        assert!(associated(&h, &dir.path, &bytes).is_none());
        fs::write(dir.path.join("external.jsonc"), h.to_string()).unwrap();
        h["commands"][2]["style"] = "fixed".into();
        fs::write(dir.path.join("fixed.jsonc"), h.to_string()).unwrap();
        let result = discover(&dir.path.join("kernel.dis"), &bytes).unwrap();
        assert!(result["bio_clock_hz"].is_null());
        assert_eq!(result["host_files"].as_array().unwrap().len(), 2);
    }
}
