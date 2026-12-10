"""Swap the address pins of a placed decoder and replay the original sample contract."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/"production"))
from packages import miter

if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("folder",type=Path)
    p.add_argument("yosys",type=Path)
    a=p.parse_args()
    cfg=next(c for c in json.loads((a.folder/"report.json").read_bytes())["allocation"]["configurations"]
             if "SN74LVC139A" in c["devices"])
    rows=deepcopy(cfg["assignments"])
    dec=next(p["pins"] for p in rows if p["part"]=="SN74LVC139A")
    assert dec["2"]!=dec["3"] and dec["1"]=="GND"
    dec["2"],dec["3"]=dec["3"],dec["2"]
    reference=(a.folder/"package-reference.sv").read_text()
    width=int(re.search(r"reg \[(\d+):0\] state;", reference)[1])+1
    (a.folder/"address-fault.sv").write_text(miter(rows,False,width,aliases=cfg["shared_registers"]))
    cmd=("read_verilog -sv package-reference.sv address-fault.sv; prep -top m -flatten; check -assert; "
         "sat -seq 10 -timeout 40 -set-at 1 rst 1 -falsify -prove ok 1 -show x -dump_vcd address-fault.vcd")
    run=subprocess.run([a.yosys.resolve(),"-p",cmd],cwd=a.folder,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    (a.folder/"address-fault.log").write_bytes(run.stdout)
    assert run.returncode==0 and b"model found: FAIL" in run.stdout
    print("Swapped physical address inputs produced a counterexample")
