//! Map technology-neutral Boolean expressions to TR-1um gates, sharing prior logic.
pub(crate) mod area;
use crate::boolean::Expr;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

type Result<T> = std::result::Result<T, String>;
type Nets = IndexMap<String, String>;
const INVERTER_CELL: &str = "INV_X1";
const INVERTER_INPUT: &str = "A";

fn output_pins<T>(inputs: impl IntoIterator<Item = (String, T)>, out: T) -> IndexMap<String, T> {
    let mut pins: IndexMap<_, _> = inputs.into_iter().collect();
    pins.insert("Y".into(), out);
    pins
}

/// Resolve the pins of a manually created cell without serializing the caller's net objects.
pub(crate) fn manual_pins(input_pins: Option<Vec<String>>) -> Value {
    let (typ, inputs) = match input_pins {
        Some(inputs) => (None, inputs),
        None => (Some(INVERTER_CELL), vec![INVERTER_INPUT.to_owned()]),
    };
    let inputs = inputs
        .into_iter()
        .enumerate()
        .map(|(i, pin)| (pin, Some(i)));
    let pins: Vec<_> = output_pins(inputs, None).into_iter().collect();
    serde_json::json!({"type":typ, "pins":pins})
}

#[derive(Serialize)]
pub struct Gate {
    typ: String,
    out: String,
    pins: Nets,
}
#[derive(Default)]
struct Mapper {
    first_gate: usize,
    complements: Nets,
    memo: IndexMap<(Expr, bool), String>,
    cells: Vec<Gate>,
}
impl Mapper {
    fn gate(&mut self, typ: &str, inputs: impl IntoIterator<Item = (String, String)>) -> String {
        let out = format!("n_{:04}", self.first_gate + self.cells.len() + 1);
        self.cells.push(Gate {
            typ: typ.into(),
            pins: output_pins(inputs, out.clone()),
            out: out.clone(),
        });
        out
    }
    fn inv(&mut self, a: String) -> String {
        self.gate(INVERTER_CELL, [(INVERTER_INPUT.into(), a)])
    }
    fn associative(&mut self, and: bool, neg: bool, nets: Vec<String>) -> String {
        let count = nets.len();
        let tag = match (and, neg) {
            (true, false) => format!("AND{count}_X1"),
            (true, true) => format!("NAND{count}"),
            (false, false) => format!("OR{count}"),
            (false, true) => format!("NOR{count}"),
        };
        self.gate(
            &tag,
            nets.into_iter()
                .enumerate()
                .map(|(i, n)| (((b'A' + i as u8) as char).to_string(), n)),
        )
    }
    fn combine(&mut self, and: bool, xs: &[Expr], neg: bool) -> String {
        if !neg && xs.len() >= 3 {
            let all: HashSet<_> = xs.iter().collect();
            let mut best: Option<(&[Expr], &String)> = None;
            for ((e, negative), net) in &self.memo {
                if *negative {
                    continue;
                }
                let sub = match e {
                    Expr::And(es) if and => es,
                    Expr::Or(es) if !and => es,
                    _ => continue,
                };
                if sub.len() >= 2
                    && sub.len() < all.len()
                    && best.is_none_or(|(s, _)| sub.len() > s.len())
                    && sub.iter().all(|x| all.contains(x))
                {
                    best = Some((sub, net));
                }
            }
            if let Some((sub, net)) = best
                && xs.len() - sub.len() <= 3
            {
                let mut ins = vec![net.clone()];
                let rest: Vec<_> = xs.iter().filter(|x| !sub.contains(x)).collect();
                ins.extend(rest.into_iter().map(|x| self.map(x, false)));
                return self.associative(and, false, ins);
            }
        }
        let ins: Vec<_> = xs.iter().map(|x| self.map(x, false)).collect();
        if ins.len() <= 4 {
            return self.associative(and, neg, ins);
        }
        let mut q = VecDeque::from(ins);
        while q.len() > 1 {
            let chunk = q.drain(..q.len().min(4)).collect();
            let n = self.associative(and, false, chunk);
            q.push_back(n);
        }
        let n = q.pop_front().expect("nonempty gate tree");
        if neg { self.inv(n) } else { n }
    }
    fn map(&mut self, expr: &Expr, neg: bool) -> String {
        let e = expr.clone().canon();
        let key = (e.clone(), neg);
        if let Some(n) = self.memo.get(&key) {
            return n.clone();
        }
        let net = match e {
            Expr::Const(b) => format!("1'b{}", u8::from(b ^ neg)),
            Expr::Var(n) => {
                if !neg {
                    n
                } else if let Some(v) = self.complements.get(&n) {
                    v.clone()
                } else {
                    self.inv(n)
                }
            }
            Expr::Not(a) => self.map(&a, !neg),
            Expr::And(xs) => self.combine(true, &xs, neg),
            Expr::Or(xs) => self.combine(false, &xs, neg),
            Expr::Xor(a, b) | Expr::Xnor(a, b) => {
                let xnor = matches!(&key.0, Expr::Xnor(..)) ^ neg;
                let a = self.map(&a, false);
                let b = self.map(&b, false);
                self.gate(
                    if xnor { "XNOR2" } else { "XOR2" },
                    [("A".into(), a), ("B".into(), b)],
                )
            }
            Expr::Mux(s, a, b) => {
                let s = self.map(&s, false);
                let a = self.map(&a, neg);
                let b = self.map(&b, neg);
                self.gate("MUX2", [("A".into(), a), ("B".into(), b), ("S".into(), s)])
            }
        };
        self.memo.insert(key, net.clone());
        net
    }
}
#[derive(Deserialize)]
pub(crate) struct Step {
    expression: Value,
    negative: bool,
    complements: Nets,
    first_gate: usize,
    memo: Vec<(Value, bool, String)>,
}

