//! Resolve core I/O from recovered event expressions, state and neutral mapping contracts.
use crate::event_dependencies::{gpio, word};
use crate::project::{self, Project, TECHNOLOGY};
use crate::xschem::{read_json, write_file};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("missing string field {key}"))
}
fn index(v: &Value) -> Result<i64, String> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| format!("invalid bit index {v}"))
}
fn bits(v: &Value, key: &str) -> Result<BTreeSet<i64>, String> {
    array(v, key).iter().map(index).collect()
}
fn optional(path: &Path) -> Result<Value, String> {
    if path.exists() {
        read_json(path)
    } else {
        Ok(Value::Null)
    }
}

pub(crate) fn input_bits(phase: &Value) -> Result<BTreeSet<i64>, String> {
    let mut mask = 0;
    for (list, key) in [
        ("update_rules", "outcome"),
        ("predicate_basis", "expression"),
    ] {
        for row in array(phase, list) {
            mask |= gpio(&row[key], u32::MAX)?;
        }
    }
    let mut result: BTreeSet<_> = (0..32).filter(|i| mask >> i & 1 != 0).collect();
    for d in array(phase, "scheduler_detectors") {
        if !d["input_bit"].is_null() {
            result.insert(index(&d["input_bit"])?);
        }
        for q in array(d, "qualifiers") {
            if q["source"] == "GPIO_INPUT" && !q["bit"].is_null() {
                result.insert(index(&q["bit"])?);
            }
        }
    }
    Ok(result)
}

fn fixed_bit(storage: &Value, bit: u8) -> Result<Option<u8>, String> {
    let values = array(storage, "reachable_values");
    let values = if values.is_empty() {
        array(storage, "reachable_values_upper_bound")
    } else {
        values
    };
    let mut seen = BTreeSet::new();
    for v in values {
        seen.insert(((word(v)? >> bit) & 1) as u8);
    }
    if seen.len() == 1 {
        return Ok(seen.first().copied());
    }
    for (key, n) in [("constant_one_bits", 1), ("constant_zero_bits", 0)] {
        if bits(storage, key)?.contains(&i64::from(bit)) {
            return Ok(Some(n));
        }
    }
    Ok(None)
}

fn dynamic(arch: &Value, role: &str, storage: &Value) -> Result<BTreeSet<i64>, String> {
    let mut result = bits(storage, "stored_bits")?;
    if result.is_empty()
        && storage["kind"] == "GPIO"
        && storage
            .get("storage_bits")
            .map(index)
            .transpose()?
            .unwrap_or(0)
            != 0
    {
        let mask = storage.get("mask").map(word).transpose()?.unwrap_or(0);
        result.extend((0..32).filter(|i| mask >> i & 1 != 0));
    }
    for state in array(arch, "physical_state")
        .iter()
        .filter(|s| s["role"] == role)
    {
        result.extend(bits(state, "semantic_bits")?);
    }
    Ok(result)
}

fn open_bits(arch: &Value) -> Result<Vec<i64>, String> {
    let mut bits = Vec::new();
    for s in array(arch, "physical_state") {
        let src = &s["semantic_source"];
        if s["role"] == "open_drain_oe" && src["register"] == "G_DIR" && !src["bit"].is_null() {
            bits.push(index(&src["bit"])?);
        }
    }
    bits.sort();
    Ok(bits)
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
enum Kind {
    DirectInput,
    OpenDrain,
    BidirectionalGpio,
    BidirectionalGpioNoReadback,
    PushPullOutput,
    PushPullOutputReadback,
    PushPullConstantOutput,
}
impl Kind {
    fn allowed(self) -> &'static [&'static str] {
        match self {
            Self::DirectInput => &["direct"],
            Self::OpenDrain => &["sda_io"],
            Self::BidirectionalGpio | Self::PushPullOutputReadback => &["gpio_io"],
            _ => &["gpio_o", "gpio_io"],
        }
    }
    fn support(self, requested: &str) -> Result<&'static str, String> {
        let allowed = self.allowed();
        if requested == "auto" {
            return Ok(allowed[0]);
        }
        allowed
            .iter()
            .copied()
            .find(|&s| s == requested)
            .ok_or_else(|| format!("support '{requested}' incompatible with {self:?}"))
    }
}

