"""Challenge a real pad allocation and corrupt a live intermediate in a real shared controller."""
import argparse
import copy
import json
import os
import re
import shutil
import sys
from pathlib import Path
from boundaries import HERE
from collect import validate, read, write
from assess import ROOT, run

def check(q, out):
    out.mkdir(parents=True)
    name="dual_open_drain_exchange"
    report=read(q/"final"/name/"spec/report.json")
    validate(report)
    bad=copy.deepcopy(report)
    req=bad["semiconductor_selection"]["requirements"]
    req["known_gpio_count"]=len(req["input_pins"])+len(req["output_pins"])
    try:
        validate(bad)
    except AssertionError as e:
        assert "counted twice" in str(e)
    else:
        raise AssertionError("double-counted BUS pads escaped validation")
    result={"duplicated_gpio":dict(status="DETECTED",original=report["semiconductor_selection"]["requirements"]["known_gpio_count"],
        mutant=req["known_gpio_count"],shared=list(sorted(set(req["input_pins"])&set(req["output_pins"]))))}

    name="dual_rotate_filter"
    shared=q/"shared"/name/"deployment"
    stages=read(shared/"schedule.json")["stages"]
    # Find a slot that remains live across a different write phase.
    choice=next((i,j,s["slot"]) for i,s in enumerate(stages) for j,t in enumerate(stages[i+2:],i+2)
        if s["node"] in t["args"] and all(a["slot"]!=s["slot"] for a in stages[i+1:j]))
    i,j,slot=choice
    enable=f"enable{slot}) tmp{slot} <= write{slot};"
    text=(shared/"core.sv").read_text()
    assert text.count(enable)==1
    (out/"core.sv").write_text(text.replace(enable,enable+f" else if (active && phase == {i+1}) tmp{slot} <= 32'hdeadbeef;"))
    shutil.copyfile(shared/"schedule.json",out/"schedule.json")
    proof=run(out,"premature",[sys.executable,ROOT/"tests/timing/word_schedule/prove.py",
        os.environ["BIO2RTL_PROOF_YOSYS"],q/"final"/name/"portable/core.sv",out,out/"proof"],180)
    evidence=read(out/"proof/result.json",{})
    failed=[k for k,r in evidence.get("partitions",{}).items() if r["status"]=="COUNTEREXAMPLE"]
    assert proof["status"]=="FAIL" and failed,proof
    result["premature_slot_write"]=dict(status="DETECTED",producer=i,consumer=j,slot=slot,checks=failed,
        counterexample=read(out/"proof"/(failed[0]+"-cex.json")))
    write(out/"results.json",result)

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("q","out"):p.add_argument(key,type=lambda s: Path(s).resolve())
    check(**vars(p.parse_args()))
