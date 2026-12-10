//! Replay the standalone two-wire counter diagnostic using the shared transition evaluator.
use super::*;
use crate::{
    phase_elision::domain::Domain,
    semantic_json::{int, items},
};
#[derive(Parser)]
struct Args {
    #[arg(long)]
    direct_table: PathBuf,
    #[arg(long)]
    quotient: PathBuf,
    #[arg(long)]
    ir: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long)]
    report: PathBuf,
    #[arg(long)]
    edge_cache: Option<PathBuf>,
}
type Sample = (i64, &'static str, i64, bool, i64, i64, i64);
fn sample(s: State) -> Sample {
    (
        s.0,
        if s.1 == 1 { "H" } else { "L" },
        s.2,
        s.3,
        s.4,
        s.5,
        s.6,
    )
}
fn boolean(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}
fn public(r: &Reachable) -> Value {
    let violations = r
        .violation
        .iter()
        .map(|(reg, s)| json!([format!("{reg}_READ_MISMATCH"), sample(*s)]))
        .collect::<Vec<_>>();
    json!({"pass":r.violation.is_none(),"states":r.states.len(),"edges":r.count,"queue_exhausted":r.queue_exhausted,
        "violations":violations,"p06_read_values":r.read_values[0],"p10_read_values":r.read_values[1],"max_p06_read_value":r.read_values[0].last()})
}
fn violation(r: &Reachable) -> String {
    let Some((reg, state)) = &r.violation else {
        return "[]".into();
    };
    let (code, ph, d, busy, inc, dec, count) = sample(*state);
    format!(
        "[('{reg}_READ_MISMATCH', ({code}, '{ph}', {d}, {}, {inc}, {dec}, {count}))]",
        boolean(busy)
    )
}
fn points(
    m: &Model,
    domain: &Domain,
    event: &str,
    phase: i64,
    reg: &str,
) -> Vec<(i64, &'static str)> {
    domain
        .sources
        .get(event)
        .into_iter()
        .flat_map(|s| s.keys())
        .filter(|c| m.reads(**c, phase, reg))
        .map(|c| (*c, if phase == 1 { "H" } else { "L" }))
        .collect()
}
fn show_points(points: &[(i64, &str)]) -> String {
    format!(
        "[{}]",
        points
            .iter()
            .map(|(c, p)| format!("({c}, '{p}')"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
fn edge_cache(path: &std::path::Path, r: &Reachable, result: &str) -> Result<()> {
    let tuple = ["class", "phase", "sda", "busy", "P06", "P10", "PCOUNT"];
    let columns = tuple
        .iter()
        .map(|s| s.to_string())
        .chain(["event".into(), "event_sda".into()])
        .chain(tuple.iter().map(|s| format!("next_{s}")))
        .collect::<Vec<_>>();
    let states = r.states.iter().map(|s| sample(*s)).collect::<Set<_>>();
    let edges = r
        .edges
        .iter()
        .map(|(s, event, n)| {
            (
                sample(*s),
                event,
                if event == "PHEVT_RISE" { n.2 } else { s.2 },
                sample(*n),
            )
        })
        .collect::<Set<_>>();
    let edges = edges
        .into_iter()
        .map(|(s, event, data, n)| {
            let mut row = json!(s).as_array().unwrap().clone();
            row.extend([json!(event), json!(data)]);
            row.extend_from_slice(json!(n).as_array().unwrap());
            row
        })
        .collect::<Vec<_>>();
    write_json(
        path,
        &json!({"version":"legal-i2c-correlated-product-v1","state_tuple":tuple,"states":states,"edge_tuple":columns,
        "unique_edges":edges,"raw_edge_count":r.count,"proof_result":result}),
    )
}
pub(crate) fn run(args: &[OsString]) -> Result<(String, u8)> {
    let a = Args::parse_from(args);
    let table: Value = read_json(&a.direct_table)?;
    let q: Value = read_json(&a.quotient)?;
    let mut ir: Value = read_json(&a.ir)?;
    let domain = Domain::sampled(&table)?;
    let width = |reg| {
        items(&ir["architectural_registers"])
            .iter()
            .rev()
            .find(|r| r["id"] == reg)
            .ok_or_else(|| "FAIL ownership source registers absent".to_owned())
            .and_then(|r| int(&r["width"]))
    };
    let wi = width("P06")?;
    let wd = width("P10")?;
    let terminal = 1_i64
        .checked_shl(u32::try_from(wd).map_err(|_| "invalid counter width")?)
        .filter(|v| *v > 0)
        .ok_or("invalid counter width")?;
    let pair = Pair {
        inc_register: "P06".into(),
        dec_register: "P10".into(),
        inc_width: wi,
        counter_width: wd,
        terminal_value: terminal,
        max_value: terminal - 1,
    };
    let topo = json!({"phase_events":{"0":"PHEVT_RISE","1":"PHEVT_FALL"},"data_events":{"FALL":"HEVT001","RISE":"HEVT002"},
        "active_phase_level":1,"phase_source":"PH00","phase_input_bit":16,"data_history_source":"H00","data_input_bit":17});
    if ir["storage_optimization"].get("register_storage").is_none() {
        ir["storage_optimization"]["register_storage"] = json!([]);
    }
    let model = Model::from_inputs(pair, &table, &q, &ir, &topo, true)?;
    let inc = points(&model, &domain, "PHEVT_RISE", 0, "P06");
    let dec = points(&model, &domain, "PHEVT_FALL", 1, "P10");
    let pairs = ["PHEVT_RISE", "PHEVT_FALL"]
        .iter()
        .filter_map(|ev| domain.sources.get(*ev))
        .map(Map::len)
        .sum::<usize>();
    let priority = [0, 2, 1, 3];
    let open = "HEVT001";
    let mut cache = Choices::new();
    let base = explore(
        &model,
        open,
        priority,
        &Mutation::default(),
        true,
        &mut cache,
    )?;
    let pass = base.violation.is_none();
    let (terminal, transfer) = if pass {
        model.signatures(&base.states, open)?
    } else {
        (0, 0)
    };
    let mut report = format!(
        "BIO2RTL GENERATOR-NATIVE PROTOCOL COUNTER OWNERSHIP PROOF\n{}\nlegal class/phase pairs : {pairs}\np06 read points         : {} {}\np10 read points         : {} {}\nbase states/edges       : {}/{}\n",
        "=".repeat(96),
        inc.len(),
        show_points(&inc),
        dec.len(),
        show_points(&dec),
        base.states.len(),
        base.count
    );
    for (label, values) in ["P06", "P10"].into_iter().zip(&base.read_values) {
        writeln!(
            report,
            "{label} read values         : {:?}",
            values.iter().collect::<Vec<_>>()
        )
        .unwrap();
    }
    writeln!(
        report,
        "terminal signatures     : {terminal}\nseed+clear signatures   : {transfer}"
    )
    .unwrap();
    let derived = model.derived_names();
    writeln!(
        report,
        "derived correlations    : [{}]\nbase pass               : {}",
        derived
            .iter()
            .map(|s| quoted_name(s))
            .collect::<Vec<_>>()
            .join(", "),
        boolean(pass)
    )
    .unwrap();
    let mut success = pass;
    let mut negatives = Map::new();
    for (label, order, disable, seed) in [
        ("wrong_priority", [3, 0, 2, 1], None, None),
        ("rx_no_increment", priority, Some(2), None),
        ("tx_no_decrement", priority, Some(1), None),
        (
            "tx_seed_6",
            priority,
            None,
            Some((model.pair.max_value - 1).max(0)),
        ),
    ] {
        let r = explore(
            &model,
            open,
            order,
            &Mutation { disable, seed },
            false,
            &mut cache,
        )?;
        success &= r.violation.is_some();
        writeln!(
            report,
            "negative {label:16}: rejected={} violation={}",
            boolean(r.violation.is_some()),
            violation(&r)
        )
        .unwrap();
        negatives.insert(label, public(&r));
    }
    let result = if success { "PASS" } else { "FAIL" };
    let payload = json!({"version":"protocol-counter-ownership-proof-v3-correlated-legal-product","inputs":{"direct_table":a.direct_table,"quotient":a.quotient,"ir":a.ir},
        "legal_class_phase_pairs":pairs,"ownership_product":{"state_tuple":["class","phase","sda","busy","P06","P10","PCOUNT"],"global_derived_correlations":derived,
        "non_counter_non_derived_guards":"existentially dropped"},"p06_readpoints":inc,"p10_readpoints":dec,"base":public(&base),"terminal_signatures":terminal,
        "transfer_seed_clear_signatures":transfer,"negative_selftests":negatives,"result":result,
        "proof_statement":"Fresh current direct-FSM sampled-I2C product preserves transaction-busy/SDA/scheduler ordering, original P06/P10 and proposed PCOUNT, while restoring only globally proof-backed derived-state correlations from current IR. Equality is required at structurally discovered read points; terminal P06=8 may exist internally but is never live at a P06 read point."});
    write_json(&a.output, &payload)?;
    if let Some(path) = a.edge_cache {
        edge_cache(&path, &base, result)?;
    }
    writeln!(report, "RESULT: {result}").unwrap();
    write_text(&a.report, &report)?;
    Ok((report, u8::from(!success)))
}
