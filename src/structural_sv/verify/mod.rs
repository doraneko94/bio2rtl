//! Prove the candidate's state inputs and outputs and audit drivers and combinational cycles.
mod netlist;
pub(crate) mod pair;
use super::*;
use crate::event_relation::quoted_name;
use bdd::{Bdd, Id};
use netlist::{Evaluation, Netlist};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Parser)]
struct Verify {
    #[arg(long)]
    behavioral: PathBuf,
    #[arg(long)]
    candidate: PathBuf,
    #[arg(long)]
    json: PathBuf,
    #[arg(long)]
    txt: PathBuf,
}
struct Output<'a> {
    lhs: &'a str,
    rhs: &'a str,
}
fn output_rows(text: &str) -> Vec<Output<'_>> {
    static ASSIGN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?ms)^\s*assign\s+([^=;]+?)\s*=\s*(.*?);").unwrap());
    ASSIGN
        .captures_iter(text)
        .filter_map(|c| {
            let (_, [lhs, rhs]) = c.extract();
            let lhs = lhs.trim();
            (lhs.starts_with("gpio_out") || lhs.starts_with("gpio_oe")).then_some(Output {
                lhs,
                rhs: rhs.trim(),
            })
        })
        .collect()
}
fn output_functions(rows: &[Output], ev: &mut Evaluation) -> Result<[Vec<Id>; 2]> {
    let mut nets = [vec![None; 32], vec![None; 32]];
    let mut whole = [None, None];
    for row in rows {
        for (port, p) in ["gpio_out", "gpio_oe"].into_iter().enumerate() {
            if row.lhs == p {
                whole[port] = Some(ev.output_expression(&syntax::parse(row.rhs)?)?);
            } else if let Some(index) = row
                .lhs
                .strip_prefix(p)
                .and_then(|s| s.strip_prefix('['))
                .and_then(|s| s.strip_suffix(']'))
                .and_then(|s| s.parse::<usize>().ok())
            {
                *nets[port]
                    .get_mut(index)
                    .ok_or("IndexError('list assignment index out of range')")? = Some(
                    *ev.output_expression(&syntax::parse(row.rhs)?)?
                        .first()
                        .ok_or("IndexError('tuple index out of range')")?,
                );
            }
        }
    }
    let mut outputs = [Vec::new(), Vec::new()];
    for i in 0..2 {
        outputs[i] = if let Some(mut v) = whole[i].take() {
            v.resize(32, 0);
            v
        } else {
            nets[i]
                .iter()
                .copied()
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| {
                    format!(
                        "ValueError('incomplete output driver {}')",
                        ["gpio_out", "gpio_oe"][i]
                    )
                })?
        };
    }
    Ok(outputs)
}

