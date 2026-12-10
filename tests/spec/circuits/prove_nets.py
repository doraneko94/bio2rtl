"""Compare every retained net with the corresponding node of the original transfer.

Only bits claimed variable or constant-one by the cut are compared here.
The separate feedback / pad miter includes omitted zeros and forgotten state.
"""
import json
from pathlib import Path
import subprocess
import sys

from prove import module

def write_miter(folder):
    report=folder/"report.json"
    graph=json.loads(report.read_text())["functions"]
    c=graph["circuits"]
    rtl=module(report,"m").split("assign result[")[0].replace("output [607:0] result","output ok")
    checks,domain=[],[]
    for k,b in enumerate(graph["evidence"]["word_transfer"]["invariant"][:19]):
        mask=~(b["ones"]^b["possible"]) & 0xffffffff
        if mask:
            domain.append(f"((state[{k*32}+:32] & 32'h{mask:08x})==32'h{b['ones']:08x})")
    operators={"and":"&","or":"|","xor":"^","both":"&&","either":"||","eq":"==","ne":"!=","ltu":"<","add":"+","sub":"-"}
    for key,n in sorted(c["nets"].items(),key=lambda kv:int(kv[0])):
        op=n["op"]
        args=[f"c{i}" for i in n["inputs"]]
        if op=="sample": rhs="state[608+:32]"
        elif op=="previous": rhs=f"state[{32*n['value']}+:32]"
        elif op=="literal": rhs=f"32'd{n['value']}"
        elif op=="select": rhs=f"{args[0]} ? {args[1]} : {args[2]}"
        elif op=="lts": rhs=f"$signed({args[0]}) < $signed({args[1]})"
        elif op in ("shr","shl","sar"):
            left=f"$signed({args[0]})" if op=="sar" else args[0]
            rhs=left+{"shr":" >> ","shl":" << ","sar":" >>> "}[op]+args[1]+"[4:0]"
        else: rhs=f"{args[0]} {operators[op]} {args[1]}"
        mask,ones=n["variable_mask"],n["fixed_ones"]
        # The retained mask is unsigned. Keep its expression context out
        # of SAR so a negative operand sign-extends before masking.
        rtl+=f"wire [31:0] raw{key}=({rhs});\n"
        rtl+=f"wire [31:0] c{key}=(raw{key} & 32'h{mask:08x}) | 32'h{ones:08x};\n"
        if mask|ones: checks.append(f"(((c{key} ^ n{key}) & 32'h{mask|ones:08x})==0)")
    rtl+="assign ok=! ("+" && ".join(domain or ["1"])+") || ("+" && ".join(checks or ["1"])+"); endmodule\n"
    (folder/"net-miter.v").write_text(rtl)
    return len(checks)


def prove(folder, yosys):
    n=write_miter(folder)
    with (folder/"net-proof.log").open("w") as log:
        subprocess.run([yosys,"-p","read_verilog net-miter.v; prep -top m; techmap; opt -full; sat -timeout 120 -prove ok 1 -verify"],cwd=folder,stdout=log,stderr=subprocess.STDOUT,check=True)
    print(folder,n,"observable net comparisons PASS",flush=True)

if __name__=="__main__":
    for arg in sys.argv[2:]:
        folder=Path(arg)
        if (folder/"sampled-circuits.sv").is_file(): prove(folder,Path(sys.argv[1]).resolve())
