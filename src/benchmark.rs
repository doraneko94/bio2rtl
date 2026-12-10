//! Generator for the existing directed I²C electrical benchmark fixture.
use crate::project::absolute;
use crate::xschem::{read_json, write_file};
use clap::Parser;
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsString;
use std::fmt::Write;
use std::path::{Path, PathBuf};

const HALF_NS: u64 = 5000;
const QUARTER_NS: u64 = HALF_NS / 2;
const RISE_NS: u64 = 20;

struct Wave {
    points: Vec<(u64, bool)>,
    level: bool,
}
impl Wave {
    fn new(level: bool) -> Self {
        Self {
            points: vec![(0, level)],
            level,
        }
    }
    fn set(&mut self, t: u64, level: bool) {
        if self.level == level {
            return;
        }
        let start = t.saturating_sub(RISE_NS);
        if self.points.last().unwrap().0 < start {
            self.points.push((start, self.level));
        }
        self.points.push((t, level));
        self.level = level;
    }
    fn spice(&self) -> String {
        let mut s = "PWL(".to_owned();
        for (i, (ns, high)) in self.points.iter().enumerate() {
            if i != 0 {
                s.push(' ');
            }
            write!(
                s,
                "{}.{:03}u {}",
                ns / 1000,
                ns % 1000,
                if *high { "3.3" } else { "0" }
            )
            .unwrap();
        }
        s.push(')');
        s
    }
}

#[derive(Serialize)]
struct Mark {
    time_us: f64,
    event: String,
}
struct Master {
    t: u64,
    scl: Wave,
    gate: Wave,
    marks: Vec<Mark>,
}
impl Master {
    fn mark(&mut self, s: &str) {
        self.marks.push(Mark {
            time_us: self.t as f64 / 1000.,
            event: s.into(),
        });
    }
    fn start(&mut self, repeated: bool) {
        if !self.scl.level {
            self.scl.set(self.t, true);
            self.t += QUARTER_NS;
        }
        self.gate.set(self.t, false);
        self.t += QUARTER_NS;
        self.mark(if repeated { "REPEATED_START" } else { "START" });
        self.gate.set(self.t, true);
        self.t += QUARTER_NS;
        self.scl.set(self.t, false);
        self.t += HALF_NS;
    }
    fn stop(&mut self) {
        self.gate.set(self.t, true);
        self.scl.set(self.t, false);
        self.t += HALF_NS;
        self.scl.set(self.t, true);
        self.t += HALF_NS;
        self.mark("STOP");
        self.gate.set(self.t, false);
        self.t += 20000;
    }
    fn pulse(&mut self, mark: Option<&str>) {
        self.t += QUARTER_NS;
        if let Some(s) = mark {
            self.mark(s);
        }
        self.scl.set(self.t, true);
        self.t += HALF_NS;
        self.scl.set(self.t, false);
        self.t += QUARTER_NS;
    }
    fn byte(&mut self, value: u8, label: &str) {
        self.mark(&format!("WRITE_{label}_0x{value:02X}"));
        for bit in (0..8).rev() {
            self.gate.set(self.t, value & (1 << bit) == 0);
            self.pulse(None);
        }
    }
    fn ack(&mut self, label: &str) {
        self.gate.set(self.t, false);
        self.pulse(Some(&format!("SLAVE_ACK_SLOT_{label}")));
    }
    fn write(&mut self, reg: u8, data: u8, tag: &str) {
        self.start(false);
        for (value, field, ack) in [
            (0x84, "ADDR_W", "ADDR"),
            (reg, "REG", "REG"),
            (data, "DATA", "DATA"),
        ] {
            self.byte(value, &format!("{tag}_{field}"));
            self.ack(&format!("{tag}_{ack}"));
        }
        self.stop();
    }
    fn read(&mut self, label: &str, ack: bool) {
        self.gate.set(self.t, false);
        self.mark(label);
        for _ in 0..8 {
            self.pulse(None);
        }
        self.mark(if ack { "MASTER_ACK" } else { "MASTER_NACK" });
        self.gate.set(self.t, ack);
        self.pulse(None);
        self.gate.set(self.t, false);
    }
    fn fixture() -> Self {
        let mut m = Self {
            t: 10000,
            scl: Wave::new(true),
            gate: Wave::new(false),
            marks: Vec::new(),
        };
        m.write(0, 0, "DIR_OUTPUT");
        m.write(1, 1, "DATA_01");
        m.write(0, 3, "DIR_INPUT");
        m.start(false);
        m.byte(0x84, "READSET_ADDR_W");
        m.ack("READSET_ADDR");
        m.byte(2, "READSET_REG2");
        m.ack("READSET_REG2");
        m.start(true);
        m.byte(0x85, "READ_ADDR_R");
        m.ack("READ_ADDR_R");
        m.read("READ_BYTE1_EXPECT_0x01", true);
        m.read("READ_BYTE2_EXPECT_0xFF", false);
        m.stop();
        m.start(false);
        m.byte(0x86, "MISMATCH_ADDR");
        m.ack("MISMATCH_EXPECT_NACK");
        m.stop();
        m.scl.set(m.t, true);
        m.gate.set(m.t, false);
        m
    }
}

