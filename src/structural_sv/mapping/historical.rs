//! Apply the original standalone register and port contract with each gate-selection policy.
use super::*;
use crate::event_relation::quoted_name;
use serde::Deserialize;

#[derive(Deserialize)]
struct Preset {
    widths: IndexMap<String, usize>,
    reset_one: Set<String>,
    unbuffered: Set<String>,
    inputs: Vec<String>,
    data: IndexMap<String, String>,
    early_data: Map<String, String>,
    control: IndexMap<String, String>,
    outputs: Vec<String>,
    early_outputs: Vec<String>,
}

impl Preset {
    fn state(&self) -> state::StateInfo {
        let order: Vec<_> = self.widths.keys().cloned().collect();
        state::StateInfo {
            buffered: order
                .iter()
                .filter(|q| !self.unbuffered.contains(*q))
                .cloned()
                .collect(),
            widths: self.widths.iter().map(|(k, &v)| (k.clone(), v)).collect(),
            reset: self
                .widths
                .iter()
                .map(|(q, &n)| {
                    (
                        q.clone(),
                        (0..n)
                            .map(|i| self.reset_one.contains(&label(q, i)))
                            .collect(),
                    )
                })
                .collect(),
            next: Map::new(),
            order,
        }
    }
    fn roots(&self, model: &syntax::Model, mode: Mapping) -> Result<(Dag, IndexMap<String, Lit>)> {
        let mut compiler = word::Compile::new(model, Dag::new(), true);
        let mut roots = IndexMap::new();
        for (q, d) in &self.data {
            let signal = if mode == Mapping::Polarity {
                d
            } else {
                self.early_data.get(q).unwrap_or(d)
            };
            let width = if mode == Mapping::Direct {
                Some(compiler.signal(q)?.len())
            } else {
                None
            };
            let values = compiler.signal(signal)?;
            for i in 0..width.unwrap_or(values.len()) {
                roots.insert(
                    label(q, i),
                    *values
                        .get(i)
                        .ok_or("IndexError: tuple index out of range")?,
                );
            }
        }
        for source in &self.inputs {
            compiler.signal(source)?;
        }
        for (q, expr) in &self.control {
            let value = compiler.eval(&syntax::parse(expr)?)?;
            for (i, v) in value.into_iter().enumerate() {
                roots.insert(label(q, i), v);
            }
        }
        if roots.len() != self.widths.values().sum::<usize>() {
            return Err(if mode == Mapping::Direct {
                format!("AssertionError: {}", roots.len())
            } else {
                "AssertionError".into()
            });
        }
        for (q, r) in &mut roots {
            if self.reset_one.contains(q) {
                *r = r.not();
            }
        }
        Ok((compiler.logic, roots))
    }
}

