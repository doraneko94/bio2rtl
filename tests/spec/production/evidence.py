"""Collect compact, reproducible selection evidence from completed qualification runs."""
import argparse
from collections import Counter
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("frozen_inputs", type=Path)
p.add_argument("run", type=Path)
p.add_argument("previous_fpga", type=Path)
p.add_argument("destination", type=Path)
p.add_argument("--cross-chip", action="store_true", help="Include nine cross-chip reports, linked port timings and the fixed-image ranking control.")
args = p.parse_args()
root = args.run
files = {}
evidence = json.loads((root/"selection-evidence.json").read_text())
# A documentation/evidence-only commit leaves this content identity unchanged.
evidence["source_tree_objects"] = {name:subprocess.check_output(["git","rev-parse","HEAD:"+name],text=True).strip()
    for name in ("src","Cargo.toml","Cargo.lock","technology/deployment/devices.json")}
evidence["scope"] = "Digital logic after initialization. Processor throughput estimates require the stated execution conditions. No port, board, or product speed guarantee."


def add(key, source):
    body = source.read_bytes()
    if source.suffix==".dis" and key.startswith("reports/"):
        # objdump prints the input ELF filename in its heading.
        body = body.replace(str(source.resolve().parent).encode()+b"/service.elf:", b"service.elf:")
    if str(Path.home()).encode() in body:
        raise ValueError(f"Machine-local path in {source}")
    files[key] = body

for name in ("development/1/program.dis", "development/2/program.dis", "development/8/program.dis",
             "independent/1/program.dis", "practical/variable_duty/program.dis", "variants/parallel.dis",
             "variants/trigger_pulse.dis", "meter-input/meter.dis", "meter-input/bio2rtl.toml", "held-out/5/program.dis"):
    add("inputs/"+name, args.frozen_inputs/name)

cases = ("hold6","pwm","meter","serial")
if args.cross_chip:
    cases += ("parallel","hold","pulse","tally","vote")
    evidence["source_commit"] = subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()
    evidence["rate_sweep"] = json.loads((root/"rate-sweep/results.json").read_bytes())
    assert [row["first_prototype"] for row in evidence["rate_sweep"]] == ["AVR32DA28","STM32G031K8","RP2040"]
    add("regression/rate-sweep.json",root/"rate-sweep/results.json")
for case in cases:
    folder = root/case
    for path in sorted(folder.iterdir()):
        if path.name in {"report.json","report.html","sampled-circuits.sv"} or path.suffix in {".pio",".c"}:
            add(f"reports/{case}/{path.name}",path)
    for sub in sorted(folder.glob("service-*")) + sorted(folder.glob("port-*")):
        for path in sorted(sub.iterdir()):
            if path.suffix in {".c",".h",".S"} or path.name in {"CMakeLists.txt","service.dis"}:
                add(f"reports/{case}/{sub.name}/{path.name}",path)

evidence["package_induction"] = []
for case in ("hold","hold6","serial","vote","parallel","pwm"):
    for log in sorted((root/case).glob("package-proof*.log")):
        mutant = log.name.replace("proof","mutant")
        assert 'SUCCESS' in log.read_text() and 'FAIL' in (root/case/mutant).read_text()
        vcd = (root/case/mutant).with_suffix(".vcd")
        evidence["package_induction"].append(dict(case=case, variant=log.stem, initialized_induction="PASS",mutant="COUNTEREXAMPLE",
                                                 vcd_sha256=hashlib.sha256(vcd.read_bytes()).hexdigest()))
        if case=="hold6":
            for path in (log,log.with_suffix(".sv"),root/case/mutant,vcd,root/case/"package-reference.sv"):
                add("proofs/hold6/"+path.name,path)
evidence["official_rtl"] = {}
for name in ("development","independent","held-out"):
    report = json.loads((root/name/"official-results.json").read_text())
    statuses = report["status_by_image"]
    evidence["official_rtl"][name] = dict(reference=report["reference_rtl"], contract=report["sample_contract"],
                                           counts=dict(Counter(x["status"] for x in statuses.values())),
                                           failures={i:d for i,d in statuses.items() if d["status"]!="PASS"})
phase = json.loads((root/"startup/summary.json").read_text())
for case in sorted({r["case"] for r in phase}):
    by_div = {r["divider"]:r for r in phase if r["case"]==case}
    assert by_div[256]["samples_visited"]<=1 and by_div[256]["most_frequent_fetch"].endswith("/0/1")
    assert min(by_div[q]["samples_visited"] for q in (255,257))>1
