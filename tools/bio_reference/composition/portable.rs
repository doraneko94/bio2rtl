//! Check the clock enables, two-stage acquisition, state and *both* pad banks.
//! The reference datapath is the unrestricted instruction transfer already
//! proved by prove_segments. Expose the DUT relation before logic optimization.
use super::*;

pub(super) fn prove(a: &Args, sampled: &Value, pc: u32, period: u64) -> Result<PathBuf> {
    let map = a.published.join("sampled_logic/map");
    fs::copy(map.join("source.v"), a.output.join("target.v"))?;
    let transfer = fs::read_to_string(a.published.join("gpio_transfers/transfers.v"))?;
    let mut v = transfer.replace("module sample_", "module ref_sample_");
    let live: BTreeSet<u8> = serde_json::from_value(sampled["live"].clone())?;
    let seeds: Vec<u32> = serde_json::from_value(sampled["seed"].clone())?;
    if seeds.len() != 19 || !live.contains(&16) || !live.contains(&17) || !live.contains(&18) {
        return Err("no complete pad state correspondence".into());
    }
    let mask = sampled["may_drive_mask"]
        .as_u64()
        .ok_or("missing output mask")?;
    let cold = sampled["sampled_divider_restart"] == true;
    let variable = cold || sampled["sampled_output_enable"].is_null();
    let mut exposed = vec!["phase".to_string(), "sync1".into(), "sync2".into()];
    let mut target = vec![
        ".reset(reset)".into(),
        ".time_ref(clk)".into(),
        ".gpio_sample(raw)".into(),
        ".data(data)".into(),
        ".oe(oe)".into(),
    ];
    let mut reference = vec![".gpio_sample(second)".to_string()];
    let mut tests = vec![
        "phase==slot".into(),
        format!("slot<{period}"),
        "sync1==first".into(),
        "sync2==second".into(),
        "data==published".into(),
        "oe==(reset ? 0 : direction)".into(),
    ];
    writeln!(
        v,
        "module timed_pads(input clk,reset,input [31:0] raw,output ok);
wire [$clog2({period})-1:0] phase; reg [$clog2({period})-1:0] slot;
wire [31:0] sync1,sync2,data,oe; reg [31:0] first,second,published,direction;"
    )?;
    let publish_at = if cold {
        // Compare the implementation with a three-clock priming interval
        // followed by independent ordinary Q-cycle periods.
        v.push_str("wire elapsed; reg [1:0] priming; reg [15:0] since_prime;\n");
        v.push_str("always @(posedge clk or posedge reset) begin if(reset) begin priming<=0; since_prime<=0; end else if(priming!=3) priming<=priming+1'b1; else if(since_prime==");
        writeln!(
            v,
            "{}) since_prime<=0; else since_prime<=since_prime+1'b1; end",
            period - 1
        )?;
        exposed.push("elapsed".into());
        target.push(".elapsed(elapsed)".into());
        tests.push(format!("since_prime<{period}"));
        tests.push(format!("priming<3 ? (since_prime==0 && slot==priming && !elapsed) : (slot==(since_prime+3)%{period} && (slot>=3 || elapsed))"));
        // After wrapping, the very first visit to phase 2 must also publish.
        format!("priming==3 && since_prime=={}", period - 1)
    } else {
        format!("slot=={}", period - 1)
    };
    for i in 1..=18 {
        let name = port(i);
        if live.contains(&i) {
            writeln!(v, "wire [31:0] {name},d_{name}; reg [31:0] r_{name};")?;
            target.push(format!(".{name}({name})"));
            reference.push(format!(".{name}(r_{name})"));
            reference.push(format!(".next_{name}(d_{name})"));
            tests.push(format!("{name}==r_{name}"));
            exposed.push(name);
        } else {
            reference.push(format!(".{name}(32'b0)"));
        }
    }
    if variable {
        exposed.push("published_oe".into());
        v.push_str("wire [31:0] published_oe;\n");
        tests.push("published_oe==direction".into());
        target.push(".published_oe(published_oe)".into());
    } else {
        tests.push(format!("direction==32'h{:08x}", seeds[17]));
    }
    target.extend(["phase", "sync1", "sync2"].map(|p| format!(".{p}({p})")));
    writeln!(
        v,
        "sampled_loop dut({}); ref_sample_{pc:x} model({});
always @(posedge clk or posedge reset) begin
 if (reset) begin slot<=0; first<=0; second<=0; published<=32'h{:08x}; direction<=32'h{:08x};",
        target.join(","),
        reference.join(","),
        if cold { 0 } else { u64::from(seeds[16]) & mask },
        if cold { 0 } else { seeds[17] }
    )?;
    for &i in &live {
        writeln!(v, "r_{}<=32'd{};", port(i), seeds[usize::from(i)])?;
    }
    writeln!(
        v,
        "end else begin first<=raw; second<=first;
 slot<=slot=={} ? 0 : slot+1'b1; if({publish_at}) begin published<=r_pad_data & 32'h{mask:08x}; direction<=r_pad_oe;",
        period - 1
    )?;
    for &i in &live {
        writeln!(v, "r_{0}<=d_{0};", port(i))?;
    }
    writeln!(
        v,
        "end end end\nassign ok=({}); endmodule",
        tests.join(") && (")
    )?;
    fs::write(a.output.join("pin_reference.v"), v)?;
    let ports = exposed
        .iter()
        .map(|n| format!("w:{n}"))
        .collect::<Vec<_>>()
        .join(" ");
    fs::write(
        a.output.join("pins.ys"),
        format!(
            "read_verilog target.v\nproc\ncd sampled_loop\nexpose {ports}\ncd ..\nread_verilog pin_reference.v\nhierarchy -check -top timed_pads\nproc\nflatten\nasync2sync\nopt\ncheck -assert\nsat -seq 2 -set-at 1 reset 1 -prove-skip 1 -prove ok 1 -verify\nsat -seq 2 -set-at 1 ok 1 -prove-skip 1 -prove ok 1 -verify\n"
        ),
    )?;
    let log = fs::File::create(a.output.join("pins.log"))?;
    let solver = if a.yosys.components().count() > 1 {
        a.yosys.canonicalize()?
    } else {
        a.yosys.clone()
    };
    if !Command::new(solver)
        .current_dir(&a.output)
        .args(["-Q", "-s", "pins.ys"])
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?
        .success()
    {
        return Err("portable acquisition, state or publication induction failed".into());
    }
    let result = a.output.join("portable_pins.json");
    fs::write(
        &result,
        serde_json::to_vec_pretty(
            &json!({"status":"PASS","primitive_sha256":sha256(&map.join("primitive.json"))?,
        "mapped_sha256":sha256(&map.join("mapped.v"))?,"target_sha256":sha256(&a.output.join("target.v"))?,
        "reference_sha256":sha256(&a.output.join("pin_reference.v"))?}),
        )?,
    )?;
    Ok(result)
}
