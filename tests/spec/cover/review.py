"""Confirm that identified groups own the exact signals previously certified by audit.py."""
import argparse
import json
from pathlib import Path
import subprocess

from sys import path
path.insert(0, str(Path(__file__).resolve().parents[1] / "circuits"))
from audit import new as expected


def verify(folder, yosys):
    # These names belong to the historical evaluation, and never enter spec.
    kinds = {2: ["hysteresis"], 3: ["unsigned_absolute_difference"], 4: ["serial_shift"],
             5: ["population_count"], 6: ["saturating_counter", "increment_when"],
             9: [None], 11: ["serial_shift"], 12: ["saturating_counter"]}
    results = []
    for image, names in kinds.items():
        d = folder / str(image) / "analysis"
        groups = json.loads((d / "report.json").read_text())["functions"]["circuits"]["groups"]
        entries = [case for case in expected[image] if case[0] == "C"]
        checks = []
        for (_, root, expression), kind in zip(entries, names, strict=True):
            row = {"image": image, "previous_reviewed_net": root, "reference": expression, "group": kind}
            if kind == "increment_when":
                params = next(g["parameters"] for g in groups if g["kind"] == "saturating_counter")
                assert params["commands_mutually_exclusive"] and params["decrement_when"] is not None
                actual = params["increment_when"]
                checks.append(f"(n{actual} == n{root})")
                checks.append(f"!(n{actual} && n{params['decrement_when']})")
                row["emitted_net"] = actual
            elif kind:
                g = next(g for g in groups if (g["kind"], g["root"]) == (kind, root))
                row.update(emitted_net=root, width=g["width_bits"], parameters=g["parameters"])
                assert g["member_nets"] and root in g["member_nets"]
                if kind == "serial_shift":
                    assert g["parameters"]["direction"] == "right"
            results.append(row)
        if checks:
            # The original miter supplies the independent expected signal equations
            # and their invariant. Extend its consequent with the new guard checks.
            body = (d / "unit-audit.v").read_text()
            start = body.rindex("); endmodule")
            (d / "group-audit.v").write_text(body[:start] + " && " + " && ".join(checks) + body[start:])
            with (d / "group-audit.log").open("w") as f:
                subprocess.run([yosys, "-p", "read_verilog group-audit.v; prep -top m; techmap; opt; sat -prove ok 1 -verify"],
                               cwd=d, stdout=f, stderr=subprocess.STDOUT, check=True)
    assert len(results) == 9
    (folder / "group-review.json").write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("cohort", type=Path)
    p.add_argument("yosys", type=Path)
    a = p.parse_args()
    verify(a.cohort, a.yosys.resolve())
