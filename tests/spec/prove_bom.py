"""Check the integration fixture's *allocated wiring* on ideal digital parts.

One arbitrary-state transition plus initialized zero gives induction for settled
sample observations. This certificate does not model physical delays or the CPU.
"""
import json
from pathlib import Path
import re
import subprocess
import sys

report=json.loads(Path(sys.argv[1]).read_text())
out=Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=True)
yosys=Path(sys.argv[3]).resolve()
design=next(c for c in report["allocation"]["configurations"] if c["devices"]=={
    "LTC6900":1,"SN74LV393A":1,"SN74LVC1G74":12})
assignments=design["assignments"]
clock=next(a["unit"]+".OUT" for a in assignments if a.get("role")=="sample timebase")
# Independent state correspondence for the two physical channels and phase.
old={"SN74LV393A#1.channel1.Q": "a","SN74LV393A#1.channel2.Q":"b"}
new={}
pads={}
for row in assignments:
    role=row.get("role")
    unit=row["unit"]
    if row.get("D")=="Q_n":
        assert row["CLK"]==clock
        old[unit+".Q"]="phase"
        new[unit+".Q"]="~phase"
    elif role=="input sample":
        assert row["CLK"]==clock and row["D"] in ("GPIO0","GPIO1")
        pin=int(row["D"][-1])
        for suffix,inv in [(".Q",""),(".Q_n","~")]:
            old[unit+suffix]=f"{inv}h[{pin}]"
            new[unit+suffix]=f"{inv}pins[{pin}]"
    elif "channel" in row:
        channel=unit+".channel"+str(row["channel"])+".Q"
        trigger=f"({old[row['CLK']]} & ~({new[row['CLK']]}))"
        new[channel]=f"{old[channel]}+{{3'b000,{trigger}}}"
    elif role=="publish preceding sample":
        assert row["CLK"]==clock
        signal,bit=re.fullmatch(r'(.+)\[(\d+)\]',row["D"]).groups()
        pads[row["Q_to_gpio"]]=old[signal]+(f"[{bit}]" if old[signal]!="phase" else "")
    if "D" in row:
        assert row["CLR_n"]=="active-low initialization" and row["PRE_n"]=="3.3 V"
assert set(pads)==set(range(8,17))
actual=",".join(pads[k] for k in range(16,7,-1))
a_next=new["SN74LV393A#1.channel1.Q"]
b_next=new["SN74LV393A#1.channel2.Q"]
phase_next=next(n for k,n in new.items() if old[k]=="phase")
dut=f"""module check(input [1:0] h,pins,input [3:0] a,b,input phase,output ok,output faulty);
wire [3:0] a_next={a_next}, b_next={b_next};
wire [8:0] delivered={{{actual}}};
wire [3:0] a_ref=a+{{3'b0,h[0]&~pins[0]}}, b_ref=b+{{3'b0,h[1]&~pins[1]}};
assign ok=(a_next==a_ref && b_next==b_ref && ({phase_next})==~phase && delivered=={{phase,b,a}});
assign faulty=ok && ({{delivered[8:2],delivered[0],delivered[1]}}=={{phase,b,a}});
endmodule
"""
(out/"check.v").write_text(dut)
(out/"check.ys").write_text("read_verilog check.v\nprep -top check\nsat -verify -prove ok 1\nsat -falsify -prove faulty 1 -show-inputs -dump_json swapped-pads.json\n")
with (out/"proof.log").open("w") as log:
    subprocess.run([yosys,"-Q","-s","check.ys"],cwd=out,stdout=log,check=True)
assert (out/"swapped-pads.json").is_file()
print("Settled discrete channel/pad transition SAT PASS; swapped-pad counterexample saved")