#[derive(Serialize)]
struct Parts<'a> {
    dut: &'a str,
    supply: &'static str,
    sda_pullup: &'static str,
    master_open_drain: &'static str,
    gpio0_fixture: &'static str,
    gpio1_fixture: &'static str,
}
#[derive(Serialize)]
struct Expectations {
    write_acks: bool,
    after_data_0x01_gpio0: &'static str,
    after_data_0x01_gpio1: &'static str,
    first_read: &'static str,
    second_read: &'static str,
    address_0x86: &'static str,
}
#[derive(Serialize)]
struct Expected<'a> {
    version: &'static str,
    status: &'static str,
    clock_hz: u64,
    dut_symbol: &'a str,
    schematic: &'a str,
    parts: Parts<'a>,
    transactions: [&'static str; 5],
    expected: Expectations,
    observe: [&'static str; 4],
    stimulus_annotations: &'a [Mark],
    stop_time_us: f64,
}
#[derive(Serialize)]
struct Audit<'a> {
    version: &'static str,
    status: &'static str,
    missing_tokens: Vec<&'a str>,
    schematic: &'a Path,
    fullchip_symbol: &'a Path,
    transient_executed: bool,
    reason_transient_not_executed: &'static str,
}
fn pretty(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string_pretty(value)
        .map(|s| s + "\n")
        .map_err(|e| e.to_string())
}

#[derive(Parser)]
#[command(about = "Generate the I2C electrical benchmark in an existing full-chip build")]
struct Args {
    #[arg(long)]
    root: Option<PathBuf>,
    #[arg(long)]
    build_dir: Option<PathBuf>,
    #[arg(long)]
    xschem_dir: Option<PathBuf>,
}

pub(crate) fn run(args: &[OsString]) -> Result<String, String> {
    let args = Args::parse_from(args);
    let root = args
        .root
        .or_else(crate::build_cli::engine_root)
        .unwrap_or_default();
    let build = absolute(&args.build_dir.unwrap_or_else(|| root.join("build")))?;
    let xdir = absolute(&args.xschem_dir.unwrap_or_else(|| build.join("xschem")))?;
    if !build.join("physical_dhir_v18_stage7.json").is_file()
        || !build.join("io_report.json").is_file()
    {
        return Err("compile the project first; missing build/physical_dhir_v18_stage7.json or build/io_report.json".into());
    }
    generate(&build, &xdir)
}

