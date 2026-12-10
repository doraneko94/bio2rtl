"""Bounded sequential check of emitted wrapper with arbitrary enable, GPIO and re-reset."""
import argparse
import json
from pathlib import Path
import subprocess
from prove import module

def test(folder,yosys,mutate,depth):
    report=folder/"report.json"
    seed=json.loads(report.read_text())["functions"]["evidence"]["word_transfer"]["initial"]
    initial=sum(v<<(32*i) for i,v in enumerate(seed))
    rtl=module(report,"gold")+f"""
module monitor(input clk,restart,en,input [31:0] pins,output ok);
reg [607:0] state; wire [607:0] nxt;
wire [31:0] data,oe; reg [31:0] desired,direction;
gold ref_step({{pins,state}},nxt);
bio_sampled dut(clk,restart,en,pins,data,oe);
always @(posedge clk) begin
 if(restart) begin state<=608'h{initial:x}; desired<=32'd{seed[16]}; direction<=32'd{seed[17]}; end
 else if(en) begin desired<=state[512+:32]; direction<=state[544+:32]; state<=nxt; end
end
assign ok=(data==desired && oe==direction); endmodule
"""
    src="sampled-circuits.sv"
    if mutate:
        v=(folder/src).read_text()
        needle="pad_data <= state[512 +: 32]"
        assert needle in v
        src="publication-mutant.sv"
        (folder/src).write_text(v.replace(needle,needle.replace("state[","next_state[")))
    (folder/"publication-miter.v").write_text(rtl)
    opts="-dump_json publication-counterexample.json" if mutate else "-verify"
    log=folder/("publication-negative.log" if mutate else "publication-proof.log")
    with log.open("w") as f:
        subprocess.run([yosys,"-p",f"read_verilog -sv {src} publication-miter.v; prep -top monitor -flatten; techmap; opt -full; sat -seq {depth} -set-at 1 restart 1 -prove-skip 1 -prove ok 1 -show-inputs {opts}"],cwd=folder,stdout=f,check=True)
    assert ("model found: FAIL" if mutate else "SUCCESS") in log.read_text()
    print(folder,"mutation detected" if mutate else f"{depth} symbolic clock observations PASS",flush=True)

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--depth",type=int,default=4,help="Clock observations including initial reset")
    p.add_argument("--mutate",action="store_true")
    p.add_argument("yosys",type=Path);p.add_argument("folders",nargs="+",type=Path)
    a=p.parse_args()
    for d in a.folders:
        if (d/"sampled-circuits.sv").is_file(): test(d,a.yosys.resolve(),a.mutate,a.depth)
