//! Prove one actual fetch, execution, writeback and successor fetch for every
//! distinct linked encoding; share only byte-for-byte identical summaries.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    path::Path,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn check(exe: &str, word: u32, rule: &str, negative: bool) -> Result<Value> {
    let dir = if negative {
        String::from("fault")
    } else {
        format!("word-{word:08x}")
    };
    fs::create_dir_all(&dir)?;
    let dir = Path::new(&dir);
    fs::write(dir.join("oracle.v"), rule)?;
    let assertion = if negative { "-falsify" } else { "-verify" };
    let query = format!(
        "read_json ../bus.json\nread_verilog oracle.v ../retire.v\nhierarchy -check -top retire -chparam WORD {word}\nproc\nflatten\nopt -full\ncheck -assert\nsat -seq 22 -set reset 0 -set-at 1 reset 1 -prove-skip 21 -prove ok 1 {assertion} -show done,good,launch,pc,wa,wen,a,b -dump_json witness.json\n"
    );
    fs::write(dir.join("check.ys"), query)?;
    let start = Instant::now();
    let log = fs::File::create(dir.join("proof.log"))?;
    let status = Command::new("/usr/bin/time")
        .current_dir(dir)
        .args([
            "-o",
            "resources.tsv",
            "-f",
            "%e %M %x",
            "timeout",
            "1800",
            "prlimit",
            "--as=8589934592",
            "--",
            exe,
            "-Q",
            "-s",
            "check.ys",
        ])
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?;
    if !status.success() {
        return Err(format!("word {word:#010x}: see {}/proof.log", dir.display()).into());
    }
    if negative && !dir.join("witness.json").is_file() {
        return Err("mutant did not produce a witness".into());
    }
    let r = fs::read_to_string(dir.join("resources.tsv"))?;
    Ok(
        json!({"word":format!("{word:08x}"),"seconds":start.elapsed().as_secs_f64(),"peak_rss_kib":r.split_whitespace().nth(1).ok_or("missing RSS")?.parse::<u64>()?}),
    )
}
fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let exe = args.next().ok_or("missing Yosys")?;
    let mut rules = BTreeMap::new();
    let mut cases = BTreeMap::new();
    for n in args {
        let d: Value =
            serde_json::from_slice(&fs::read(Path::new(&n).join("retirement_words.json"))?)?;
        if d["excluded"].as_array().is_none_or(|x| !x.is_empty()) {
            return Err(format!("{n} contains unproved memory effects").into());
        }
        let mut words = Vec::new();
        for entry in d["included"].as_array().ok_or("missing encodings")? {
            let w = u32::try_from(entry["word"].as_u64().ok_or("missing word")?)?;
            let rule = entry["rule"]
                .as_str()
                .ok_or("missing machine-word rule")?
                .to_owned();
            if rules
                .insert(w, rule.clone())
                .is_some_and(|previous| previous != rule)
            {
                return Err("different relation for identical linked word".into());
            }
            words.push(format!("{w:08x}"));
        }
        if words.is_empty() {
            return Err("no test encodings".into());
        }
        cases.insert(n, words);
    }
    let rules: Vec<_> = rules.into_iter().collect();
    let next = AtomicUsize::new(0);
    let completed = Mutex::new(Vec::new());
    std::thread::scope(|pool| -> Result<()> {
        let mut threads = Vec::new();
        for _ in 0..3 {
            threads.push(pool.spawn(|| -> Result<()> {
                while let Some((w, rule)) = rules.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let record = check(&exe, *w, rule, false)?;
                    completed.lock().unwrap().push(record);
                }
                Ok(())
            }));
        }
        for t in threads {
            t.join().map_err(|_| "solver worker panicked")??;
        }
        Ok(())
    })?;
    let (w, r) = rules
        .iter()
        .find(|(w, _)| w & 127 == 19 && (w >> 7) & 31 != 0)
        .ok_or("no arithmetic write for negative test")?;
    let mutated = r.replace(",d=n", ",d=~n");
    if mutated == *r {
        return Err("no data output to mutate".into());
    }
    check(&exe, *w, &mutated, true)?;
    let mut results = completed.into_inner().unwrap();
    results.sort_by_key(|r| r["word"].as_str().unwrap().to_owned());
    fs::write(
        "result.json",
        serde_json::to_string_pretty(
            &json!({"status":"PASS","official_revision":"7e9c9615e1c900c7ddae1c4645a87078b217abc3","scope":"Actual pinned CPU fetch through next launch from one clocked reset using registered local memory handshake and an advancing core clock, any operand words. Checks actual write bus, count and next PC. Does not establish induction across microarchitectural boundaries, clock gating, full reset or whole-program equivalence.","per_case":cases,"unique_encodings":results.len(),"encodings":results,"negative_writeback_word":format!("{w:08x}")}),
        )? + "\n",
    )?;
    Ok(())
}
