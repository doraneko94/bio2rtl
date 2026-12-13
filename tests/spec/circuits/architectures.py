"""Replay the frozen corpus and focused circuits through the ordinary offline CLI."""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
import time
from pathlib import Path
import subprocess
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from report_parity import check
from prove_architecture import ProofTimeout, prove

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("cli", type=Path)
p.add_argument("out", type=Path)
p.add_argument("--baseline-cli", type=Path)
p.add_argument("--prove-with", type=Path)
args = p.parse_args()
out = args.out.resolve()
empty = out/"no-tools"
empty.mkdir(parents=True, exist_ok=True)
results = {}
proofs = {}
workers = ThreadPoolExecutor(max_workers=3)


def run(key, path, cohort=False):
    folder=out/key
    def spec(cli, target):
        start=time.monotonic()
        with subprocess.Popen([cli.resolve(), "spec", path.resolve(), "-o", target],
                              env={"PATH":str(empty),"LANG":"C","HOME":str(empty)}, stdout=subprocess.DEVNULL) as proc:
            _, status, usage=os.wait4(proc.pid,0)
            proc.returncode=os.waitstatus_to_exitcode(status)
            if proc.returncode:
                raise subprocess.CalledProcessError(proc.returncode, proc.args)
        return dict(wall_seconds=round(time.monotonic()-start,4),peak_rss_kib=usage.ru_maxrss)
    profile=spec(args.cli, folder)
    baseline_profile=None
    r=check(folder)
    g=r["functions"]
    a=r["architecture"]
    if args.baseline_cli:
        baseline_profile=spec(args.baseline_cli, out/"baseline"/key)
        old=json.loads((out/"baseline"/key/"report.json").read_bytes())
        def census(graph):
            return {k:(v["kind"],v["width"],v["edge"],v["outputs"],v["initial"]) for k,v in graph["features"].items()}
        assert census(g)==census(old["functions"])
        # Library cuts are additive; the original operators and prior groups stay exact.
        for before,after in ((old["functions"].get("circuits") or {},g.get("circuits") or {}),
                             ((old["functions"]["evidence"] or {}).get("retired_read_circuits") or {},(g["evidence"] or {}).get("retired_read_circuits") or {})):
            assert {k:v for k,v in before.items() if k not in ("groups","storage")}=={k:v for k,v in after.items() if k not in ("groups","storage")}
            assert before.get("storage",[])==[{k:v for k,v in st.items() if k!="preserve_write_bus"} for st in after.get("storage",[])]
            for group in before.get("groups",[]):
                assert any(all(new[k]==v for k,v in group.items() if k!="parameters")
                    and all(new["parameters"].get(k)==v for k,v in group["parameters"].items())
                    for new in after["groups"])
        assert all(e in g["connections"] for e in old["functions"]["connections"])
        assert r["historical_source_startup"]==old["historical_source_startup"]
    logic=a.get("logic") or {"nodes":{},"connections":[]}
    block=a.get("functional_blocks") or {"nodes":{},"connections":[]}
    operators=Counter(n["spec"]["op"] for k,n in logic["nodes"].items() if k.startswith("n"))
    registers={k:n["width"] for k,n in logic["nodes"].items() if k.startswith("w")}
    record=dict(operators=dict(operators),state_widths=registers,machine_sha256=r["machine_sha256"], features=census_list(g), cohort=cohort,
                logic_nodes=len(logic["nodes"]), logic_connections=len(logic["connections"]),
                blocks=dict(Counter(n["kind"] for n in block["nodes"].values())),
                functional_connections=len(block["connections"]), residual=g["residual"],
                hierarchical_groups=[v["kind"] for v in (a["groups"] or [])],
                complete_initialized_configs=sum(c.get("assessment",{}).get("initialized_output_coverage") is True
                    for c in r["allocation"]["configurations"]), source_model=g["model"],
                boot_fixture_fail=bool(r.get("historical_source_startup")), hardware=r["physical_test"])
    net=a["functional_netlist"] or {"nodes":{},"connections":[]}
    candidates=[t for t in a["groups"] or [] if t["parameters"].get("cell")]
    record.update(profile=profile,baseline_profile=baseline_profile,executable_nodes=len(net["nodes"]),
                  executable_connections=len(net["connections"]),cell_candidates=len(candidates),
                  selected_cells=dict(Counter(t["parameters"]["cell"] for t in candidates if t["parameters"]["selected"])))
    if args.prove_with and g.get("circuits"):
        proofs[key]=workers.submit(prove,folder,args.prove_with.resolve(),functional=True)
        record["initialized_graph_check"]="PENDING"
    else:
        record["initialized_graph_check"]="NO_SAMPLED_MITER" if not g.get("circuits") else "NOT_RUN"
    results[key]=record
    print(key,record["initialized_graph_check"],flush=True)


def census_list(graph):
    return [{k:f[k] for k in ("kind","width","edge","initial")} for f in graph["features"].values()]


def listing(archive, member):
    path=out/"input"/member
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_bytes(archive.extractfile(member).read())
    return path


root=Path("docs/baseline")
with tarfile.open(root/"bio2spec-cover-evidence.tar.xz") as archive:
    for cohort in ("independent","held-out","development"):
        for i in range(1,13):
            run(f"{cohort}/{i}",listing(archive,f"{cohort}/{i}/program.dis"),True)
with tarfile.open(root/"bio2spec-generality-evidence.tar.xz") as archive:
    for case,member in {"complementary":"practical/complementary/program.dis","filter":"scale/filter/4096/program.dis",
                        "window":"variants/window_falling.dis"}.items():
        run(case,listing(archive, member))
for case,path in {"divider4":"examples/clock_divider_by4/clock_divider_by4.dis",
                  "i2c":"examples/i2c_gpio_2bit/i2c-gpio-hw.dis",
                  "parallel":"docs/chip-selection/parallel/parallel.dis","meter":"docs/chip-selection/meter/meter.dis",
                  "pwm":"docs/chip-selection/pwm/program.dis"}.items():
    run(case,Path(path))
for key,future in proofs.items():
    try:
        results[key]["initialized_graph_check"]=future.result()
    except ProofTimeout as exc:
        results[key].update(initialized_graph_check="TIMEOUT", timeout_stage=str(exc))
        stages=["word_transfer","pad_initialization","pad_induction"]
        results[key]["completed_proof_stages"]=stages[:stages.index(str(exc))]
    except (AssertionError,subprocess.CalledProcessError) as exc:
        results[key]["initialized_graph_check"]="FAIL"
        print(key, type(exc).__name__, exc, flush=True)
    print(key,results[key]["initialized_graph_check"],flush=True)
workers.shutdown()
(out/"summary.json").write_text(json.dumps(results,indent=2,sort_keys=True)+"\n")
if any(r["initialized_graph_check"]=="FAIL" for r in results.values()):
    sys.exit(1)
