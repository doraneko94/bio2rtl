//! Discharge the internal multi-clock binding before substituting its sampled
//! transaction at the pin induction boundary. Only used by the formal checker.
use super::*;

pub(super) fn abstract_core(a: &Args, sampled: &Value, period: u64) -> Result<String> {
    let source = fs::read_to_string(a.published.join("sampled_logic/map/source.v"))?;
    if sampled["source_sha256"] != sha256(&a.published.join("sampled_logic/map/source.v"))? {
        return Err("mapped proof and shared source differ".into());
    }
    let (wrapper, core) = source
        .split_once("module bio_sampled(")
        .ok_or("missing shared core")?;
    let call = "bio_sampled core(time_ref,reset,tick,sync2,d,en);";
    if wrapper.matches(call).count() != 1 {
        return Err("shared clock/reset/snap interface mismatch".into());
    }
    let schedule_path = a.published.join("schedule.json");
    let plan = read(&schedule_path)?;
    let reference = a.published.join("sampled_reference.v");
    let n = plan["stages"].as_array().ok_or("missing binding")?.len() as u64;
    if plan["project_period"] != period
        || plan["minimum_strobe_spacing"] != n + 2
        || plan["commit_after_accept"] != n + 1
        || sampled["shared"]["clocks"] != n
        || n + 2 > period
        || sha256(&reference)? != sampled["shared"]["reference_sha256"]
    {
        return Err("inconsistent shared period or transaction reference".into());
    }

    let dir = a.output.join("binding");
    fs::create_dir_all(&dir)?;
    let actual = format!("module bio_sampled({core}");
    // Every sequential process has the same asynchronous assertion and reset
    // branch. Check the synchronous edge relation of that very process body.
    // Asserting restart between active edges executes the same reset branch.
    let async_edge = "always @(posedge clk or posedge restart)";
    for line in actual
        .lines()
        .filter(|line| line.contains("always @") && !line.contains("always @*"))
    {
        if !(line.starts_with(&format!("{async_edge} if (restart)"))
            || line.starts_with(&format!("{async_edge} begin if (restart)")))
        {
            return Err("unproved shared clock or asynchronous reset".into());
        }
    }
    fs::write(
        dir.join("core.sv"),
        actual.replace(async_edge, "always @(posedge clk)"),
    )?;
    fs::copy(&schedule_path, dir.join("schedule.json"))?;
    fs::write(
        dir.join("prove.py"),
        include_str!("../../../tests/timing/word_schedule/prove.py"),
    )?;
    let solver = if a.yosys.components().count() > 1 {
        a.yosys.canonicalize()?
    } else {
        let path = std::env::var_os("PATH").ok_or("missing solver path")?;
        std::env::split_paths(&path)
            .map(|p| p.join(&a.yosys))
            .find(|p| p.is_file())
            .ok_or("solver not found")?
            .canonicalize()?
    };
    if !Command::new("python3")
        .args(["-I"])
        .arg(dir.join("prove.py"))
        .arg(&solver)
        .arg(&reference)
        .arg(&dir)
        .arg(&dir)
        .status()?
        .success()
    {
        return Err("word operator, routing, lifetime or commit induction failed".into());
    }

    let golden = fs::read_to_string(reference)?;
    let (dag, bank) = golden
        .split_once("module bio_sampled(")
        .ok_or("no abstract bank")?;
    transfer_cut::prove(a, sampled, &plan, dag, &solver)?;
    let evaluate = "bio_cut_step evaluate({sampled_gpio,state},next_state);";
    if bank.matches(evaluate).count() != 1 {
        return Err("unproved transaction bank wiring".into());
    }
    let bank = bank.replace(evaluate, "assign next_state=contract_next;");
    let bank = bank.replacen(
        ");",
        ",output [607:0] observed_words,input [607:0] contract_next); assign observed_words=state;",
        1,
    );
    let mut observations =
        String::from("wire [607:0] observed_words; wire [31:0] published_oe=en;\n");
    let live: Vec<u8> = serde_json::from_value(sampled["live"].clone())?;
    for i in live {
        let value = if plan["roots"].get(i.to_string()).is_some() {
            format!("observed_words[{}+:32]", usize::from(i) * 32)
        } else {
            format!(
                "32'd{}",
                sampled["seed"][usize::from(i)]
                    .as_u64()
                    .ok_or("missing constant word")?
            )
        };
        writeln!(observations, "wire [31:0] {}={value};", port(i))?;
    }
    observations
        .push_str("bio_sampled core(time_ref,reset,tick,sync2,d,en,observed_words,contract_next);");
    Ok(format!(
        "{}\nmodule bio_sampled({bank}",
        wrapper
            .replacen(");", ",input [607:0] contract_next);", 1)
            .replace(call, &observations)
    ))
}
