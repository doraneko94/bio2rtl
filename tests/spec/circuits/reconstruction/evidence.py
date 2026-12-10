"""Summarize an offline CLI replay with the frozen C probes and denominators."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
from shutil import copyfile
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from mapping_evidence import numbered_configuration, read, score, write
from publish_mapping import diagrams


def export_examples(run, destination):
    cases = [("held-out/5", "tally"), ("held-out/8", "rounded"), ("held-out/11", "extrema")]
    for key, name in cases:
        folder = destination / name
        folder.mkdir(parents=True, exist_ok=True)
        for filename in ("architecture.svg", "report.html", "report.json"):
            copyfile(run / key / filename, folder / filename)
        copyfile(run / "input" / key / "program.dis", folder / "program.dis")
        page = (folder / "report.html").read_text()
        (folder / "functional.svg").write_text(diagrams(page))
        method = {"tally": "Observable logic in shared-select packages",
                  "extrema": "Hierarchical state cell pin mapping"}.get(name)
        if method is None:
            continue
        wiring = re.search(
            rf"<details><summary>[^<]* · {re.escape(method)} · [^<]*</summary>"
            r"<pre>[^<]*</pre><details><summary>Physical wiring diagram</summary>(<svg.*?</svg>)",
            page, re.S,
        )
        assert wiring, f"No physical drawing for {method} in {key}"
        (folder / "packages.svg").write_text(wiring[1])


def summarize(run, base, partition):
    suite = Path(__file__).resolve().parents[2] / "cover/independent"
    scores, counts = score(run, suite)
    rows = {}
    for key, result in read(run / "summary.json").items():
        report = read(run / key / "report.json")
        assert report["machine_sha256"] == base["cases"][key]["machine_sha256"]
        functions = report["functions"]
        evidence = functions.get("evidence") or {}
        configurations = report["allocation"]["configurations"]
        circuits = functions.get("circuits") or evidence.get("retired_read_circuits") or {}
        transfer = evidence.get("word_transfer") or {}
        guards = [g["parameters"] for g in circuits.get("groups", []) if g["kind"] == "qualified_event"]
        events = {g["bindings"]["event"] for g in guards if g.get("sample_edge")}
        expanded = [
            dict(cell=b["cell"], word=b["state_word"], root=b["root"], bits=b["width_bits"])
            for cfg in configurations for b in cfg.get("cell_bindings", [])
        ]
        rows[key] = dict(
            initialized=result["initialized_graph_check"],
            dedicated_full=sum(map(numbered_configuration, configurations)),
            storage_bounds=transfer.get("proved_width_reductions", []),
            regenerated_edge_nets=sorted(events),
            newly_materialized_edge_nets=sorted(e for e in events if transfer and e >= len(transfer["nodes"])),
            qualified_guards=len(guards),
            expanded_state_cells=expanded,
            multi_output_placements=sum(len(c.get("cell_bindings", [])) > 1 for c in configurations),
            profile=result["profile"],
            cell_candidates=result["cell_candidates"],
            allocation_search_nodes=report["allocation"]["search_nodes"],
        )
    if partition:
        raw = (run / "filter" / "report.json").read_bytes()
        assert partition["report_sha256"] == hashlib.sha256(raw).hexdigest()
        assert partition["machine_sha256"] == base["cases"]["filter"]["machine_sha256"]
        rows["filter"]["partitioned_initialized"] = partition["status"]
    cohort = [r for k, r in rows.items() if k.startswith("held-out/")]
    reconstruction = dict(
        inputs=len(rows),
        initialized_proven=sum(
            r["initialized"] == "PASS" or r.get("partitioned_initialized") == "PASS"
            for r in rows.values()
        ),
        fixed_inputs=len(cohort),
        fixed_initialized_proven=sum(r["initialized"] == "PASS" for r in cohort),
        fixed_complete_numbered_inputs=sum(r["dedicated_full"] > 0 for r in cohort),
        fixed_complete_numbered_alternatives=sum(r["dedicated_full"] for r in cohort),
        proved_width_reductions=sum(len(r["storage_bounds"]) for r in rows.values()),
        qualified_guards=sum(r["qualified_guards"] for r in rows.values()),
        regenerated_edge_nets=sum(len(r["regenerated_edge_nets"]) for r in rows.values()),
        newly_materialized_edge_nets=sum(len(r["newly_materialized_edge_nets"]) for r in rows.values()),
        expanded_state_cells=sum(len(r["expanded_state_cells"]) for r in rows.values()),
        inputs_with_expansions=sum(bool(r["expanded_state_cells"]) for r in rows.values()),
        multi_output_placements=sum(r["multi_output_placements"] for r in rows.values()),
    )
    return dict(
        reconstruction=reconstruction,
        base_revision="dc56a2ab1827d59b8f0a8b809836eb1532d1bae0",
        before=base["after"], after=counts,
        evidence="Original fixed C probes and input vectors. Resource ownership includes partial placements.",
        initialized_monolithic=Counter(r["initialized"] for r in rows.values()),
        cases=rows, units={i: r["units"] for i, r in scores.items()},
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("run", "baseline", "out"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--partition", type=Path)
    parser.add_argument("--examples", type=Path)
    args = parser.parse_args()
    if args.examples:
        export_examples(args.run, args.examples)
    write(args.out, summarize(args.run, read(args.baseline), read(args.partition) if args.partition else None))
