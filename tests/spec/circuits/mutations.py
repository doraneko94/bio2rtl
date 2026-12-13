"""Functional counterexamples for intentionally changed circuits and residual C."""
import argparse
import ctypes
import json
from pathlib import Path
import re
import subprocess

from prove import miter
from exercise import mix_model


def candidate(source, pattern, replacement):
    changed, n=re.subn(pattern,replacement,source,count=1,flags=re.M)
    assert n==1 and source!=changed,pattern
    return changed


def main():
    p=argparse.ArgumentParser()
    for key in ("reports","output","yosys","assembler"): p.add_argument(key,type=Path)
    a=p.parse_args()
    root=a.reports.resolve()
    out=a.output.resolve()
    def folder(i): return root/str(i)/"analysis"
    def sat(name,i,alter):
        d=out/name
        d.mkdir(parents=True,exist_ok=True)
        f=folder(i)
        v=alter((f/"sampled-circuits.sv").read_text())
        (d/"mutated.sv").write_text(v)
        (d/"miter.v").write_text(miter(f/"report.json"))
        script="read_verilog -sv mutated.sv miter.v; prep -top m -flatten; techmap; opt -full; sat -prove ok 1 -show-inputs -show ok -dump_json counterexample.json"
        with (d/"sat.log").open("w") as log:
            subprocess.run([a.yosys.resolve(),"-p",script],cwd=d,stdout=log,stderr=subprocess.STDOUT,check=True)
        assert "model found: FAIL" in (d/"sat.log").read_text()
        assert (d/"counterexample.json").is_file()
    # In the serial input, reverse clock polarity for both the history read and
    # the new sample. Keep payload and previous serial / frame states unchanged.
    r=json.loads((folder(8)/"report.json").read_text())["functions"]["circuits"]
    old=next(s["word"] for s in r["storage"] if s["role"]=="internal" and s["variable_mask"]==1)
    def edge(v):
        for slot in [19,old]:
            v=candidate(v,rf'(= old_and_input\[{slot*32} \+: 32\]);',r"\1 ^ 32'd1;")
        return v
    sat("opposite-clock-edge",8,edge)
    sat("hold-enable",2,lambda v:candidate(v,r'(n\d+) \? (n\d+) : (n\d+);',r'\1 ? \3 : \2;'))
    sat("shift-direction",3,lambda v:candidate(v,r' << ', ' >> '))
    sat("comparison",11,lambda v:candidate(v,r' < ', ' > '))
    # Swap clear and capture priority in the final registered mux. With both
    # asserted and a larger sample the erroneous bank takes D instead of zero.
    def priority(v):
        defs=dict(re.findall(r'wire \[31:0\] (n\d+) = (.*?);',v))
        root=re.search(r'assign next_state\[320 \+: 32\] = (n\d+);',v)[1]
        clear,zero,inner=defs[root].split()[::2]
        hold,old,new=defs[inner].split()[::2]
        return v.replace(f'{root} = {defs[root]};',f'{root} = {hold} ? ({clear} ? {zero} : {old}) : {new};')
    sat("clear-priority",11,priority)
    sat("disconnected-pad",8,lambda v:candidate(v,r'(assign next_state\[512 \+: 32\] = )n\d+',r"\g<1>32'd0"))
    sat("previous-instead-of-next",2,lambda v:candidate(v,r'(assign next_state\[320 \+: 32\] = )n\d+',r'\g<1>old_and_input[320 +: 32]'))
    # Erase just the residual publication operation. Exercise actual emitted C
    # against a trigger + nonzero payload, using the assembled register worker.
    d=out/"omitted-cpu-publication"
    d.mkdir(parents=True,exist_ok=True)
    f=folder(2)
    r=json.loads((f/"report.json").read_text())
    cfg=next(c for c in r["allocation"]["configurations"] if c.get("partition_mode")=="PIO")
    v=(f/cfg["pico_sdk_startup_c"]).read_text()
    (d/"mutation.c").write_text(candidate(v,r'^    w16 = n\d+;',r'    w16 = 0;'))
    (d/"model.c").write_text(mix_model(d,f,cfg,a.assembler.resolve()))
    subprocess.run(["cc","-O2","-shared","-fPIC","-DBIO_HOST_TEST","mutation.c","model.c","-o","negative.so"],cwd=d,check=True)
    lib=ctypes.CDLL(str(d/"negative.so"))
    lib.bio_step(0); lib.bio_step(1|(255<<2))
    value=lib.bio_output()
    assert value!=255<<12
    (d/"counterexample.json").write_text(json.dumps({"inputs":[0,1021],"expected":255<<12,"observed":value})+"\n")
    print("8/8 semantic mutants rejected")
if __name__=="__main__": main()
