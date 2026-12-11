"""Independent check of the numbered package pins for a hierarchical state cut."""
import argparse
from collections import Counter
from copy import deepcopy
import json
from pathlib import Path
import subprocess

from prove_architecture import cell_equation


def design(report, cfg):
    rows = [a for a in cfg["assignments"] if "pins" in a]
    cells = cfg["cell_bindings"]
    assert Counter(a["part"] for a in rows) == cfg["devices"]
    assert len({a["unit"] for a in rows}) == len(rows)
    groups = { (g["root"], g["parameters"].get("cell")):g for g in report["architecture"]["groups"]}
    circuits = report["functions"]["circuits"]
    states = {r["word"]:r for r in circuits["storage"]}
    boundary, values, gates, drivers, checks = {}, {}, [], set(), []
    q_inputs, captured = set(), {}
    def net(s):
        if s in ("GND","3V3"): return "1'b"+str(int(s=="3V3"))
        assert s.isidentifier()
        values.setdefault(s,"v"+str(len(values)))
        return values[s]
    def drive(pin, expr):
        if pin=="NC": return
        assert pin not in drivers
        drivers.add(pin)
        gates.append(f"assign {net(pin)}={expr};")
    def bus(w,pins):
        return "{"+",".join(net(w[i]) for i in reversed(pins))+"}"

    for cell in cells:
        st=states[cell["state_word"]]
        assert cell["initial"]==st["initial"]==0 and cell["root"]==st["d"]
        assert cell["clock"]=="sample" and cell["clear_n"]=="reset_n"
        g=groups[cell["root"],cell["cell"]]
        names={}
        for port,k in g["parameters"]["bindings"].items():
            n=circuits["nets"][str(k)]
            pins=cell["ports"][port]
            assert len(pins)==max(1,(n["variable_mask"]|n["fixed_ones"]).bit_length())
            for i,signal in enumerate(pins):
                expected = f"n{k}b{i}" if n["variable_mask"]>>i&1 else ("3V3" if n["fixed_ones"]>>i&1 else "GND")
                assert signal == expected
                if signal not in ("3V3","GND"): boundary[signal]=net(signal)
            names[port]="{"+",".join(net(s) for s in reversed(pins))+"}"
        q=cell["ports"]["q"]
        assert cell["width_bits"]==len(q) and len(q)==len(cell["next_bits"])
        assert q_inputs.isdisjoint(q)
        q_inputs.update(q)
        expr=cell_equation(g["parameters"]["equation"], names)
        checks.append(("{" + ",".join(net(s) for s in reversed(cell["next_bits"])) + "}",expr))
    for row in rows:
        w={int(i):v for i,v in row["pins"].items()}
        part=row["part"]
        if part in ("CD74HC85", "CD74HC85E"):
            assert set(w)==set(range(1,17)) and (w[8],w[16])==("GND","3V3")
            a,b=bus(w,[10,12,13,15]),bus(w,[9,11,14,1])
            for op,inp,out in [("<",2,7),("==",3,6),(">",4,5)]:
                f=f"(({a} == {b}) ? {net(w[inp])} : ({a} {op} {b}))"
                drive(w[out],f)
        elif part in ("SN74LV157A", "SN74HC157N"):
            assert set(w)==set(range(1,17)) and (w[8],w[16],w[15])==("GND","3V3","GND")
            for a,b,y in [(2,3,4),(5,6,7),(11,10,9),(14,13,12)]:
                drive(w[y],f"{net(w[1])} ? {net(w[b])} : {net(w[a])}")
        elif part in ("SN74LV273A", "SN74HC273N"):
            assert set(w)==set(range(1,21)) and (w[10],w[20],w[11],w[1])==("GND","3V3","sample","reset_n")
            for d,q in [(3,2),(4,5),(7,6),(8,9),(13,12),(14,15),(17,16),(18,19)]:
                if w[q]!="NC":
                    assert w[q] not in captured
                    captured[w[q]]=w[d]
        else:
            raise AssertionError(part)
    assert captured.keys()==q_inputs and drivers.isdisjoint(boundary)
    for cell in cells:
        assert [captured[q] for q in cell["ports"]["q"]]==cell["next_bits"]
    assert set(values)==set(boundary)|drivers
    inputs=",".join("input "+v for v in boundary.values())
    wires="\n".join("wire "+net(s)+";" for s in sorted(drivers))
    return "\n".join([f"module top({inputs},output ok);",wires,*gates,
        "assign ok="+" && ".join(f"({lhs}==({rhs}))" for lhs,rhs in checks)+";","endmodule"])


def verify(folder,yosys,mutate=False):
    r=json.loads((folder/"report.json").read_bytes())
    configs=[c for c in r["allocation"]["configurations"] if c.get("cell_bindings")]
    assert configs
    def run(c,negative=False):
        try:
            source=design(r,c)
        except (AssertionError,KeyError):
            if negative:return
            raise
        (folder/"expansion.v").write_text(source)
        mode="-falsify" if negative else "-verify"
        result=subprocess.run([yosys,"-p",f"read_verilog expansion.v; prep -top top; check -assert; sat {mode} -prove ok 1"],
                              cwd=folder,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        assert result.returncode==0 and (b"model found: FAIL" if negative else b"SUCCESS!") in result.stdout
    for cfg in configs:
        run(cfg)
        if mutate:
            for kind in ("direction","cascade","width","reset","initial","load","owner"):
                c=deepcopy(cfg)
                rows=c["assignments"]
                if kind=="owner": rows.append(rows[0])
                elif kind=="width": next(a for a in rows if a.get("part") in ("SN74LV273A", "SN74HC273N"))["pins"]["2"]="NC"
                elif kind=="initial": c["cell_bindings"][0]["initial"]=1
                elif kind=="reset": next(a for a in rows if a.get("part") in ("SN74LV273A", "SN74HC273N"))["pins"]["1"]="3V3"
                elif kind=="load":
                    p=next(a["pins"] for a in rows if a.get("part") in ("SN74LV157A", "SN74HC157N") and a["pins"]["1"]==c["cell_bindings"][0]["ports"]["load"][0]);p["1"]="GND"
                else:
                    p=next(a["pins"] for a in rows if a.get("part") in ("CD74HC85", "CD74HC85E") and a["pins"]["2"]!="GND")
                    i,j=("5","7") if kind=="direction" else ("2","4")
                    p[i],p[j]=p[j],p[i]
                run(c,True)
            run(cfg)
    return sum(len(cfg["cell_bindings"]) for cfg in configs)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("yosys",type=Path);p.add_argument("folder",type=Path);p.add_argument("--mutations",action="store_true")
    a=p.parse_args();print("Verified state roots",verify(a.folder,a.yosys.resolve(),a.mutations))