add("startup/phase-comparison.json", root/"startup"/"summary.json")
evidence["clock_phase_replay"] = phase
evidence["over_budget_control"] = json.loads((root/"fast-control/result.json").read_text())
assert evidence["over_budget_control"]["machine_sha256"] == evidence["services"]["meter"]["machine_sha256"]
for suffix in ("O1","O2"):
    row = {}
    for name in ("official","odd"):
        result = json.loads((root/"optimizations"/("encoder-"+suffix)/(name+".json")).read_text())
        row[name]={k: result.get(k) for k in ("quantum_divider","quantum_releases","visits","actual_output_changes","scope")}
    evidence.setdefault("optimized_encoder",{})[suffix]=row


for name in ("official","quantum64"):
    result = json.loads((root/"previous-final/blink"/(name+".json")).read_text())
    evidence.setdefault("instruction_delay_blink",{})[name] = {
        k:result[k] for k in ("quantum_divider","half_clocks","transitions","data_and_half_period_counts","scope")
    }

evidence["fpga_sha256"] = {}
for case in ("divider","i2c"):
    for name in ("core.sv","ulx3s-85/top.sv","ulx3s-85/top.bit"):
        data = (root/"fpga"/case/name).read_bytes()
        assert data == (args.previous_fpga/case/name).read_bytes()
        evidence["fpga_sha256"][case+"/"+name] = hashlib.sha256(data).hexdigest()

tests = (root/("signoff-tests.log" if args.cross_chip else "checked-tests.log")).read_text()
evidence["rust_tests"] = {k:sum(int(n) for n in re.findall(r"(\d+) "+k+";",tests)) for k in ("passed","failed","ignored")}
assert evidence["rust_tests"]["passed"] >= 135 and evidence["rust_tests"]["failed"] == 0
if args.cross_chip:
    def identities(log):
        found, target = set(), ""
        for line in log.splitlines():
            if " Running " in line:
                target = line.strip().split(" (", 1)[0]
            test = re.fullmatch(r"test (\S+) \.\.\. ok", line)
            if test:
                found.add((target, test[1]))
        return found
    before = identities((root/"before.log").read_text())
    after = identities(tests)
    assert len(before) >= 136 and before <= after
    evidence["rust_test_identity_comparison"] = dict(baseline=len(before), retained=len(before & after),
                                                       added=sorted(after-before))
evidence["eda_suites"] = dict(line.split() for line in (root/"eda/status").read_text().splitlines())
assert len(evidence["eda_suites"])==7 and set(evidence["eda_suites"].values())=={"PASS"}
evidence["replayed_selection_suites"] = []
replayed = ("qualify","legacy","scale","practical","optimizations","previous-cohort","expander")
if args.cross_chip:
    exits = dict(line.split() for line in (root/"exits.tsv").read_text().splitlines())
    assert all(exits.get(name) == "0" for name in replayed)
    evidence["replayed_selection_suites"] = list(replayed)
else:
    for name in ("development","independent","held-out",*replayed):
        assert (root/f"final-{name}.log").read_text().splitlines()[-1]=="PASS",name
        evidence["replayed_selection_suites"].append(name)
add("regression/event-areas.txt",root/"areas.log")
evidence["area_regression"] = (root/"areas.log").read_text().splitlines()
evidence["board_test_firmware"] = {}
for board in ("pico","pico2"):
    markers = ("parallel","hold","pulse","serial","tally","packed")
    if args.cross_chip:
        markers += ("meter","hold6","hold6-pwm")
    for case in markers:
        image = root/"bench"/f"{case}-{board}"/("measure.uf2" if case in ("packed","hold6-pwm") else "service.uf2")
        evidence["board_test_firmware"][str(image.relative_to(root))] = hashlib.sha256(image.read_bytes()).hexdigest()

args.destination.mkdir(parents=True,exist_ok=True)
stem = "bio2spec-cross-chip" if args.cross_chip else "bio2spec-production"
summary = stem+"-checks.json" if args.cross_chip else stem+".json"
(args.destination/summary).write_text(json.dumps(evidence,indent=2)+"\n")
with tarfile.open(args.destination/(stem+"-evidence.tar.xz"),"w:xz") as archive:
    for key, body in sorted(files.items()):
        info = tarfile.TarInfo(key)
        info.size = len(body)
        archive.addfile(info,io.BytesIO(body))
