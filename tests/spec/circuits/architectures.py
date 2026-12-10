"""Replay the frozen corpus and focused circuits through the ordinary offline CLI."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess
import sys
import tarfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from report_parity import check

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


def run(key, path, cohort=False):
    folder=out/key
    def spec(cli, target):
        subprocess.run([cli.resolve(), "spec", path.resolve(), "-o", target],
                       env={"PATH":str(empty),"LANG":"C","HOME":str(empty)}, check=True, stdout=subprocess.DEVNULL)
    spec(args.cli, folder)
    r=check(folder)
    g=r["functions"]
    a=r["architecture"]
    if args.baseline_cli:
        spec(args.baseline_cli, out/"baseline"/key)
        old=json.loads((out/"baseline"/key/"report.json").read_bytes())
        def census(graph):
            return {k:(v["kind"],v["width"],v["edge"],v["outputs"],v["initial"]) for k,v in graph["features"].items()}
        assert census(g)==census(old["functions"])
        assert g.get("circuits")==old["functions"].get("circuits")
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
    if args.prove_with and g.get("circuits"):
        from prove_architecture import ProofTimeout, prove
        try:
            record["initialized_graph_check"]=prove(folder,args.prove_with.resolve())
        except ProofTimeout as exc:
            record["initialized_graph_check"]="TIMEOUT"
            record["timeout_stage"]=str(exc)
            stages=["word_transfer","pad_initialization","pad_induction"]
            record["completed_proof_stages"]=stages[:stages.index(str(exc))]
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
(out/"summary.json").write_text(json.dumps(results,indent=2,sort_keys=True)+"\n")
