//! Digital clock-domain crossing and integer strobe shared by sampled FPGA tops.
use crate::project::ports::{Connection, PortMap};
use std::fmt::Write;

pub(super) fn divider(period: u32, reset: &str, phase: &str, tick: &str) -> String {
    let width = u32::BITS - (period - 1).leading_zeros();
    format!(
        "reg [{}:0] {phase}; wire {tick} = {phase} == {width}'d{};\nalways @(posedge clk) if ({reset} || {tick}) {phase} <= 0; else {phase} <= {phase} + 1'b1;\n",
        width - 1,
        period - 1
    )
}

pub(super) fn synchronizers(raw: &str, meta: &str, samples: &str) -> String {
    format!(
        "(* ASYNC_REG=\"TRUE\" *) reg [31:0] {meta}, {samples};\nalways @(posedge clk) begin {meta} <= {raw}; {samples} <= {meta}; end\n"
    )
}

pub(super) fn named_top(name: &str, ports: &PortMap, period: u32) -> String {
    // '$' inside internal identifiers cannot collide with project port identifiers.
    let mut declarations = vec!["input wire clk".to_owned()];
    let mut raw = vec!["1'b0".to_owned(); 32];
    let mut outputs = String::new();
    for (group, dir) in [(&ports.inputs, "input"), (&ports.outputs, "output")] {
        for (name, port) in group {
            let width = match port {
                Connection::Scalar(_) => String::new(),
                Connection::Bus(bits) => format!("[{}:0] ", bits.len() - 1),
            };
            declarations.push(format!("{dir} wire {width}{name}"));
            for (i, &bit) in port.bits().iter().enumerate() {
                let lane = match port {
                    Connection::Scalar(_) => name.clone(),
                    Connection::Bus(_) => format!("{name}[{i}]"),
                };
                if dir == "input" {
                    raw[usize::from(bit)] = lane;
                } else {
                    writeln!(
                        outputs,
                        "assign {lane} = !bio$start & bio$data[{bit}] & bio$oe[{bit}];"
                    )
                    .unwrap();
                }
            }
        }
    }
    raw.reverse();
    let mut rtl = format!(
        "module {name}(\n    {}\n);\nwire [31:0] bio$raw = {{{}}};\nreg bio$start = 1'b1;\nalways @(posedge clk) bio$start <= 1'b0;\n",
        declarations.join(",\n    "),
        raw.join(", ")
    );
    rtl += &synchronizers("bio$raw", "bio$meta", "bio$samples");
    rtl += &divider(period, "bio$start", "bio$phase", "bio$tick");
    rtl += "wire [31:0] bio$data, bio$oe;\nbio_sampled bio$core(.clk(clk), .restart(bio$start), .sample_enable(bio$tick), .sampled_gpio(bio$samples), .pad_data(bio$data), .pad_oe(bio$oe));\n";
    rtl + &outputs + "endmodule\n"
}
