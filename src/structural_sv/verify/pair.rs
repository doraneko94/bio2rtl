//! Compare the state, data and clock pins of two post-mapping structural netlists.
use super::*;
use serde::Serialize;
use std::fmt::Write;

struct Design<'a> {
    netlist: Netlist<'a>,
    states: Set<&'a str>,
    complements: Map<&'a str, &'a str>,
}
impl<'a> Design<'a> {
    fn read(text: &'a str) -> Self {
        let mut states = Set::new();
        let mut complements = Map::new();
        let netlist = Netlist::read_with_ffs(text, |ff| {
            if let Some(&q) = ff.pins.get("Q").filter(|s| !s.is_empty()) {
                states.insert(q);
                if let Some(&qb) = ff.pins.get("QB").filter(|s| !s.is_empty()) {
                    complements.insert(qb, q);
                }
            }
        });
        Self {
            netlist,
            states,
            complements,
        }
    }
    fn variables(&self) -> Set<&'a str> {
        let mut vars = self.states.clone();
        let mut seen = Set::new();
        let mut pending: Vec<_> = self
            .netlist
            .ffs
            .values()
            .flat_map(|cell| {
                ["D", "CK"]
                    .into_iter()
                    .filter_map(|k| cell.pins.get(k).copied())
                    .filter(|n| !n.is_empty())
            })
            .collect();
        while let Some(n) = pending.pop() {
            if !seen.insert(n) || matches!(n, "1'b0" | "1'h0" | "1'b1" | "1'h1") {
                continue;
            }
            if let Some(&q) = self.complements.get(n) {
                vars.insert(q);
            } else if !self.states.contains(n) {
                if let Some(gate) = self.netlist.gates.get(n) {
                    pending.extend(
                        gate.pins
                            .iter()
                            .filter_map(|(&k, &v)| (k != "Y").then_some(v)),
                    );
                } else {
                    vars.insert(n);
                }
            }
        }
        vars
    }
    fn transitions(&self, bdd: &mut Bdd, order: &Set<&str>) -> Result<Vec<(Id, Id)>> {
        let mut evaluation = Evaluation::new(&self.netlist, bdd, &[]);
        evaluation.logical.extend(
            evaluation
                .bdd
                .vars
                .iter()
                .map(|(name, &v)| (name.clone(), (v, false))),
        );
        for (&qb, &q) in &self.complements {
            evaluation
                .logical
                .insert(qb.to_owned(), (evaluation.bdd.vars[q], true));
        }
        order
            .iter()
            .map(|name| {
                let pins = &self.netlist.ffs[name].pins;
                Ok((
                    evaluation.net(pins.get("D").ok_or("DFF lacks D")?)?,
                    evaluation.net(pins.get("CK").ok_or("DFF lacks CK")?)?,
                ))
            })
            .collect()
    }
}

#[derive(Parser)]
struct Args {
    #[arg(long)]
    reference: PathBuf,
    #[arg(long)]
    candidate: PathBuf,
    #[arg(long)]
    json: PathBuf,
    #[arg(long)]
    txt: PathBuf,
}
#[derive(Serialize)]
struct Row<'a> {
    instance: &'a str,
    q: Option<&'a str>,
    structural: bool,
    d_pass: bool,
    clock_pass: bool,
}
#[derive(Serialize)]
struct Report<'a> {
    reference: &'a Path,
    candidate: &'a Path,
    variables: usize,
    bdd_nodes: usize,
    checks: usize,
    passes: usize,
    rows: Vec<Row<'a>>,
    result: &'static str,
}
fn status(ok: bool) -> &'static str {
    if ok { "PASS" } else { "FAIL" }
}

pub(crate) fn run(argv: &[OsString]) -> Result<(String, u8)> {
    let args = Args::parse_from(argv);
    Ok(match compare(args) {
        Ok(result) => result,
        Err(reason) => {
            eprintln!("{reason}");
            (String::new(), 1)
        }
    })
}
fn compare(args: Args) -> Result<(String, u8)> {
    let read =
        |path: &Path| fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let reference = read(&args.reference)?;
    let candidate = read(&args.candidate)?;
    let a = Design::read(&reference);
    let b = Design::read(&candidate);
    let instances: Set<_> = a.netlist.ffs.keys().copied().collect();
    if instances != b.netlist.ffs.keys().copied().collect() {
        return Err("DFF instance sets differ".into());
    }
    let mut names = a.variables();
    names.extend(b.variables());
    let mut bdd = Bdd::new(names.into_iter().map(str::to_owned));
    let expected = a.transitions(&mut bdd, &instances)?;
    let actual = b.transitions(&mut bdd, &instances)?;
    let mut rows = Vec::new();
    let mut passes = 0;
    for ((instance, (d, ck)), (new_d, new_ck)) in instances.into_iter().zip(expected).zip(actual) {
        let left = &a.netlist.ffs[instance];
        let right = &b.netlist.ffs[instance];
        let same = |pin| left.pins.get(pin) == right.pins.get(pin);
        let structural = left.typ == right.typ
            && same("Q")
            && same("RST")
            && (!left.pins.contains_key("QB") || same("QB"));
        let d_pass = d == new_d;
        let clock_pass = ck == new_ck;
        passes += usize::from(structural && d_pass && clock_pass);
        rows.push(Row {
            instance,
            q: left.pins.get("Q").copied(),
            structural,
            d_pass,
            clock_pass,
        });
    }
    let checks = rows.len();
    let report = Report {
        reference: &args.reference,
        candidate: &args.candidate,
        variables: bdd.vars.len(),
        bdd_nodes: bdd.len(),
        checks,
        passes,
        rows,
        result: status(checks == passes),
    };
    write_json(&args.json, &report)?;
    let mut text = format!(
        "STRUCTURAL NETLIST FULL-BOOLEAN EQUIVALENCE\n{}\nreference: {}\ncandidate: {}\nvariables: {}\nBDD nodes: {}\n",
        "=".repeat(80),
        args.reference.display(),
        args.candidate.display(),
        report.variables,
        report.bdd_nodes
    );
    for r in &report.rows {
        writeln!(
            text,
            "{} Q={}: structural={} D={} CK={}",
            r.instance,
            r.q.unwrap_or("None"),
            status(r.structural),
            status(r.d_pass),
            status(r.clock_pass)
        )
        .unwrap();
    }
    writeln!(text, "CHECKS: {passes}/{checks}\nRESULT: {}", report.result).unwrap();
    write_text(&args.txt, &text)?;
    Ok((text, u8::from(passes != checks)))
}