pub(crate) fn run(argv: &[OsString], mode: Mapping) -> Result<String> {
    let a = MapArgs::parse_from(argv);
    let text = fs::read_to_string(&a.source)
        .map_err(|e| e.to_string())?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let model = syntax::Model::read(&text)?;
    let preset: Preset =
        toml::from_str(include_str!("historical.toml")).map_err(|e| e.to_string())?;
    let state = preset.state();
    let (labels, reset) = storage_layout(&state);
    let states = labels.iter().cloned().collect();
    let (graph, roots) = preset.roots(&model, mode)?;
    if mode != Mapping::Direct {
        let primaries = model.primary_bits(&model.assigned());
        for node in &graph.nodes {
            if let Node::Input(n) = node
                && !primaries.contains(n)
            {
                return Err(format!(
                    "KeyError: {}",
                    quoted_name(&format!("unknown primary bit {n}"))
                ));
            }
        }
    }
    let mut t = Tech::map(&graph, &states, roots.values().copied(), mode)?;
    t.counts.insert("DFFR".into(), labels.len());
    t.counts.insert("CLKBUF_X1".into(), 1);
    let area = cell_area(&t.counts)?;
    let phys = labels
        .iter()
        .map(|q| {
            roots
                .get(q)
                .copied()
                .ok_or_else(|| format!("KeyError: {}", quoted_name(q)))
        })
        .collect::<Result<Vec<_>>>()?;
    let early = mode != Mapping::Polarity;
    let mut sv = render_storage(&mut t, &state, &labels, &reset, &phys, early);
    for line in if early {
        &preset.early_outputs
    } else {
        &preset.outputs
    } {
        writeln!(sv, "{line}").unwrap();
    }
    sv.push_str("endmodule\n");
    write_text(&a.output, &sv)?;
    let (version, title) = match mode {
        Mapping::Direct => ("v1", "v1"),
        Mapping::Canonical => ("v2-bdd-cse", "v2 BDD-CSE"),
        Mapping::Polarity => ("v3-polarity-bdd-cse", "v3 POLARITY+BDD-CSE"),
    };
    use sha2::{Digest, Sha256};
    let mut meta = IndexMap::from([
        ("version", json!(format!("tr1um-structural-map-{version}"))),
        ("source", json!(a.source)),
        (
            "source_sha256",
            json!(format!("{:x}", Sha256::digest(text.as_bytes()))),
        ),
        ("output", json!(a.output)),
        (
            "output_sha256",
            json!(format!("{:x}", Sha256::digest(sv.as_bytes()))),
        ),
        ("storage_bits", json!(labels.len())),
        ("cell_counts", json!(t.counts)),
        ("area_um2", json!(area)),
        ("dag_nodes", json!(graph.nodes.len())),
    ]);
    let mut report = format!(
        "BIO2RTL TR-1um STRUCTURAL MAP {title}\n{}\nsource: {}\n",
        "=".repeat(80),
        a.source.display()
    );
    if mode != Mapping::Direct {
        let aliases = t
            .aliases
            .iter()
            .enumerate()
            .filter(|(i, l)| **l != Lit(*i, false))
            .count();
        writeln!(
            report,
            "DAG nodes: {}\nBDD canonical aliases: {aliases}",
            graph.nodes.len()
        )
        .unwrap();
        meta.insert("bdd_canonical_aliases", json!(aliases));
    }
    let absorbed = t
        .absorbed
        .iter()
        .map(|(k, v)| format!("{}: {v}", quoted_name(k)))
        .collect::<Vec<_>>()
        .join(", ");
    if mode == Mapping::Polarity {
        writeln!(report, "absorbed polarities: {{{absorbed}}}").unwrap();
    }
    // Keep first-use order in the embedded polarity dictionary as in the text report.
    #[derive(serde::Serialize)]
    struct Metadata<'a> {
        #[serde(flatten)]
        header: IndexMap<&'static str, Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        absorbed_polarities: Option<&'a IndexMap<String, Value>>,
        mapped_comb_cells: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        reset1_polarity_retarget: Option<&'a Set<String>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        protocol_clock_buffer: Option<usize>,
        result: &'static str,
    }
    write_json(
        &a.meta,
        &Metadata {
            header: meta,
            absorbed_polarities: (mode == Mapping::Polarity).then_some(&t.absorbed),
            mapped_comb_cells: t.cells.len(),
            reset1_polarity_retarget: (mode == Mapping::Direct).then_some(&preset.reset_one),
            protocol_clock_buffer: (mode == Mapping::Direct).then_some(1),
            result: "PASS",
        },
    )?;
    let comb = t.cells.len();
    writeln!(report,"storage: {} DFFR\ncomb cells: {comb}\nclock buffers: 1\ntotal cells: {}\narea_um2: {area:.2}\ncell histogram:",labels.len(),labels.len()+1+comb).unwrap();
    for (name, count) in t.counts.iter().collect::<Map<_, _>>() {
        writeln!(report, "  {name}: {count}").unwrap();
    }
    report.push_str("RESULT: PASS\n");
    write_text(&a.report, &report)?;
    Ok(report)
}
