"""Contrast the original divider with adjacent divisors. Each trial starts a fresh pinned RTL process."""
import argparse
import json
import hashlib
import os
from pathlib import Path
import subprocess

p = argparse.ArgumentParser()
p.add_argument("evidence", type=Path, help="previous cover qualification root with probes and imem images")
p.add_argument("output", type=Path)
p.add_argument("replay", type=Path)
args = p.parse_args()
args.output.mkdir(parents=True, exist_ok=True)
rows = []
failures = []
original_fetch = {}
for case in sorted((args.evidence / "probes").iterdir()):
    suite, number = case.name.rsplit("-", 1)
    for q in (256, 255, 257, 254, 259):
        path = args.output / f"{case.name}-{q}.json"
        subprocess.run([args.replay, args.evidence/suite/number/"imem.bin", path, case/"reference.so"],
                       env={**os.environ, "BIO_PROBE_QUANTUM": str(q)}, check=True, stdout=subprocess.DEVNULL)
        data = json.loads(path.read_text())
        key, hits = max(data["requested_pre_core_edge_pc_address_ready_dead"].items(), key=lambda p: p[1])
        if q == 256:
            original_fetch[case.name] = key
            fixture = args.evidence/suite/number
            failure = json.loads((fixture/"official.json").read_text())
            assert failure["status"] == "FAIL"
            digest = lambda name: hashlib.sha256((fixture/name).read_bytes()).hexdigest()
            failures.append(dict(machine_sha256=digest("program.bin"), loaded_imem_sha256=digest("imem.bin"),
                                 quantum_clocks=q, first_difference=failure["first_difference"],
                                 status="FAIL", scope="Historical finite official-RTL startup fixture, its load image, reset and stimulus",
                                 half_clocks=data["half_clocks"], quantum_releases=data["quantum_releases"],
                                 gpio_visits=data["visits"], most_frequent_fetch=key, pre_edge_count=hits))
        rows.append(dict(case=case.name, divider=q, samples_visited=data["visits"],
                         most_frequent_fetch=key, core_edges=hits,
                         fclk_ready_valid_edges=data["fclk_ready_valid_edges"]))
(args.output/"startup-observations.json").write_text(json.dumps(failures,indent=2)+"\n")
(args.output/"summary.json").write_text(json.dumps(rows, indent=2)+"\n")

# Contrast the precise fetch address that dominates each original run. Missing
# addresses at a different Q mean the instruction retired along another fetch
# sequence; preserve that as a missing observation.
phase = []
for case, key in original_fetch.items():
    prefix = "/".join(key.split("/")[:2]) + "/"
    for q in (254, 255, 256, 257, 259):
        data = json.loads((args.output/f"{case}-{q}.json").read_bytes())
        bins = {k.removeprefix(prefix): n for k,n in data["requested_pre_core_edge_pc_address_ready_dead"].items() if k.startswith(prefix)}
        phase.append(dict(case=case, divider=q, original_pc_and_fetch_address=prefix.rstrip("/"),
                          pre_core_edge_ready_dead_histogram=bins, gpio_reads=data["visits"],
                          fclk_ready_valid_edges=data["fclk_ready_valid_edges"]))
(args.output/"phase-at-original-fetch.json").write_text(json.dumps(phase,indent=2)+"\n")
