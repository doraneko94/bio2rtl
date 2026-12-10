"""Score both executables using the frozen probes and record mapping scope.

Usage: python3 tests/spec/circuits/mapping_evidence.py RUN EVIDENCE
RUN is the output from architectures.py --baseline-cli ... --prove-with ...
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/"cover"))
from score import evaluate

# First blocking operation and its downstream effect, reviewed against the captured nets.
GAPS = {
    "larger": ("I", "Multi-bit unsigned comparison has no word-comparator site in the catalog."),
    "rising": ("D/J", "Combined receiver guards are present. No independent rising event is exported at the retired-read boundary."),
    "left shift": ("J", "Shift data is recovered. A variable number of releases separates retired reads."),
    "modulo twelve": ("C/J", "Conditional wrap through branch joins has no certified modulo-12 replacement. Retired-read cadence is open."),
    "upward comparison": ("I", "The wide less-than output is a cut input to the Boolean control cell."),
    "downward comparison": ("I", "The target-to-state comparison needs a word-comparator resource."),
    "slew state": ("D/F", "Split increment and decrement cones require complementary direction predicates and a state-range invariant."),
    "contact history": ("D/J", "Three old bits suffice for a four-bit new shift result; retained-state width differs from transaction width."),
    "persistent high": ("J/I", "Canonical equality is available at a retired read; physical sample and comparator boundary remain open."),
    "falling": ("D/H", "The retained enable is a conjunction of falling input and a tally limit; a standalone falling probe can agree on finite traces."),
    "saturated tally": ("D/F", "The upper limit is folded into the increment predicate. The unconstrained word exceeds the desired interval."),
    "load command": ("I", "The selected bank drives its select from this comparison; mapping the bank does not implement the compare."),
    "correction": ("I", "No subtractor placement for this word cut."),
    "high window": ("I", "Unsigned biased interval test has a word equation but no matching window peripheral site."),
    "weighted sum": ("C/I", "The word-domain upper bound is loose. No multi-bit shift-add datapath site."),
    "rounded history": ("C/F", "Bitwise possible masks do not recover the least inductive interval of a rounded affine recurrence."),
    "credit tally": ("D/F", "Two mutually exclusive weighted updates are combined using a selected signed delta."),
    "minimum": ("I/G", "The priority-compare register has no direct product. Existing whole-gate fallback is separately assessed."),
    "maximum": ("I/G", "The priority-compare register has no direct product. Existing whole-gate fallback is separately assessed."),
    "retrigger count": ("C", "Countdown reload is recognized but its stored word bound exceeds the intended three-bit count."),
    "active": ("I", "Nonzero is recognized; its wide input is outside the modeled pin LUT."),
}


def read(path):
    return json.loads(path.read_bytes())


def write(path, obj):
    path.write_text(json.dumps(obj, indent=2, sort_keys=True)+"\n")


def score(run, suite):
    output = {}
    scores = Counter()
    for case in read(suite/"expected.json"):
        i = str(case["id"])
        # The scorer expects a folder named analysis and writes its own native test oracle.
        folder = run/"oracle"/i
        folder.mkdir(parents=True, exist_ok=True)
        link = folder/"analysis"
        if not link.exists():
            link.symlink_to((run/"held-out"/i).resolve(), target_is_directory=True)
        r = evaluate(folder, case, suite/"applications.c")
        assert r["observed_pads"] is True
        output[i] = r
        for unit in r["units"]:
            scores.update(units=1, direct=bool(unit["direct"]), width=unit["width_correct"],
                          finite_probe=bool(unit["direct"] or unit["reconstructed"]), assigned=bool(unit["assigned"]))
    return output, scores


def numbered_configuration(cfg):
    return (cfg.get("assessment",{}).get("initialized_output_coverage") is True
            and bool(cfg.get("package_nets"))
            and all(not key.startswith(("ATtiny","AVR","STM","RP","LFE","xc7")) for key in cfg["devices"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("dest", type=Path)
    args = parser.parse_args()
    summary = read(args.run/"summary.json")
    suite = Path(__file__).resolve().parents[1]/"cover/independent"
    args.dest.mkdir(parents=True, exist_ok=True)
    before, base = score(args.run/"baseline", suite)
    after, current = score(args.run, suite)
    unit_rows = []
    cases = {}
    for key, record in summary.items():
        report = read(args.run/key/"report.json")
        old = read(args.run/"baseline"/key/"report.json")
        def discrete(r):
            return sum(numbered_configuration(c) for c in r["allocation"]["configurations"])
        cases[key] = {k:record.get(k) for k in ("machine_sha256","source_model","initialized_graph_check",
            "timeout_stage","completed_proof_stages","logic_nodes","executable_nodes","executable_connections",
            "cell_candidates","selected_cells","profile","baseline_profile","boot_fixture_fail")}
        cases[key].update(before_numbered=discrete(old), after_numbered=discrete(report),
                          legacy_allocation_search_visits=report["allocation"]["search_nodes"])
        if not key.startswith("held-out/"):
            continue
        i=key.split("/")[1]
        for a,b in zip(before[i]["units"],after[i]["units"]):
            assert a["name"]==b["name"]
            fields=("direct","reconstructed","width_correct","assigned")
            gap=GAPS.get(b["name"])
            unit_rows.append(dict(case=int(i),name=b["name"],width=b["bits"],kind=b["kind"],
                before={k:a[k] for k in fields},after={k:b[k] for k in fields},
                first_then_downstream=gap[0] if gap else None,reason=gap[1] if gap else None))
    write(args.dest/"evaluation.json",dict(before=base,after=current,cases=cases,units=unit_rows,
        finite_inputs_per_program=next(iter(after.values()))["samples"],
        comparison="Same programs, C probes, stimuli and score.py. Physical ownership may be partial. Numbered configurations count initialized coverage independently of timing and startup. Profiles measure a single offline CLI process including rendering."))
    print(dict(base),dict(current))


if __name__=="__main__":
    main()