pub fn generate(build: &Path, xdir: &Path) -> Result<String, String> {
    let dhir: Value = read_json(&build.join("physical_dhir_v18_stage7.json"))?;
    let io: Value = read_json(&build.join("io_report.json"))?;
    let project = dhir["module"].as_str().unwrap_or_default();
    let required = [
        ("SCL", "direct_input"),
        ("SDA", "open_drain"),
        ("GPIO0", "bidirectional_gpio"),
        ("GPIO1", "bidirectional_gpio"),
    ];
    let rows = io["io"].as_array().map(Vec::as_slice).unwrap_or_default();
    if project != "i2c_gpio_2bit"
        || !required.iter().all(|(name, kind)| {
            rows.iter()
                .rev()
                .find(|r| r["name"] == *name)
                .is_some_and(|r| r["electrical_kind"] == *kind)
        })
    {
        return Err("this directed electrical benchmark fixture is only for the frozen i2c_gpio_2bit project".into());
    }
    let sym = format!("{project}_fullchip.sym");
    let sympath = xdir.join(&sym);
    if !sympath.is_file() {
        return Err(format!(
            "missing generated full-chip symbol: {}",
            sympath.display()
        ));
    }
    let m = Master::fixture();
    let end = m.t + 30000;
    let name = format!("{project}_i2c_benchmark.sch");
    let path = xdir.join(&name);
    let text = include_str!("templates/i2c_benchmark.sch.in")
        .replace("@PROJECT@", project)
        .replace("@SCL@", &m.scl.spice())
        .replace("@GATE@", &m.gate.spice())
        .replace("@STOP@", &format!("{}.{:03}", end / 1000, end % 1000));
    write_file(&path, &text)?;
    let expected = Expected {
        version: "bio2rtl-i2c-electrical-benchmark-v1",
        status: "GENERATED_NOT_TRANSIENT_VALIDATED_IN_THIS_RUNTIME",
        clock_hz: 100_000,
        dut_symbol: &sym,
        schematic: &name,
        parts: Parts {
            dut: &sym,
            supply: "3.3 V source",
            sda_pullup: "4.7 kohm VDD-to-SDA",
            master_open_drain: "TR-1um NMOS drain=SDA source/body=VSS gate=SDA_MASTER_LOW",
            gpio0_fixture: "1 kohm VDD-to-GPIO0",
            gpio1_fixture: "1 kohm GPIO1-to-VSS",
        },
        transactions: [
            "START 0x84 ACK 0x00 ACK 0x00 ACK STOP",
            "START 0x84 ACK 0x01 ACK 0x01 ACK STOP",
            "START 0x84 ACK 0x00 ACK 0x03 ACK STOP",
            "START 0x84 ACK 0x02 ACK repeated-START 0x85 ACK read 0x01 master-ACK read 0xFF master-NACK STOP",
            "START 0x86 NACK STOP",
        ],
        expected: Expectations {
            write_acks: true,
            after_data_0x01_gpio0: "HIGH",
            after_data_0x01_gpio1: "LOW",
            first_read: "0x01",
            second_read: "0xFF",
            address_0x86: "NACK",
        },
        observe: ["V(SCL)", "V(SDA)", "V(GPIO0)", "V(GPIO1)"],
        stimulus_annotations: &m.marks,
        stop_time_us: end as f64 / 1000.,
    };
    write_file(
        &build.join("i2c_electrical_benchmark_expected.json"),
        &pretty(&expected)?,
    )?;

    let missing: Vec<_> = [
        sym.as_str(),
        "R_SDA_PULLUP",
        "value=4.7k",
        "XM_MASTER",
        "lab=SDA_MASTER_LOW",
        "R_GPIO0_PULLUP",
        "value=1k",
        "R_GPIO1_PULLDOWN",
        "lab=SCL",
        "lab=SDA",
        "lab=GPIO0",
        "lab=GPIO1",
        ".tran",
        "v(SCL)",
        "v(SDA)",
        "v(GPIO0)",
        "v(GPIO1)",
    ]
    .into_iter()
    .filter(|t| !text.contains(t))
    .collect();
    let ok = missing.is_empty();
    let report = pretty(&Audit {
        version: "bio2rtl-i2c-electrical-benchmark-static-audit-v1",
        status: if ok { "PASS" } else { "FAIL" },
        missing_tokens: missing,
        schematic: &path,
        fullchip_symbol: &sympath,
        transient_executed: false,
        reason_transient_not_executed: "xschem/ngspice/TR-1um PDK runtime not available in this environment",
    })?;
    write_file(
        &build.join("i2c_electrical_benchmark_static_audit.json"),
        &report,
    )?;
    if ok { Ok(report) } else { Err(report) }
}