#[derive(Serialize)]
struct IntentPad {
    name: String,
    gpio: u8,
    kind: Kind,
    support: &'static str,
    input_net: Option<String>,
    data_constant: Option<u8>,
    direction_constant: Option<u8>,
}
#[derive(Serialize)]
pub struct Intent {
    version: &'static str,
    status: &'static str,
    technology: &'static str,
    clock: Value,
    gpio_input_bits: BTreeSet<i64>,
    gpio_data_dynamic_bits: BTreeSet<i64>,
    gpio_direction_dynamic_bits: BTreeSet<i64>,
    open_drain_bits: BTreeSet<i64>,
    pads: Vec<IntentPad>,
    user_declared_only: bool,
}
pub(crate) fn slug(name: &str) -> String {
    static PUNCT: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new("[^A-Za-z0-9_]+").unwrap());
    let clean = PUNCT.replace_all(name, "_");
    let s = clean.trim_matches('_').to_ascii_lowercase();
    if s.is_empty() { "io".into() } else { s }
}

pub(crate) fn input_net(cfg: &Project, name: &str) -> String {
    input_name(&cfg.clock_source, name)
}

pub(crate) fn input_name(source: &str, name: &str) -> String {
    let base = slug(name);
    if name == source {
        base
    } else {
        format!("{base}_in")
    }
}

pub(crate) fn requested_support(
    kind: &str,
    requested: &str,
    name: &str,
    bit: i64,
) -> Result<&'static str, String> {
    let role: Kind = serde_json::from_value(json!(kind)).map_err(|_| {
        format!(
            "{name}/GPIO{bit}: no support policy for recovered I/O kind {}",
            crate::event_relation::quoted_name(kind)
        )
    })?;
    role.support(requested).map_err(|_| {
        let mut allowed = role.allowed().to_vec();
        allowed.sort_unstable();
        let allowed = allowed.into_iter().map(crate::event_relation::quoted_name).collect::<Vec<_>>().join(", ");
        format!("{name}/GPIO{bit}: support={} is incompatible with recovered I/O kind {}; allowed=[{allowed}]", crate::event_relation::quoted_name(requested), crate::event_relation::quoted_name(kind))
    })
}

fn infer(cfg: &Project, clock: Value, phase: &Value, arch: &Value) -> Result<Intent, String> {
    let storage = array(&phase["storage_optimization"], "register_storage");
    let row = |r: &str| {
        storage
            .iter()
            .rev()
            .find(|s| s["register"] == r)
            .unwrap_or(&Value::Null)
    };
    let data = row("G_DATA");
    let dir = row("G_DIR");
    let input = input_bits(phase)?;
    let data_bits = dynamic(arch, "gpio_data_payload", data)?;
    let dir_bits = dynamic(arch, "gpio_direction_payload", dir)?;
    let open: BTreeSet<_> = open_bits(arch)?.into_iter().collect();
    let mut pads = Vec::new();
    for io in &cfg.io {
        let b = i64::from(io.gpio);
        let read = input.contains(&b);
        let d = data_bits.contains(&b);
        let e = dir_bits.contains(&b);
        let dc = fixed_bit(data, io.gpio)?;
        let ec = fixed_bit(dir, io.gpio)?;
        let kind = if open.contains(&b) {
            if d || dc == Some(1) {
                return Err(format!(
                    "{}/GPIO{b}: open-drain conflicts with non-constant-low G_DATA",
                    io.name
                ));
            }
            if !read {
                return Err(format!(
                    "{}/GPIO{b}: open-drain pad is not read by recovered semantics",
                    io.name
                ));
            }
            Kind::OpenDrain
        } else {
            match (d, e, read, ec) {
                (true, true, true, _) => Kind::BidirectionalGpio,
                (true, true, false, _) => Kind::BidirectionalGpioNoReadback,
                // Preserve the reference classification for a fixed output direction.
                (true, false, _, Some(1)) => Kind::PushPullOutput,
                (false, false, false, Some(1)) if dc.is_some() => Kind::PushPullConstantOutput,
                (false, false, true, None | Some(0)) => Kind::DirectInput,
                _ => {
                    return Err(format!(
                        "{}/GPIO{b}: no supported recovered external I/O behavior",
                        io.name
                    ));
                }
            }
        };
        let support = kind
            .support(&io.support)
            .map_err(|e| format!("{}/GPIO{b}: {e}", io.name))?;
        let input_net = read.then(|| input_net(cfg, &io.name));
        pads.push(IntentPad {
            name: io.name.clone(),
            gpio: io.gpio,
            kind,
            support,
            input_net,
            data_constant: dc,
            direction_constant: ec,
        });
    }
    Ok(Intent {
        version: "bio2rtl-physical-interface-intent-v1",
        status: "PASS",
        technology: TECHNOLOGY,
        clock,
        gpio_input_bits: input,
        gpio_data_dynamic_bits: data_bits,
        gpio_direction_dynamic_bits: dir_bits,
        open_drain_bits: open,
        pads,
        user_declared_only: true,
    })
}

