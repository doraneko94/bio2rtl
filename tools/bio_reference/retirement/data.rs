//! Symbolically follow every abstract control edge with independently arbitrary
//! unknown FFs and fresh read buses. SAT uses only the reachable formula cone.
use super::*;
#[path = "probe.rs"]
mod probe;
pub(super) use probe::{WordDomain, observation, project, word_domain};
use std::{collections::HashMap, fmt::Write, process::Command, time::Instant};
#[derive(Hash, Eq, PartialEq, Clone, Copy)]
struct Expr(Op, usize, usize, usize);
enum Node {
    Input,
    Gate(Expr),
}
#[derive(Default)]
struct Logic {
    nodes: Vec<Node>,
    shared: HashMap<Expr, usize>,
}
fn bit(g: &mut Logic, v: &[usize], i: usize) -> usize {
    if i == 2 { g.var() } else { v[i] }
}
impl Logic {
    fn tick(&mut self, n: &Network, qs: &[usize], choice: u8, hold: u8) -> Vec<usize> {
        let mut v = vec![0; n.size];
        v[1] = 1;
        for &id in &n.inputs {
            v[id] = self.var();
        }
        v[n.ports["rst"][0]] = 0;
        if let Some(port) = n.ports.get("memory_hold") {
            v[port[0]] = if hold == X {
                self.var()
            } else {
                usize::from(hold)
            };
        }

        v[n.ports["take"][0]] = if choice == X {
            self.var()
        } else {
            usize::from(choice)
        };
        for (&x, &(out, _)) in qs.iter().zip(&n.ff) {
            v[out] = x;
        }
        for g in &n.gates {
            let (a, b, s) = (bit(self, &v, g.a), bit(self, &v, g.b), bit(self, &v, g.s));
            v[g.y] = self.gate(g.op, a, b, s);
        }
        v
    }

