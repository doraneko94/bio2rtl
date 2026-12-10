use super::*;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Stdio},
};

pub(super) struct Service {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Service {
    pub(super) fn new(binary: &Path) -> Result<Self> {
        let mut child = Command::new(binary)
            .arg("logic-service")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().ok_or("missing compiler stdin")?;
        let output = BufReader::new(child.stdout.take().ok_or("missing compiler stdout")?);
        Ok(Self {
            child,
            input,
            output,
        })
    }
    fn query(&mut self, op: &str, input: &Value) -> Result<String> {
        serde_json::to_writer(&mut self.input, &json!({"op":op,"input":input}))?;
        writeln!(self.input)?;
        self.input.flush()?;
        let mut line = String::new();
        if self.output.read_line(&mut line)? == 0 {
            return Err("logic service closed its output".into());
        }
        Ok(line)
    }
    fn value(&mut self, op: &str, input: &Value) -> Result<Value> {
        let reply: Value = serde_json::from_str(&self.query(op, input)?)?;
        reply
            .get("result")
            .cloned()
            .ok_or_else(|| format!("logic service rejected input: {reply}").into())
    }
}
fn canonical(v: &Value) -> Result<Vec<u8>> {
    let mut b = serde_json::to_vec(v)?;
    b.push(b'\n');
    Ok(b)
}
#[derive(Deserialize)]
struct Table {
    names: Vec<String>,
    values: Vec<u8>,
    expected: Vec<String>,
}
#[derive(Deserialize)]
struct Corpus {
    exhaustive_sha256: Vec<String>,
    random_tables: Vec<Table>,
    synthesis: Network,
}
#[derive(Deserialize)]
struct Network {
    expected: String,
    nodes: Vec<Vec<Value>>,
    roots: Vec<(usize, bool)>,
    complements: Value,
}

fn minimize(
    service: &mut Service,
    names: &[String],
    values: &[u8],
    limits: &[Option<i32>],
) -> Result<Vec<Vec<u8>>> {
    let mut ones = Vec::new();
    let mut dont = Vec::new();
    for (idx, &val) in values.iter().enumerate() {
        let bits = || {
            (0..names.len())
                .rev()
                .map(|bit| (idx >> bit) & 1)
                .collect::<Vec<_>>()
        };
        match val {
            1 => ones.push(bits()),
            2 => dont.push(bits()),
            0 => (),
            _ => return Err("invalid ternary fixture".into()),
        }
    }
    let mut out = Vec::new();
    for limit in limits {
        out.push(canonical(&service.value(
            "minimize",
            &json!({"names":names,"ones":ones,"dontcares":dont,"candidates":limit}),
        )?)?);
    }
    Ok(out)
}
pub(super) fn tables(service: &mut Service) -> Result<()> {
    let f: Corpus = serde_json::from_str(include_str!("truth.json"))?;
    let names = ["z", "a", "in[0]"].map(String::from);
    for (n, expected) in f.exhaustive_sha256.iter().enumerate() {
        let rows = 1 << n;
        let mut digest = Sha256::new();
        for mut index in 0..3usize.pow(rows as u32) {
            let mut values = vec![0; rows];
            for slot in values.iter_mut().rev() {
                *slot = (index % 3) as u8;
                index /= 3;
            }
            for result in minimize(service, &names[..n], &values, &[None, Some(3)])? {
                digest.update(result);
            }
        }
        assert_eq!(
            format!("{:x}", digest.finalize()),
            *expected,
            "ternary tables with {n} inputs"
        );
    }
    assert_eq!(f.random_tables.len(), 120);
    for table in &f.random_tables {
        let output = minimize(
            service,
            &table.names,
            &table.values,
            &[None, Some(0), Some(1), Some(2), Some(32)],
        )?;
        let digests = output
            .iter()
            .map(|b| format!("{:x}", Sha256::digest(b)))
            .collect::<Vec<_>>();
        assert_eq!(digests, table.expected, "{:?}", table.names);
    }
    let network = f.synthesis;
    let mut values: Vec<Value> = Vec::new();
    for row in network.nodes {
        let op = row[0].as_str().ok_or("missing operation")?;
        if matches!(op, "VAR" | "CONST") {
            values.push(Value::Array(row));
            continue;
        }
        let args = row[1..]
            .iter()
            .map(|id| {
                values
                    .get(id.as_u64().ok_or("invalid expression reference")? as usize)
                    .cloned()
                    .ok_or("undefined expression")
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let expanded = if matches!(op, "AND" | "OR") {
            json!([op, args])
        } else {
            Value::Array(std::iter::once(json!(op)).chain(args).collect())
        };
        values.push(expanded);
    }
    let roots = network
        .roots
        .iter()
        .map(|(id, neg)| json!([values[*id], neg]))
        .collect::<Vec<_>>();
    assert_eq!(roots.len(), 167);
    let result = service.value(
        "synthesize",
        &json!({"complements":network.complements,"expressions":roots}),
    )?;
    assert_eq!(
        format!("{:x}", Sha256::digest(canonical(&result)?)),
        network.expected
    );
    println!(
        "All 13,908 truth table queries and 167 mapped expressions match the Python regression."
    );
    Ok(())
}
const MAP: &str = r#"from bio2rtl.boolean_contract import map_boolean_sequential_contract, map_neutral_component_contract
import json, sys
with open(sys.argv[1]) as f: contract = json.load(f)
if len(sys.argv) == 3:
    with open(sys.argv[2]) as f: result = map_neutral_component_contract(contract, {}, json.load(f))
else:
    result = map_boolean_sequential_contract(contract, {})
print(json.dumps(result))"#;
#[derive(Deserialize)]
struct Reply {
    result: Vec<bio2rtl::physical::Cell>,
}
pub(super) fn contracts(
    ctx: &Context,
    service: &mut Service,
    circuit: &Path,
    library: &Path,
    primitives: &Value,
) -> Result<()> {
    let dir = circuit.join("semantic_neutral_contracts");
    let mut count = 0;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path().canonicalize()?;
        if !path.extension().is_some_and(|x| x == "json") {
            continue;
        }
        let contract = load(&path)?;
        for tech in [false, true] {
            let mut args = vec![path.as_path()];
            if tech {
                args.push(library);
            }
            let ref_json = Context::check_output(ctx.oracle(MAP, &args)?, true)?;
            let expected: Value = serde_json::from_slice(&ref_json)?;
            let response=service.query("map_contract",&json!({"contract":contract,"component":null,"name_prefix":"fb","primitive_library":tech.then_some(primitives)}))?;
            assert_eq!(
                serde_json::from_str::<Value>(&response)?["result"],
                expected,
                "{}",
                path.display()
            );
            let original: Vec<bio2rtl::physical::Cell> = serde_json::from_slice(&ref_json)?;
            let actual: Reply = serde_json::from_str(&response)?;
            for (a, b) in actual.result.iter().zip(original) {
                assert!(
                    a.ports.keys().eq(b.ports.keys()),
                    "{} pin ordering {}",
                    path.display(),
                    a.name
                );
            }
        }
        count += 1;
    }
    if count == 0 {
        return Err(format!("no contracts under {}", circuit.display()).into());
    }
    Ok(())
}