#[derive(PartialEq, Eq)]
struct Rails {
    positive: String,
    negative: String,
    bank: bool,
}
type Payloads = BTreeMap<(String, i64), Rails>;

fn payloads(contracts: &[Value]) -> Result<Payloads, String> {
    let mut found = Payloads::new();
    for c in contracts {
        let binding = &c["neutral_interface_binding"];
        for bank in array(binding, "banks") {
            let Some(src @ ("G_DATA" | "G_DIR")) = bank["semantic_source"].as_str() else {
                continue;
            };
            for b in array(bank, "bits") {
                let (q, qb) = (field(b, "q")?, field(b, "qb")?);
                let (pos, neg) = if b.get("semantic_on").is_none() || b["semantic_on"] == "q" {
                    (q, qb)
                } else {
                    (qb, q)
                };
                let key = (src.to_owned(), index(&b["semantic_bit"])?);
                let pair = Rails {
                    positive: pos.into(),
                    negative: neg.into(),
                    bank: true,
                };
                if found.get(&key).is_some_and(|v| v != &pair) {
                    return Err(format!("conflicting payload bindings for {key:?}"));
                }
                found.insert(key, pair);
            }
        }
        for d in array(c, "dffs") {
            let Some(src @ ("G_DATA" | "G_DIR")) = d["semantic_source"].as_str() else {
                continue;
            };
            if d["semantic_bit"].is_null() {
                continue;
            }
            let key = (src.into(), index(&d["semantic_bit"])?);
            let (q, qb) = (field(d, "q")?, field(d, "qb")?);
            if q.is_empty() || qb.is_empty() {
                return Err(format!("incomplete DFF payload binding for {key:?}"));
            }
            if let Some(old) = found.get(&key) {
                if old.positive != q || old.negative != qb {
                    return Err(format!("conflicting payload bindings for {key:?}"));
                }
            } else {
                found.insert(
                    key,
                    Rails {
                        positive: q.into(),
                        negative: qb.into(),
                        bank: false,
                    },
                );
            }
        }
    }
    Ok(found)
}

fn contracts(root: &Path) -> Result<Vec<Value>, String> {
    let dir = root.join("build/semantic_neutral_contracts");
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.extension().is_some_and(|s| s == "json") {
            paths.push(p);
        }
    }
    paths.sort();
    paths.into_iter().map(|p| read_json(&p)).collect()
}

fn open_bindings(arch: &Value, contracts: &[Value]) -> Result<BTreeMap<i64, String>, String> {
    let bits = open_bits(arch)?;
    if bits.is_empty() {
        return Ok(BTreeMap::new());
    }
    let nets: Vec<_> = contracts
        .iter()
        .filter(|c| c["component_class"] == "open_drain_oe_recurrence")
        .filter_map(|c| {
            let state = &c["neutral_interface_binding"]["state"];
            let q = state["q"].as_str()?;
            let qb = state["qb"].as_str()?;
            (!q.is_empty() && !qb.is_empty()).then(|| q.to_owned())
        })
        .collect();
    if nets.len() != bits.len() {
        return Err("open-drain semantic-source/binding cardinality mismatch".into());
    }
    Ok(bits.into_iter().zip(nets).collect())
}

