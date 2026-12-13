"""Discharge a combinational miter by enumerating its complete synthesized support.

Substitute only bits fixed by the original word invariant. Its basis and next
state closure are obligations in the cut miter. All other input bits, including
the implementation's independently forgotten state, remain independent.
"""
import argparse
import json
from pathlib import Path
import subprocess

from prove import miter


def verify(folder, yosys, what):
    out=folder/"exhaustive-support";out.mkdir(exist_ok=True)
    report=folder/"report.json"
    r=json.loads(report.read_text())
    bounds=r["functions"]["evidence"]["word_transfer"]["invariant"]
    ones=sum(b["ones"] << (32*i) for i,b in enumerate(bounds))
    variable=sum((b["ones"]^b["possible"]) << (32*i) for i,b in enumerate(bounds))
    if what=="cut":
        v=miter(report)
        key="module m(input [639:0] s, input [607:0] forgotten, output ok);"
        replace=key.replace("] s,","] unchecked,")
        wire="s"
        paths="sampled-circuits.sv"
    else:
        v=(folder/"net-miter.v").read_text()
        key="module m(input [639:0] state,output ok);"
        replace=key.replace("] state,","] unchecked,")
        wire="state"
        paths=""
    assert key in v
    v=v.replace(key,replace+f"\nwire [639:0] {wire}=(unchecked & 640'h{variable:x}) | 640'h{ones:x};")
    prefix=f"exhaustive-support/{what}"
    (folder/(prefix+".v")).write_text(v)
    script=f"read_verilog -sv {paths} {prefix}.v; prep -top m -flatten; techmap; opt_expr; opt_clean; write_json {prefix}.json"
    with (folder/(prefix+".log")).open("w") as log:
        subprocess.run([yosys,"-p",script],cwd=folder,stdout=log,check=True)
    design=json.loads((folder/(prefix+".json")).read_text())["modules"]["m"]
    gates={c["connections"]["Y"][0]:(c["type"],{k:v[0] for k,v in c["connections"].items() if k!="Y"}) for c in design["cells"].values()}
    names={bit:f"{name}[{i}]" for name,port in design["ports"].items() if port["direction"]=="input" for i,bit in enumerate(port["bits"])}
    order=[];visited=set();support=set()
    root=design["ports"]["ok"]["bits"][0]
    stack=[(root,False)]
    while stack:
        bit,exit=stack.pop()
        if exit: order.append(bit);continue
        if bit in visited or bit in ("0","1"):continue
        visited.add(bit)
        if bit not in gates:
            assert bit in names,bit
            support.add(bit);continue
        stack.append((bit,True));stack.extend((v,False) for v in gates[bit][1].values())
    inputs=sorted(support)
    assert len(inputs)<=21, f"exhaustive support too large: {len(inputs)}"
    count=1<<len(inputs);mask=(1<<count)-1
    values={"0":0,"1":mask}
    for i,bit in enumerate(inputs):
        stride=1<<i
        values[bit]=(mask//((1<<(2*stride))-1))*(((1<<stride)-1)<<stride)
    for bit in order:
        op,ports=gates[bit];a=values[ports["A"]];b=values[ports["B"]] if "B" in ports else 0
        if op=="$_AND_":v=a&b
        elif op=="$_OR_":v=a|b
        elif op=="$_XOR_":v=a^b
        elif op=="$_NOT_":v=~a
        elif op=="$_MUX_":
            s=values[ports["S"]];v=(a & ~s)|(b&s)
        else:raise ValueError(op)
        values[bit]=v&mask
    result={"method":"Complete enumeration of synthesized Boolean support under original invariant","independent_inputs":[names[b] for b in inputs],"assignments":count,"gates_in_cone":len(order),"counterexamples":(mask^values[root]).bit_count()}
    (folder/(prefix+"-result.json")).write_text(json.dumps(result,indent=2)+"\n")
    assert result["counterexamples"]==0,result
    print(what,result,flush=True)
if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("folder",type=Path);p.add_argument("yosys",type=Path);p.add_argument("kinds",nargs="+",choices=["cut","nets"])
    a=p.parse_args()
    for k in a.kinds:verify(a.folder,a.yosys.resolve(),k)