    fn constrain(&mut self, guard: usize, enabled: usize, actual: usize, choice: u8) -> usize {
        if choice == X {
            return guard;
        }
        let expected = if choice == 1 {
            actual
        } else {
            self.gate(Op::Not, actual, 0, 0)
        };
        let inactive = self.gate(Op::Not, enabled, 0, 0);
        let accepted = self.gate(Op::Or, inactive, expected, 0);
        self.gate(Op::And, guard, accepted, 0)
    }
    fn var(&mut self) -> usize {
        let v = self.nodes.len() + 2;
        self.nodes.push(Node::Input);
        v
    }
    fn gate(&mut self, op: Op, mut a: usize, mut b: usize, s: usize) -> usize {
        if matches!(op, Op::Or | Op::And | Op::Xor) && b < a {
            std::mem::swap(&mut a, &mut b);
        }
        match op {
            Op::And if a == 0 => return 0,
            Op::And if a == 1 || a == b => return b,
            Op::Or if a == 1 => return 1,
            Op::Or if a == 0 || a == b => return b,
            Op::Xor if a == b => return 0,
            Op::Xor if a == 0 => return b,
            Op::Not if a <= 1 => return 1 - a,
            Op::Mux if a == b || s == 0 => return a,
            Op::Mux if s == 1 => return b,
            _ => (),
        }
        let e = Expr(op, a, b, s);
        *self.shared.entry(e).or_insert_with(|| {
            let id = self.nodes.len() + 2;
            self.nodes.push(Node::Gate(e));
            id
        })
    }
    fn emit(&self, roots: &[usize]) -> String {
        let mut needed = BTreeSet::new();
        let mut todo = roots.to_vec();
        while let Some(id) = todo.pop() {
            if id < 2 || !needed.insert(id) {
                continue;
            }
            if let Node::Gate(Expr(_, a, b, s)) = self.nodes[id - 2] {
                todo.extend([a, b, s]);
            }
        }
        let mut text = String::from("wire n0=0,n1=1;\n");
        let mut input = 0;
        for id in needed {
            match self.nodes[id - 2] {
                Node::Input => {
                    writeln!(text, "wire n{id}=free[{input}];").unwrap();
                    input += 1;
                }
                Node::Gate(Expr(op, a, b, s)) => {
                    let expr = match op {
                        Op::And => format!("n{a}&n{b}"),
                        Op::Or => format!("n{a}|n{b}"),
                        Op::Xor => format!("n{a}^n{b}"),
                        Op::Not => format!("~n{a}"),
                        Op::Mux => format!("n{s}?n{b}:n{a}"),
                    };
                    writeln!(text, "wire n{id}={expr};").unwrap();
                }
            }
        }
        format!(
            "module refinement(input [{}:0] free,output ok);\n{text}",
            input.max(1) - 1
        )
    }
}
fn bundle(bits: &[usize]) -> String {
    format!(
        "{{{}}}",
        bits.iter()
            .rev()
            .map(|id| format!("n{id}"))
            .collect::<Vec<_>>()
            .join(",")
    )
}
fn obligation(n: &Network, pc: u32, q: &[u8], site: &Value, rule: &str) -> Result<String> {
    let edges = advance(n, q.to_vec(), false)?;
    let mut graph = Logic::default();
    let mut roots = vec![];
    let mut checks = vec![];
    let mut queries = String::new();
    // Each branch path gets independent universally quantified arbitrary inputs.
    for (path, (target, p)) in edges.into_iter().enumerate() {
        let mut qs = q
            .iter()
            .map(|&b| if b == X { graph.var() } else { usize::from(b) })
            .collect::<Vec<_>>();
        let mut guard = 1;
        let mut write = None;
        let mut strobes = vec![];
        for (t, &choice) in p.choices.iter().enumerate() {
            let v = graph.tick(n, &qs, choice, p.memory[t]);
            let mut signal = |name: &str| {
                n.ports[name]
                    .iter()
                    .map(|&id| bit(&mut graph, &v, id))
                    .collect::<Vec<_>>()
            };
            if t == 0 {
                let a = signal("a");
                let b = signal("b");
                let ra = signal("ra");
                let rb = signal("rb");
                let ren1 = signal("ren1");
                let ren2 = signal("ren2");
                for bus in [&a, &b, &ra, &rb, &ren1, &ren2] {
                    roots.extend(bus);
                }
                writeln!(
                    queries,
                    "wire [31:0] data{path},delta{path}; wire [5:0] rd{path},ra{path},rb{path}; oracle spec{path}({}, {},rd{path},ra{path},rb{path},data{path},delta{path});",
                    bundle(&a),
                    bundle(&b)
                )?;
                checks.push(format!("(ra{path}==63 || (n{} && ra{path}=={})) && (rb{path}==63 || (n{} && rb{path}=={}))",ren1[0],bundle(&ra),ren2[0],bundle(&rb)));
            }
            let wen = signal("wen")[0];
            let wd = signal("wd");
            let should_write = p.write_clocks.contains(&t);
            roots.push(wen);
            strobes.push(format!("n{wen}==1'b{}", u8::from(should_write)));
            if should_write {
                let wa = signal("wa");
                roots.extend(&wa);
                strobes.push(format!("rd{path}=={}", bundle(&wa)));
                if write.replace(wd).is_some() {
                    return Err("repeated write".into());
                }
            }
            guard = graph.constrain(
                guard,
                v[n.ports["cmp_active"][0]],
                v[n.ports["predicate"][0]],
                choice,
            );
            if let Some(req) = n.ports.get("hold_required") {
                guard = graph.constrain(guard, v[req[0]], v[n.ports["halt"][0]], p.memory[t]);
            }
            for (&(clock, wire), &value) in &p.conditions {
                if clock == t {
                    guard = graph.constrain(guard, 1, v[wire], value);
                }
            }
            qs = n.ff.iter().map(|(_, i)| bit(&mut graph, &v, *i)).collect();
        }
        if p.conditions.keys().any(|(clock, _)| *clock == p.cycles) {
            let v = graph.tick(n, &qs, X, 0);
            for (&(clock, wire), &value) in &p.conditions {
                if clock == p.cycles {
                    guard = graph.constrain(guard, 1, v[wire], value);
                }
            }
        }
        roots.push(guard);
        let mut terms = vec![format!("delta{path}==32'h{:08x}", target.wrapping_sub(pc))];
        terms.extend(strobes);
        if let Some(w) = write {
            roots.extend(&w);
            terms.push(format!("data{path}=={}", bundle(&w)));
        }
        checks.push(format!("(!n{guard} || ({}))", terms.join(" && ")));
    }
    if site["word"].as_u64().is_none() || checks.is_empty() {
        return Err("empty obligation".into());
    }
    let mut v = String::from(rule);
    v.push_str(&graph.emit(&roots));
    v.push_str(&queries);
    writeln!(v, "assign ok=({}); endmodule", checks.join(") && ("))?;
    Ok(v)
}
pub(super) fn prove(
    n: &Network,
    states: &BTreeMap<u32, Vec<u8>>,
    rules: &Value,
    dir: &Path,
    exe: &str,
) -> Result<Value> {
    let exe = if Path::new(exe).components().count() > 1 {
        fs::canonicalize(exe)?
    } else {
        exe.into()
    };
    let indexed = rules["included"]
        .as_array()
        .ok_or("missing rules")?
        .iter()
        .map(|r| {
            Ok((
                r["word"].as_u64().ok_or("no word")?,
                r["rule"].as_str().ok_or("no rule")?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let start = Instant::now();
    let mut count = 0;
    for (&pc, q) in states {
        let at = &rules["sites"][pc.to_string()];
        let code = obligation(
            n,
            pc,
            q,
            at,
            indexed[&at["word"].as_u64().ok_or("missing instruction")?],
        )?;
        let path = dir.join(format!("refine-{pc:04x}"));
        fs::create_dir_all(&path)?;
        fs::write(path.join("miter.v"), code)?;
        let log = fs::File::create(path.join("proof.log"))?;
        let prefix = "read_verilog miter.v; hierarchy -check -top refinement; proc; flatten; opt; check -assert; sat -prove ok 1 -show-inputs";
        let run = |query: &str, log: &fs::File| -> Result<bool> {
            Ok(Command::new(&exe)
                .current_dir(&path)
                .args(["-Q", "-p", query])
                .stdout(log.try_clone()?)
                .stderr(log.try_clone()?)
                .status()?
                .success())
        };
        if !run(&format!("{prefix} -verify"), &log)? {
            let fault_log = fs::File::create(path.join("counterexample.log"))?;
            if !run(
                &format!("{prefix} -falsify -dump_json mismatch.json"),
                &fault_log,
            )? {
                return Err(format!("failed to obtain SAT verdict at {pc:#x}").into());
            }
            let witness = path.join("mismatch.json");
            let model: Value = serde_json::from_slice(&fs::read(&witness)?)?;
            if model["signal"].as_array().is_none_or(Vec::is_empty) {
                return Err("SAT counterexample has no signal trace".into());
            }
            fs::copy(&witness, dir.join("counterexample.json"))?;
            fs::write(
                dir.join("result.json"),
                serde_json::to_string_pretty(&json!({
                    "status":"FAIL","pc":pc,"counterexample":"counterexample.json"
                }))? + "\n",
            )?;
            return Err(format!(
                "data or successor disagreement at {pc:#x}: {}",
                path.display()
            )
            .into());
        }
        count += 1;
    }
    Ok(
        json!({"status":"PASS","proved_instruction_boundaries":count,"seconds":start.elapsed().as_secs_f64()}),
    )
}