fn core_interface(
    root: &Path,
    intent: &Intent,
    arch: &Value,
    no_cert: bool,
) -> Result<Value, String> {
    let mut payload = Payloads::new();
    let mut open = BTreeMap::new();
    if !no_cert {
        let cs = contracts(root)?;
        if cs.is_empty() {
            return Err(
                "semantic neutral contracts required to resolve core interface nets".into(),
            );
        }
        if arch.is_null() {
            return Err("missing recovered architecture".into());
        }
        payload = payloads(&cs)?;
        open = open_bindings(arch, &cs)?;
    }
    let mut aliases: BTreeMap<String, String> = BTreeMap::new();
    let mut pads = Vec::new();
    for p in &intent.pads {
        let name = &p.name;
        let b = i64::from(p.gpio);
        let base = slug(name);
        let on = |suffix: &str| format!("{base}_{suffix}");
        if p.support == "direct" {
            pads.push(json!({"name":name,"kind":"direct_input","core_net":p.input_net}));
            continue;
        }
        if p.support == "sda_io" {
            let public = on("drive_low");
            if !no_cert {
                aliases.insert(
                    public.clone(),
                    open.get(&b)
                        .ok_or_else(|| format!("{name}/GPIO{b}: missing open-drain state binding"))?
                        .clone(),
                );
            }
            pads.push(
                json!({"name":name,"kind":"open_drain","bindings":{"IN":p.input_net,"LOW":public}}),
            );
            continue;
        }
        let mut nets = BTreeMap::new();
        let mut rails = |src: &str, key: &str, suffix: &str| -> Result<String, String> {
            let public = on(key);
            if no_cert {
                return Ok(on(suffix));
            }
            let pair = payload
                .get(&(src.to_owned(), b))
                .ok_or_else(|| format!("{name}/GPIO{b}: missing {src} payload binding"))?;
            aliases.insert(public, pair.positive.clone());
            Ok(pair.negative.clone())
        };
        let (out, out_b) = if p.kind == Kind::PushPullConstantOutput {
            let v = p.data_constant.ok_or("missing fixed output value")?;
            (format!("1'b{v}"), format!("1'b{}", 1 - v))
        } else {
            (on("out"), rails("G_DATA", "out", "out_b")?)
        };
        let (dir, dir_b) = if matches!(
            p.kind,
            Kind::BidirectionalGpio | Kind::BidirectionalGpioNoReadback
        ) {
            (rails("G_DIR", "oe", "oe_b")?, on("oe"))
        } else {
            ("1'b0".to_owned(), "1'b1".to_owned())
        };
        nets.extend([
            ("OUT", out),
            ("OUT_B", out_b),
            ("DIR", dir),
            ("DIR_B", dir_b),
        ]);
        if p.support == "gpio_io"
            && let Some(input) = &p.input_net
        {
            nets.insert("INPUT_VALUE", input.clone());
        }
        pads.push(json!({"name":name,"kind":if p.support=="gpio_io"{"bidirectional_gpio"}else{"gpio_output"},
        "external_direction":if p.kind==Kind::BidirectionalGpio{"inout"}else{"out"},"bindings":nets}));
    }
    Ok(
        json!({"technology":TECHNOLOGY,"core_aliases":aliases,"reset":{"core_net":"reset"},"pads":pads}),
    )
}

fn support(core: &Value, root: &Path) -> Result<Value, String> {
    #[derive(Deserialize)]
    struct Recipe {
        kind: String,
    }
    #[derive(Deserialize)]
    struct Lib {
        technology: String,
        recipes: BTreeMap<String, Recipe>,
    }
    let lib: Lib = read_json(&root.join("technology/support_recipes_v1.json"))?;
    if lib.technology != TECHNOLOGY {
        return Err("physical technology does not match recipe library".into());
    }
    let recipe = |kind: &str| -> Result<&str, String> {
        let mut ids = lib.recipes.iter().filter(|(_, r)| r.kind == kind);
        let first = ids.next();
        match (first, ids.next()) {
            (Some((name, _)), None) => Ok(name),
            _ => Err(format!(
                "technology recipe kind {kind} must resolve uniquely"
            )),
        }
    };
    let mut ps = core.clone();
    ps["reset"]["recipe"] = json!(recipe("por")?);
    for p in ps["pads"].as_array_mut().ok_or("missing core pads")? {
        let k = field(p, "kind")?;
        if k != "direct_input" {
            p["recipe"] = json!(recipe(k)?);
        }
    }
    Ok(ps)
}

