"""End-to-end cost of the same anonymous listings on two release binaries."""
import argparse
import json
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter

def run_cost(binary, listing, root):
    with tempfile.TemporaryDirectory(dir=root) as work:
        work = Path(work)
        (work / "input.dis").write_bytes(listing.read_bytes())
        start = perf_counter()
        subprocess.run(["/usr/bin/time", "-f", "%M", "-o", "rss", binary, "spec",
                        "input.dis", "-o", "output"], cwd=work, check=True,
                       stdout=subprocess.DEVNULL)
        seconds = perf_counter() - start
        a = json.loads((work / "output/report.json").read_text())["allocation"]
        fixed = [c for c in a["configurations"] if "LTC6900" in c["devices"]
                 and not c.get("implementation")]
        multisets = {tuple(sorted(row["unit"].split("#")[0] for row in c["assignments"]
                     if "channel" in row)) for c in fixed}
        axes = {r["axis"]: r["value"] for r in a["best_observed"]
                if "without firmware" in r["axis"] or "(100 per part" in r["axis"]}
        return {"nodes":a["search_nodes"], "limit":a["node_limit"],
                "truncated":a["truncated"], "discrete_channel_multisets":len(multisets),
                "conditional_fixed_rows":sum(c["status"]=="CONDITIONAL MATCH" for c in fixed),
                "distinct_conditional_multisets":len({tuple(sorted(c["devices"].items())) for c in fixed
                                                      if c["status"]=="CONDITIONAL MATCH"}),
                "best_observed":axes}, seconds, int((work / "rss").read_text())

def main():
    ap = argparse.ArgumentParser()
    for arg in ("before", "after", "variants", "output"):
        ap.add_argument(arg, type=Path)
    args = ap.parse_args()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    results = {}
    for name in ("parallel","four","nine_workers"):
        rows = {}
        for i in range(3):
            order = ("before","after") if i%2==0 else ("after","before")
            for label in order:
                report, seconds, rss = run_cost(getattr(args,label).resolve(),
                        args.variants / (name+".dis"), args.output.parent)
                row = rows.setdefault(label, {"scope":"whole release CLI including JSON/HTML",
                                  "seconds":[], "max_rss_KiB":[], **report})
                assert all(row[k] == v for k,v in report.items())
                row["seconds"].append(round(seconds,4))
                row["max_rss_KiB"].append(rss)
        for row in rows.values():
            row["median_seconds"] = median(row["seconds"])
            row["median_rss_KiB"] = median(row["max_rss_KiB"])
        results[name] = rows
        print(name, [(k,r["nodes"],r["median_seconds"],r["median_rss_KiB"]) for k,r in rows.items()])
    args.output.write_text(json.dumps(results,indent=2)+"\n")

if __name__ == "__main__":
    main()
