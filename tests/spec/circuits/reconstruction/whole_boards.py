"""Collect unchanged fixed-cohort scores and pin-level proof evidence after replay."""
import argparse
from collections import Counter
from hashlib import sha256
from pathlib import Path
import re
from shutil import copyfile
import sys
import subprocess
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from mapping_evidence import numbered_configuration, read, score, write
from publish_mapping import diagrams


def event_depth(c, original_size):
    nets = c.get("nets", {})
    def depth(i):
        if i < original_size:
            return 0
        n = nets[str(i)]
        return int(n["op"] != "literal") + max((depth(j) for j in n["inputs"]), default=0)
    return {str(g["parameters"]["bindings"]["event"]): depth(g["parameters"]["bindings"]["event"])
            for g in c.get("groups", []) if g["kind"] == "qualified_event"}


def export(folder, target, method):
    target.mkdir(parents=True, exist_ok=True)
    for filename in ("architecture.svg", "report.html", "report.json"):
        copyfile(folder / filename, target / filename)
    page = (folder / "report.html").read_text()
    (target / "functional.svg").write_text(diagrams(page))
    marker = " · " + method + " · "
    start = page.index(marker) + len(marker)
    end = page.index("<summary>Physical wiring diagram</summary>", start)
    assert " · " not in page[start:end]
    svg = re.match(r"<summary>Physical wiring diagram</summary>(<svg.*?</svg>)", page[end:], re.S)
    (target / "packages.svg").write_text(svg[1])


def prove_boards(run, yosys):
    script = Path(__file__).resolve().parents[2] / "production/packages.py"
    folders = []
    for key in read(run / "summary.json"):
        path = run / key / "report.json"
        cfgs = read(path)["allocation"]["configurations"]
        if any(c.get("logical_scope") and c.get("external_components") for c in cfgs):
            folders.append(path.parent)

    def check(folder):
        subprocess.run([sys.executable, script, yosys.resolve(), folder], check=True)
    with ThreadPoolExecutor(max_workers=3) as pool:
        list(pool.map(check, sorted(folders)))


def collect(run, baseline, examples):
    rows = {}
    proofs = Counter()
    suites = Path(__file__).resolve().parents[2] / "cover/independent"
    _, scores = score(run, suites)
    for key, result in read(run / "summary.json").items():
        folder = run / key
        report = read(folder / "report.json")
        configs = report["allocation"]["configurations"]
        boards = []
        nproofs = 0
        for cfg in configs:
            if not numbered_configuration(cfg):
                continue
            integrated = "integrated_state_cells" in cfg
            checks = cfg.get("external_components") and cfg.get("logical_scope")
            if checks:
                impl = cfg.get("implementation", "")
                suffix = "-dag" if impl == "Observable logic in shared-select packages" else ""
                if integrated:
                    suffix += "-integrated"
                    if impl.startswith("Synchronous counter"):
                        suffix += "-counter"
                    if impl.startswith("Shift register"):
                        suffix += "-shift"
                if cfg.get("timing_variant"):
                    suffix += "-buffered"
                assert "SUCCESS" in (folder / f"package-proof{suffix}.log").read_text()
                assert "FAIL" in (folder / f"package-mutant{suffix}.log").read_text()
                nproofs += 1
            boards.append(dict(method=cfg.get("implementation"), parts=cfg["devices"],
                               ics=cfg["chip_count"], nets=len(cfg["package_nets"]),
                               pin_endpoints=sum(map(len, cfg["package_nets"].values())),
                               unassigned=cfg["unassigned"], integrated=integrated,
                               state_cells=len(cfg.get("integrated_state_cells", [])),
                               shared_register_bits=len(cfg.get("shared_registers", {})),
                               visited_word_nets=len(cfg.get("residual_word_nets", [])),
                               placement_trials=cfg.get("placement_search", {}).get("trials"),
                               timing=cfg.get("package_paths", {}).get("status")))
        ev = report["functions"].get("evidence") or {}
        c = report["functions"].get("circuits") or ev.get("retired_read_circuits") or {}
        depth = event_depth(c, len(ev.get("word_transfer", {}).get("nodes", [])))
        status = result["initialized_graph_check"]
        proofs[status] += 1
        rows[key] = dict(boards=boards, previous_boards=baseline["cases"][key]["dedicated_full"],
                         checked_sampled_boards=nproofs, initialized_graph=status,
                         unclosed_trials=report["allocation"].get("integrated_placement_failures", []),
                         event_logic_depth=depth, profile=result["profile"],
                         search_nodes=report["allocation"]["search_nodes"], machine_sha256=report["machine_sha256"])
    partition = read(run / "filter/partition/summary.json")
    assert partition["report_sha256"] == sha256((run/"filter/report.json").read_bytes()).hexdigest()
    assert partition["status"] == "PASS"
    if examples:
        for key, name, method in [("held-out/11","extrema","Functional cells with wired residual logic"),
                                  ("held-out/8","rounded","Functional cells with wired residual logic"),
                                  ("held-out/5","tally","Synchronous counter with wired residual logic")]:
            export(run/key, examples/name, method)
    cohort = [v for k,v in rows.items() if k.startswith("held-out/")]
    return dict(baseline="9fac8400aa1c303c2e9cfa649f465b51276133c2",
                before=baseline["after"], after=scores,
                sampled_monolithic=proofs, partitioned_filter=partition["status"],
                held_out_complete_inputs=sum(bool(r["boards"]) for r in cohort),
                held_out_alternatives=sum(len(r["boards"]) for r in cohort),
                newly_complete=[k for k,v in rows.items() if v["boards"] and not v["previous_boards"]],
                sampled_pin_proofs=sum(v["checked_sampled_boards"] for v in rows.values()), cases=rows)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for arg in ("replay", "baseline", "output"):
        cli.add_argument(arg, type=Path)
    cli.add_argument("--examples", type=Path)
    cli.add_argument("--prove-boards", type=Path, metavar="YOSYS")
    args = cli.parse_args()
    if args.prove_boards:
        prove_boards(args.replay, args.prove_boards)
    write(args.output, collect(args.replay, read(args.baseline), args.examples))
