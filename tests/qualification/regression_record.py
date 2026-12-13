"""Summarize actual legacy runs and compare physical artifacts to the published records."""
import argparse
from collections import Counter
import re
import sys
from pathlib import Path
from boundaries import HERE
from collect import read, sha, write, validate, select
from evaluate import summarize
from assess import ROOT
sys.path.insert(0,str(ROOT/"examples/performance"))
from wiring import configuration

def text(file):
    return file.read_text(errors="replace") if file.is_file() else ""
def collect(q):
    reg=q/"reg"; old=read(ROOT/"docs/comprehensive/regressions.json")
    fixed=read(reg/"fixed/summary.json")
    products=Counter()
    methods={"Periodic CPU publication with edge capture","Independent timer PWM, edge capture and CPU publication",
        "Timer external count and independent capture to SRAM","PIO snapshot with request-paced DMA"}
    for n in fixed:
        report=read(reg/"fixed"/n/"report.json")
        validate(report)
        offered=[r for r in summarize(report).values() if r["status"] in ("CONDITIONAL","DESIGN_CANDIDATE")]
        products.update(dict(candidates=bool(offered),multiple_resources=any(
            opt["method"] in methods for r in offered for opt in r["options"])))
    counts=Counter(r["initialized_graph_check"] for r in fixed.values())
    partition=read(reg/"fixed/filter/partition/summary.json")
    phase=Counter(c["kind"] for r in read(reg/"phase/results.json").values() for c in r["phase"])
    bits={str(p.relative_to(reg/"older-fpga")):sha(p) for p in (reg/"older-fpga").rglob("*.bit")}
    i2c={p.stem:read(p) for p in (reg/"i2c-peer").glob("*.json")}
    gold=read(ROOT/"docs/performance/i2c/results.json")["observations"]
    demos={str(p.parent.relative_to(reg/"performance")):len(configuration(read(p))["assignments"])
        for p in (reg/"performance").glob("*/*/report.json")}
    def audit_cycle(folder):
        return {p.name:(text(p).strip().splitlines()[-1:] if p.name.endswith("-direct.log") else text(p).strip()) for p in sorted(folder.glob("*")) if p.suffix==".tsv" or p.name.endswith("-direct.log")}
    rust=text(reg/"aig-rust.log") or text(reg/"final-rust.log")
    levels=lambda pat:{p.parent.name:read(p).get("levels") for p in reg.glob(pat)}
    area=text(reg/"area-executable.log").splitlines()
    demo_asic={}
    for f in sorted((reg/"demo-asic").glob("*/sampled_proof.json")):
        name=f.parent.name
        measured=read(f)
        published=read(ROOT/"examples"/name/"asic/sampled_proof.json")
        keys="total_cells by_type area_um2 physical_verilog_sha256 status"
        demo_asic[name]=dict(measured=select(measured,keys),same_as_published=select(measured,keys)==select(published,keys))
    return dict(demo_asic=demo_asic,rust_all_targets_all_features=sum(map(int,re.findall(r"^test result: ok\. (\d+) passed;",rust,re.M))),
        rust_failed=bool(re.search(r"test result: FAILED",rust)), fixed_reports=len(fixed),score=read(reg/"score.json")["frozen_score"],
        direct_initialized=counts, filter_partition=partition["status"],initialized_with_partition=counts["PASS"]+int(
            partition["status"]=="PASS" and all(p["status"]=="PASS" for p in partition["obligations"])),
        mcu=products,phase_circuits=phase,performance_ics=demos,sample_deploy=text(reg/"sample-all.log").splitlines(),
        standard_start={p.parent.parent.name:[read(p).get("levels"),read(p.parent.parent/"trace/result.json",{}).get("finite_pin_comparison")]
            for p in (reg/"cold").glob("*/deployment/report.json")},
        shared=levels("portable-*/result.json"),multiple_events=levels("multi-deployment/*/report.json"),
        multiple_event_negatives=read(reg/"multi-negative/results.json"),host=text(reg/"host.log").splitlines()[-3:],
        counter_574=text(reg/"574.log").strip().splitlines()[-1:],counter_slow_repeat=text(reg/"demo.log").splitlines()[-3:],
        counter_slow_independent=text(reg/"standalone-counter-Q17500/verified.txt").strip() or None,
        official_pdm_sweeps=text(reg/"pdm.log").count("65536 official APB output bits verified"),demo_wiring=text(reg/"wiring.log").splitlines()[-3:],
        area_comparisons=area,ULX3S=bits,ULX3S_same_as_baseline=(bits==old["bitstreams"]),
        i2c_conditions_expected=len(gold),i2c_equal_observations=sum(i2c.get(k)==v for k,v in gold.items()),
        i2c_differences=[k for k in gold if k in i2c and i2c[k]!=gold[k]],i2c_missing=sorted(gold.keys()-i2c.keys()),
        cycle={n:audit_cycle(reg/n) for n in ("cycle-divider","actual-cycle-counter","quiet-cycle-divider")},
        wide={p.name:{q.name:read(q/"mapping.json",{}).get("status") for q in p.iterdir() if q.is_dir()}
            for p in (reg/"wide").iterdir()},hardware="NOT_TESTED")
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("work",type=Path);p.add_argument("out",type=Path)
    a=p.parse_args()
    write(a.out,collect(a.work))