fn prove(text: &str, state: &state::StateInfo, c: &dag::Circuit) -> Result<Value> {
    let states = state
        .order
        .iter()
        .flat_map(|r| (0..state.widths[r]).map(move |i| label(r, i)))
        .collect::<Vec<_>>();
    let variables = states
        .iter()
        .cloned()
        .chain((0..32).map(|i| label("gpio_in", i)))
        .chain(["clk".into(), "reset".into()])
        .collect::<Set<_>>();
    let mut bdd = Bdd::new(variables);
    let mut memo = vec![None; c.graph.nodes.len()];
    let mut eval = |bits: &[dag::Lit]| {
        bits.iter()
            .map(|&l| bdd.function(&c.graph, l, &mut memo))
            .collect::<Result<Vec<_>>>()
    };
    let next = eval(&c.next)?;
    let src_out = [eval(&c.outputs[0])?, eval(&c.outputs[1])?];
    let netlist = Netlist::read(text);
    let cycles = netlist.cycles();
    let mut ev = Evaluation::new(&netlist, &mut bdd, &states);
    let mut bindings: Map<&str, Vec<_>> = Map::new();
    for (&instance, cell) in &netlist.ffs {
        for (pin, inv) in [("Q", false), ("QB", true)] {
            if let Some(n) = cell.pins.get(pin) {
                bindings.entry(*n).or_default().push((instance, cell, inv));
            }
        }
    }
    let resets = state
        .order
        .iter()
        .flat_map(|r| state.reset[r].iter().copied());
    let mut state_rows = Vec::new();
    let mut used = Set::new();
    for ((state, expected), source_d) in states.iter().zip(resets).zip(next) {
        let base = qbase(state);
        let options = bindings.get(base.as_str()).map_or(&[][..], Vec::as_slice);
        let [(inst, cell, inverted)] = options else {
            state_rows.push(json!({"state":state,"pass":false,"reason":"logical_state_port_match","matches":options.len()}));
            continue;
        };
        used.insert(*inst);
        let pin = if cell.typ == "DFFR" { "RST" } else { "SET" };
        let async_net = cell.pins.get(pin);
        let actual = *inverted ^ (cell.typ == "DFFS");
        let expected_d = if *inverted {
            ev.bdd.not(source_d)
        } else {
            source_d
        };
        let mut check = || -> Result<(bool, bool, bool)> {
            let d = ev.net(cell.pins.get("D").ok_or("KeyError('D')")?)? == expected_d;
            let clk = ev.net(cell.pins.get("CK").ok_or("KeyError('CK')")?)? == ev.bdd.vars["clk"];
            Ok((d, clk, async_net == Some(&"reset")))
        };
        let (d, clk, async_ok, error) = match check() {
            Ok((d, clk, a)) => (d, clk, a, String::new()),
            Err(e) => (false, false, false, e),
        };
        let both = ["Q", "QB"]
            .iter()
            .all(|p| cell.pins.get(*p).is_some_and(|v| !v.is_empty()));
        state_rows.push(json!({"state":state,"instance":inst,"type":cell.typ,"logical_on_qb":inverted,"d_pass":d,"ck_pass":clk,"async_pin":pin,"async_net":async_net,"async_pass":async_ok,"reset_expected":u8::from(expected),"reset_actual":u8::from(actual),"reset_pass":expected==actual,"q_qb_present":both,"error":error,"pass":d&&clk&&async_ok&&actual==expected&&both}));
    }
    let extras = netlist
        .ffs
        .keys()
        .filter(|n| !used.contains(**n))
        .copied()
        .collect::<Set<_>>();
    let assignments = output_rows(text);
    let (out_rows, out_error) = match output_functions(&assignments, &mut ev) {
        Ok(outputs) => {
            let mut rows = Vec::new();
            for (i, port) in ["gpio_out", "gpio_oe"].iter().enumerate() {
                for (bit, (a, b)) in src_out[i].iter().zip(&outputs[i]).enumerate() {
                    rows.push(json!({"output":label(port,bit),"pass":a==b}));
                }
            }
            (rows, String::new())
        }
        Err(e) => (vec![], e),
    };
    let legal = |n: &str| {
        netlist.drivers.contains_key(n)
            || ev.logical.contains_key(n)
            || matches!(n, "gpio_in" | "clk" | "reset")
            || (0..32).any(|i| n == label("gpio_in", i))
    };
    let mut missing = Vec::new();
    for (loc, n) in &netlist.refs {
        if !matches!(*n, "1'b0" | "1'b1" | "1'h0" | "1'h1") && !legal(n) {
            missing.push(json!({"where":loc,"net":n}));
        }
    }
    static ID: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b[A-Za-z_$][\w$]*(?:\[\d+\])?").unwrap());
    static DIGITS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[bhd][0-9A-Fa-fxXzZ]+$").unwrap());
    for row in assignments {
        for m in ID.find_iter(row.rhs) {
            let n = m.as_str();
            if !DIGITS.is_match(n)
                && !matches!(n, "gpio_out" | "gpio_oe")
                && !n.starts_with("gpio_in[")
                && !legal(n)
            {
                missing.push(json!({"where":format!("assign {}",row.lhs),"net":n}));
            }
        }
    }
    let multiple = netlist
        .drivers
        .iter()
        .filter(|(_, v)| v.len() != 1)
        .collect::<Map<_, _>>();
    let check = |rows: &[Value]| rows.iter().all(|r| r["pass"] == true);
    let state_pass = check(&state_rows) && extras.is_empty() && state_rows.len() == states.len();
    let outputs_pass = out_rows.len() == 64 && check(&out_rows);
    let drivers_pass = missing.is_empty() && multiple.is_empty();
    let ok = state_pass && outputs_pass && drivers_pass && cycles["pass"] == true;
    Ok(
        json!({"version":"bio2rtl-structural-strict-v1","state_bits":states.len(),"ff_count":netlist.ffs.len(),"state_rows":state_rows,"extra_ffs":extras,"output_rows":out_rows,"output_error":out_error,"missing_drivers":missing,"multiple_drivers":multiple,"bdd_variables":ev.bdd.vars.len(),"bdd_nodes":ev.bdd.len(),"combinational_cycle_audit":cycles,"checks":{"state_sequential":state_pass,"output_boolean":outputs_pass,"driver_integrity":drivers_pass,"combinational_acyclic":cycles["pass"]},"result":if ok{"PASS"}else{"FAIL"}}),
    )
}

pub(crate) fn run(argv: &[OsString]) -> Result<(String, u8)> {
    let a = Verify::parse_from(argv);
    let (state, c) = source_circuit(&a.behavioral)?;
    let text = fs::read_to_string(&a.candidate).map_err(|e| e.to_string())?;
    let mut proof = prove(&text, &state, &c)?;
    proof["behavioral"] = json!(a.behavioral);
    proof["candidate"] = json!(a.candidate);
    let (states, out) = (
        crate::semantic_json::items(&proof["state_rows"]),
        crate::semantic_json::items(&proof["output_rows"]),
    );
    let count = |rows: &[Value]| rows.iter().filter(|r| r["pass"] == true).count();
    let report = format!(
        "BIO2RTL STRICT STRUCTURAL VERIFIER\n{}\nbehavioral: {}\ncandidate : {}\nstate D/CK/async/reset: {}/{}\nextra FFs: {}\ngpio_out/gpio_oe Boolean: {}/{}\nmissing drivers: {}\nmultiple drivers: {}\ncombinational cycle remaining nets: {}\nBDD nodes: {}\nRESULT: {}\n",
        "=".repeat(88),
        a.behavioral.display(),
        a.candidate.display(),
        count(states),
        states.len(),
        crate::semantic_json::items(&proof["extra_ffs"]).len(),
        count(out),
        out.len(),
        crate::semantic_json::items(&proof["missing_drivers"]).len(),
        proof["multiple_drivers"].as_object().unwrap().len(),
        proof["combinational_cycle_audit"]["remaining_count"],
        proof["bdd_nodes"],
        proof["result"].as_str().unwrap()
    );
    write_json(&a.json, &proof)?;
    write_text(&a.txt, &report)?;
    Ok((report, if proof["result"] == "PASS" { 0 } else { 2 }))
}