#[derive(Serialize)]
pub(crate) struct MappedStep {
    net: String,
    cells: Vec<Gate>,
    memo: Vec<(Value, bool, String)>,
}

pub(crate) fn map_step(input: Step) -> Result<MappedStep> {
    let previous = input.memo.len();
    let mut mapper = Mapper {
        first_gate: input.first_gate,
        complements: input.complements,
        ..Mapper::default()
    };
    for (expression, negative, net) in input.memo {
        mapper
            .memo
            .insert((Expr::parse(&expression)?, negative), net);
    }
    let net = mapper.map(&Expr::parse(&input.expression)?, input.negative);
    Ok(MappedStep {
        net,
        cells: mapper.cells,
        memo: mapper
            .memo
            .into_iter()
            .skip(previous)
            .map(|((e, negative), net)| (e.json(), negative, net))
            .collect(),
    })
}

#[derive(Deserialize)]
pub struct Logic {
    expressions: Vec<(Value, bool)>,
    #[serde(default)]
    complements: Nets,
}
#[derive(Serialize)]
pub struct Network {
    nets: Vec<String>,
    cells: Vec<Gate>,
}
pub(crate) fn expression_cost(
    expr: &Expr,
    complements: &Nets,
    area: &BTreeMap<String, f64>,
) -> Result<(usize, f64)> {
    let mut mapper = Mapper {
        complements: complements.clone(),
        ..Mapper::default()
    };
    mapper.map(expr, false);
    let total = area::total(mapper.cells.iter().map(|cell| cell.typ.as_str()), area)?;
    Ok((mapper.cells.len(), total))
}
pub fn synthesize(input: Logic) -> Result<Network> {
    let mut m = Mapper {
        complements: input.complements,
        ..Mapper::default()
    };
    let mut nets = Vec::new();
    for (v, neg) in input.expressions {
        nets.push(m.map(&Expr::parse(&v)?, neg));
    }
    Ok(Network {
        nets,
        cells: m.cells,
    })
}