fn report(path: &Path, v: &Value) -> Result<(), String> {
    write_file(
        path,
        &(serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n"),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Intent,
    Core,
    Support,
}

pub fn resolve(root: &Path, mode: Mode, write: bool) -> Result<Value, String> {
    resolve_with_config(root, &project::workspace_config(root)?, mode, write)
}

pub(crate) fn resolve_with_config(
    root: &Path,
    config: &Path,
    mode: Mode,
    write: bool,
) -> Result<Value, String> {
    Inputs::read(root, config, mode)?.resolve(write)
}

/// Shared inputs for resolving I/O and selecting the component graph in one workspace.
pub(crate) struct Inputs<'a> {
    root: &'a Path,
    mode: Mode,
    pub(crate) project: Project,
    pub(crate) architecture: Value,
    intent: Intent,
}
impl<'a> Inputs<'a> {
    pub(crate) fn read(root: &'a Path, config: &Path, mode: Mode) -> Result<Self, String> {
        Self::from_project(root, mode, project::load(config)?)
    }
    pub(crate) fn from_project(
        root: &'a Path,
        mode: Mode,
        (cfg_value, cfg): (toml::Table, Project),
    ) -> Result<Self, String> {
        if mode == Mode::Support && !cfg.physical_support {
            return Err("physical support is not enabled for this core-only project".into());
        }
        let build = root.join("build");
        let phase: Value = read_json(&build.join("semantic/phase40.ir.json"))?;
        let arch = optional(&build.join("architecture_ir_v16_stage3_seedless.json"))?;
        let clock = serde_json::to_value(&cfg_value["clock"]).map_err(|e| e.to_string())?;
        let intent = infer(&cfg, clock, &phase, &arch)?;
        Ok(Self {
            root,
            mode,
            project: cfg,
            architecture: arch,
            intent,
        })
    }
    pub(crate) fn clock(&self) -> &Value {
        &self.intent.clock
    }
    pub(crate) fn resolve(&self, write: bool) -> Result<Value, String> {
        let root = self.root;
        let mode = self.mode;
        let cfg = &self.project;
        let intent = &self.intent;
        let build = root.join("build");
        if mode == Mode::Intent {
            return serde_json::to_value(intent).map_err(|e| e.to_string());
        }
        let dhir = optional(&build.join("physical_dhir_v18_stage7.json"))?;
        let no_cert = dhir["mapping_mode"]
            .as_str()
            .unwrap_or_default()
            .starts_with("phase40-direct-no-architecture-certificate");
        let core = core_interface(root, intent, &self.architecture, no_cert)?;
        let is_core = mode == Mode::Core;
        let result = if is_core { core } else { support(&core, root)? };
        if write {
            let (name, body) = if is_core {
                (
                    "core_interface_inferred.json",
                    json!({"version":"bio2rtl-inferred-core-interface-v1","status":"PASS","intent":intent,
             "resolved_core_interface":result,"physical_support_enabled":cfg.physical_support,"user_toml_contains_internal_nets":false,
             "resolution_source":if no_cert{"[[io]] + clock + Phase40/architecture + conservative DHIR naming"}else{"[[io]] + clock + Phase40/architecture/contracts"}}),
                )
            } else {
                (
                    "physical_support_inferred.json",
                    json!({"version":"bio2rtl-inferred-physical-support-v1","status":"PASS",
             "intent":intent,"resolved_support":result,"user_toml_contains_internal_nets":false,"resolution_source":"core_interface + TR-1um support recipe library"}),
                )
            };
            report(&build.join(name), &body)?;
            let rows: Vec<_> = intent
                .pads
                .iter()
                .map(|p| {
                    json!({"name":p.name,"bio_gpio":p.gpio,"electrical_kind":p.kind,
            "support":p.support,"clock_source":p.name==cfg.clock_source})
                })
                .collect();
            report(
                &build.join("io_report.json"),
                &json!({"version":"bio2rtl-user-io-report-v1","status":"PASS","technology":TECHNOLOGY,"power_pins":["VDD","VSS"],
            "clock":intent.clock,"io":rows,"contains_compiler_internal_net_names":false}),
            )?;
        }
        Ok(result)
    }
}

pub(crate) fn resolved_support(
    root: &Path,
    write: bool,
) -> Result<crate::fullchip::Support, String> {
    serde_json::from_value(resolve(root, Mode::Support, write)?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod release_tests;
