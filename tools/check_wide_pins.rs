//! Test-only induction using externally readable bytes as the state relation.
//! Do not use compiler register assignments, live sets or expressions here.
use clap::Parser;
use serde_json::{Value, json};
use std::{fmt::Write, fs, path::PathBuf, process::Command, time::Instant};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Parser)]
struct Args {
    #[arg(long)]
    baseline: Option<PathBuf>,
    /// Select the compiler variant of this contract in the area baseline.
    #[arg(long, requires = "baseline")]
    baseline_variant: Option<String>,
    /// Published build containing the actual mapped gate network.
    build: PathBuf,
    /// Independent contract from tests/wide.
    #[arg(value_parser=["count32","count64","count4x8","shift32","crc32"])]
    contract: String,
    #[arg(long)]
    yosys: PathBuf,
    #[arg(long, default_value_t = 0)]
    request: usize,
    output: PathBuf,
}
fn main() -> Result<()> {
    let a = Args::parse();
    fs::create_dir_all(&a.output)?;
    let evidence = a.output.join("result.json");
    fs::write(&evidence, "{\"status\":\"INCOMPLETE\"}\n")?;
    // GPIO1–9 carry the independent payload and GPIO16–24 the response.
    if a.request >= 32 || (1..=9).contains(&a.request) || (16..=24).contains(&a.request) {
        return Err("request pad overlaps a payload/response or exceeds GPIO31".into());
    }
    if let Some(path) = &a.baseline {
        let baseline: Value = serde_json::from_slice(&fs::read(path)?)?;
        let spec: Value =
            serde_json::from_slice(&fs::read(a.build.join("circuit_specification.json"))?)?;
        let key = if let Some(variant) = &a.baseline_variant {
            let interface = baseline["variant_io"][variant]
                .as_array()
                .ok_or("missing variant pin baseline")?;
            if spec["io"].as_array() != Some(interface)
                || !interface
                    .iter()
                    .any(|pin| pin["name"] == "REQ" && pin["bio_gpio"] == a.request)
                || baseline["area_library"]
                    .as_str()
                    .ok_or("missing area library")?
                    != spec["standard_cells"]["library"]
                        .as_str()
                        .ok_or("missing mapped library")?
            {
                return Err("variant GPIO interface or area library changed".into());
            }
            format!("{variant}/{}", a.contract)
        } else {
            a.contract.clone()
        };
        let case = &baseline["cases"][key];
        let actual = &spec["standard_cells"]["core"];
        let old = &case["mapped_core"];
        if case["listing_sha256"] != spec["disassembly_sha256"]
            || spec["timing_requirements"] != baseline["timing_requirements"]
            || spec["clocks"]["event_source"] != "REQ"
            || spec["mode"] != "event-equivalent"
            || (actual["count"].as_u64().ok_or("missing cell count")?
                > old["count"].as_u64().ok_or("missing baseline count")?
                && actual["area_um2"].as_f64().ok_or("missing area")?
                    > old["area_um2"].as_f64().ok_or("missing baseline area")? + 0.005)
        {
            return Err("input, conditions or mapped size regression".into());
        }
    }
    let counterexample = a.output.join("counterexample.json");
    if counterexample.exists() {
        fs::remove_file(&counterexample)?;
    }
    let dir = a.build.join("gpio_transfers/handshake");
    let y = if a.yosys.components().count() > 1 {
        a.yosys.canonicalize()?
    } else {
        a.yosys
    };
    fs::copy(dir.join("mapped.v"), a.output.join("mapped.v"))?;
    fs::copy(dir.join("cells.v"), a.output.join("cells.v"))?;
    let import = fs::File::create(a.output.join("import.log"))?;
    if !Command::new(&y).args(["-Q","-p","read_verilog -lib cells.v; read_verilog mapped.v; hierarchy -check -top gpio_transaction; check -assert; write_json input.json"]).current_dir(&a.output).stdout(import.try_clone()?).stderr(import).status()?.success(){
        return Err("could not reimport physical Verilog".into());
    }
    let mut ir: Value = serde_json::from_slice(&fs::read(a.output.join("input.json"))?)?;
    let top = &mut ir["modules"]["gpio_transaction"];
    let ck = top["ports"]["gpio_sample"]["bits"][a.request].clone();
    let rst = top["ports"]["reset"]["bits"].clone();
    let cells = top["cells"].as_object_mut().ok_or("missing cells")?;
    let names = cells
        .iter()
        .filter(|(_, c)| c["type"] == "DFFR")
        .map(|(n, _)| n.clone())
        .collect::<Vec<_>>();
    let w = names.len();
    if w == 0 {
        return Err("no state in mapped circuit".into());
    }
    let mut pins = Vec::new();
    let mut rails = Vec::new();
    let mut ds = Vec::new();
    for name in names {
        let c = cells.remove(&name).unwrap();
        let con = &c["connections"];
        if con["CK"] != json!([ck]) || con["RST"] != rst {
            return Err("unexpected storage trigger".into());
        }
        let mut count = 0;
        for (port, invert) in [("Q", false), ("QB", true)] {
            if let Some(bits) = con[port].as_array().filter(|v| !v.is_empty()) {
                if bits.len() != 1 || !bits[0].is_number() {
                    return Err("invalid storage output".into());
                }
                pins.push(bits[0].clone());
                rails.push(invert);
                count += 1;
            }
        }
        if count != 1 {
            return Err("expected one active rail per FF".into());
        }
        if con["D"].as_array().map(Vec::len) != Some(1) {
            return Err("invalid D pin".into());
        }
        ds.push(con["D"][0].clone());
    }
    let ports = top["ports"].as_object_mut().ok_or("missing ports")?;
    ports.insert("prior".into(), json!({"direction":"input","bits":pins}));
    ports.insert("d_in".into(), json!({"direction":"output","bits":ds}));
    fs::write(a.output.join("physical.json"), serde_json::to_vec(&ir)?)?;
    let reset_word = rails
        .iter()
        .rev()
        .map(|&b| if b { '1' } else { '0' })
        .collect::<String>();
    let mut v = format!(
        "`define W {w}\n`define INITIAL {w}'b{reset_word}\n`define REQ {}\n`define {}\n",
        a.request,
        a.contract.to_uppercase()
    );
    writeln!(v,"module gates(input [{}:0] q,input [31:0] p,input rst,output [{}:0] d_in,output [31:0] data,oe);
       gpio_transaction dut(.reset(rst),.gpio_sample(p),.data(data),.oe(oe),.prior(q),.d_in(d_in)); endmodule",w-1,w-1)?;
    writeln!(v,"module step(input [{0}:0] q,input [31:0] p,output [{0}:0] next_q,output [31:0] byte_out,oe);
       wire [{0}:0] d; gates advance(.q(q),.p(p),.rst(1'b0),.d_in(d)); assign next_q=d ^ `INITIAL;
       gates observe(.q(next_q),.p(p),.rst(1'b0),.data(byte_out),.oe(oe)); endmodule",w-1)?;
    v.push_str(include_str!("../tests/wide/pin_contract.v"));
    fs::write(a.output.join("check.v"), v)?;
    let ys = "read_json physical.json\nread_verilog cells.v check.v\nhierarchy -check -top pin_contract\nproc\nflatten\nopt\ncheck -assert\nsat -verify -prove ok 1 -show-inputs -dump_json counterexample.json\n";
    fs::write(a.output.join("check.ys"), ys)?;
    let f = fs::File::create(a.output.join("solver.log"))?;
    let start = Instant::now();
    if !Command::new(y)
        .args(["-Q", "-s", "check.ys"])
        .current_dir(&a.output)
        .stdout(f.try_clone()?)
        .stderr(f)
        .status()?
        .success()
    {
        if counterexample.is_file() {
            fs::write(
                &evidence,
                "{\"status\":\"FAIL\",\"witness\":\"counterexample.json\"}\n",
            )?;
        }
        return Err(format!("pin contract failed for {}", a.contract).into());
    }
    fs::write(
        evidence,
        serde_json::to_string_pretty(
            &json!({"status":"PASS","contract":a.contract,"request_gpio":a.request,"storage_cells":w,"settled_release_oe_and_idle_payload_independence":"PASS","mapped_sha256":bio2rtl::file_hash::sha256(&dir.join("mapped.v"))?,"solver_seconds":start.elapsed().as_secs_f64(),"scope":"Mapped event core versus independent arithmetic and GPIO protocol specification, for arbitrary prior DFF state and host payload. Induction from reset, all eight selectable bytes. Official CPU retirement is a separate obligation."}),
        )? + "\n",
    )?;
    Ok(())
}