#[derive(Deserialize)]
struct Dff {
    q: String,
    qb: String,
    clock: String,
    reset: String,
    d_expr: Value,
}
#[derive(Deserialize)]
struct Primitive {
    kind: String,
    implementation_class: String,
    input: String,
    output: String,
    input_expr: Option<Value>,
}
#[derive(Deserialize)]
struct Latch {
    q: String,
    qb: String,
    implementation_class: String,
    set_inputs: Vec<String>,
    reset_inputs: Vec<String>,
    #[serde(default)]
    set_input_exprs: IndexMap<String, Value>,
    #[serde(default)]
    reset_input_exprs: IndexMap<String, Value>,
}
#[derive(Deserialize)]
struct Contract {
    component_class: String,
    #[serde(default)]
    complements: Nets,
    #[serde(default)]
    interface_inputs: Vec<String>,
    #[serde(default)]
    dffs: Vec<Dff>,
    #[serde(default)]
    primitives: Vec<Primitive>,
    #[serde(default)]
    latches: Vec<Latch>,
    #[serde(default)]
    combinational_outputs: BTreeMap<String, Value>,
}
#[derive(Deserialize)]
pub struct Job {
    contract: Contract,
    component: Option<String>,
    name_prefix: String,
    primitive_library: Option<Value>,
}
pub use crate::physical::Cell;
pub(crate) fn map_cells(
    contract_value: &Value,
    component: &str,
    prefix: &str,
    library: Option<&Value>,
) -> Result<Vec<Cell>> {
    let c = serde_json::from_value(contract_value.clone()).map_err(|e| e.to_string())?;
    contract(Job {
        contract: c,
        component: Some(component.into()),
        name_prefix: prefix.into(),
        primitive_library: library.cloned(),
    })
}
fn ordered(comb: &BTreeMap<String, Value>) -> Result<Vec<(String, Expr)>> {
    let mut rest = BTreeMap::new();
    for (n, v) in comb {
        let e = Expr::parse(v)?;
        let mut ds = BTreeSet::new();
        e.variables(&mut ds);
        ds.retain(|k| k != n && comb.contains_key(k));
        rest.insert(n.clone(), (e, ds));
    }
    let mut result = Vec::new();
    while !rest.is_empty() {
        let ready: Vec<_> = rest
            .iter()
            .filter(|(_, (_, ds))| ds.iter().all(|n| !rest.contains_key(n)))
            .map(|(n, _)| n.clone())
            .collect();
        if ready.is_empty() {
            return Err(format!(
                "combinational named-node dependency cycle: {:?}",
                rest.keys()
            ));
        }
        for n in ready {
            let (e, _) = rest.remove(&n).unwrap();
            result.push((n, e));
        }
    }
    Ok(result)
}
fn text(v: &Value) -> Result<&str> {
    v.as_str()
        .ok_or_else(|| format!("missing technology pin or cell name: {v}"))
}

pub fn contract(job: Job) -> Result<Vec<Cell>> {
    let c = job.contract;
    let comp = job
        .component
        .filter(|s| !s.is_empty())
        .unwrap_or(c.component_class);
    let prefix = &job.name_prefix;
    let mut primary: BTreeSet<_> = c.interface_inputs.iter().cloned().collect();
    let mut m = Mapper {
        complements: c.complements,
        ..Mapper::default()
    };
    for d in &c.dffs {
        m.complements.insert(d.q.clone(), d.qb.clone());
    }
    for d in &c.dffs {
        m.complements.insert(d.qb.clone(), d.q.clone());
        primary.extend([d.q.clone(), d.qb.clone()]);
    }
    let mut desired = Nets::new();
    for (out, e) in ordered(&c.combinational_outputs)? {
        desired.insert(out, m.map(&e, false));
    }
    let mut driver = |n: &str, v: &Value| -> Result<()> {
        let e = Expr::parse(v)?;
        if e.clone().canon() != Expr::Var(n.into()) {
            desired.insert(n.into(), m.map(&e, false));
        }
        Ok(())
    };
    for p in &c.primitives {
        primary.insert(p.output.clone());
        if let Some(v) = &p.input_expr {
            driver(&p.input, v)?;
        }
    }
    for l in &c.latches {
        primary.extend([l.q.clone(), l.qb.clone()]);
        let mut drivers = l.set_input_exprs.clone();
        drivers.extend(l.reset_input_exprs.clone());
        for (n, v) in drivers {
            driver(&n, &v)?;
        }
    }
    let mut data = Vec::new();
    for d in &c.dffs {
        data.push(m.map(&Expr::parse(&d.d_expr)?, false));
    }
    let mut rename = Nets::new();
    for (dst, src) in desired {
        if src == dst || src.starts_with("1'b") {
            continue;
        }
        if primary.contains(&src) {
            return Err(format!(
                "contract output aliases primary net {src} -> {dst}"
            ));
        }
        rename.insert(src, dst);
    }
    for gate in &m.cells {
        if !primary.contains(&gate.out) {
            rename
                .entry(gate.out.clone())
                .or_insert_with(|| format!("{prefix}_{}", gate.out));
        }
    }
    let ren = |n: String| rename.get(&n).cloned().unwrap_or(n);
    let mut cells = Vec::new();
    for gate in m.cells {
        let name = format!("{prefix}_{:03}_{}", cells.len(), gate.typ.to_lowercase());
        let ports = gate.pins.into_iter().map(|(p, n)| (p, ren(n))).collect();
        cells.push(Cell {
            component: Some(comp.clone()),
            extra: Default::default(),
            name,
            kind: gate.typ,
            ports,
        });
    }
    for (d, n) in c.dffs.into_iter().zip(data) {
        let ports = [
            ("CK", d.clock),
            ("D", ren(n)),
            ("Q", d.q),
            ("QB", d.qb),
            ("RST", d.reset),
        ]
        .into_iter()
        .map(|(p, n)| (p.into(), n))
        .collect();
        cells.push(Cell {
            component: Some(comp.clone()),
            extra: Default::default(),
            name: format!("{prefix}_{:03}_dffr", cells.len()),
            kind: "DFFR".into(),
            ports,
        });
    }
    if let Some(lib) = job.primitive_library {
        for (i, p) in c.primitives.into_iter().enumerate() {
            let imp = &lib["primitives"][&p.kind]["implementations"][&p.implementation_class];
            let ports = [
                (text(&imp["ports"]["input"])?.into(), p.input),
                (text(&imp["ports"]["output"])?.into(), p.output),
            ]
            .into_iter()
            .collect();
            cells.push(Cell {
                component: Some(comp.clone()),
                extra: Default::default(),
                name: format!("{prefix}_prim_{i:03}_{}", p.kind),
                kind: text(&imp["cell"])?.into(),
                ports,
            });
        }
        for (i, l) in c.latches.into_iter().enumerate() {
            let imp =
                &lib["primitives"]["set_reset_latch"]["implementations"][&l.implementation_class];
            for (side, ext, out, feedback) in [
                ("reset", l.reset_inputs, &l.q, &l.qb),
                ("set", l.set_inputs, &l.qb, &l.q),
            ] {
                let count = ext.len() + 1;
                let kind = text(&imp["cells_by_total_inputs"][count.to_string()])?;
                let mut ports = Nets::new();
                for (j, n) in ext.into_iter().chain([feedback.clone()]).enumerate() {
                    ports.insert(text(&imp["input_pins"][j])?.into(), n);
                }
                ports.insert(text(&imp["output_pin"])?.into(), out.clone());
                cells.push(Cell {
                    component: Some(comp.clone()),
                    extra: Default::default(),
                    name: format!("{prefix}_latch_{i:03}_{side}"),
                    kind: kind.into(),
                    ports,
                });
            }
        }
    }
    Ok(cells)
}
