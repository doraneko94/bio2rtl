"""Prove numbered comparator outputs against the guarded event IR on arbitrary old state."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "production"))
from packages import compare_digit


def prove(folder, yosys, out):
    r = json.loads((folder / "report.json").read_bytes())
    c = next(x for x in r["allocation"]["configurations"] if "event_predicate_ports" in x)
    rel = r["functions"]["evidence"]["event_relation"]
    guards = {g["id"]: g["expression"] for g in rel["predicates"]}
    width = {s["id"]: s["width"] for s in rel["state"]}
    for mutate in (False, True):
        inputs, checks, wiring = set(), [], []
        out.mkdir(parents=True, exist_ok=True)
        def net(n):
            return {"3V3": "1'b1", "GND": "1'b0"}.get(n, n)
        def operand(e):
            if e[0] == "CONST":
                return f"32'd{int(e[1]) & 0xffffffff}"
            assert e[0] == "REG"
            bits = [f"old_{e[1]}_{i}" for i in reversed(range(width[e[1]]))]
            inputs.update(bits)
            return "{" + ",".join(bits) + "}"
        for port in c["event_predicate_ports"]:
            op, a, b = guards[port["predicate"]]
            assert op == "ULT"
            checks.append(f"({net(port['result'])} == ({operand(a)} < {operand(b)}))")
        driven = set()
        def drive(n, expression):
            if n == "NC":
                return
            assert n not in driven
            driven.add(n)
            wiring.append(f"assign {n} = {expression};")
        for i, u in enumerate(c["assignments"]):
            assert u["part"] in ("CD74HC85", "CD74HC85E")
            pins = u["pins"].copy()
            if mutate and i == 0:
                pins["7"], pins["5"] = pins["5"], pins["7"]
            name = lambda j: pins[str(j)]
            signal = lambda j: net(name(j))
            compare_digit(name, signal, lambda ids: "{"+",".join(signal(j) for j in reversed(ids))+"}", drive)
        stem = "reversed" if mutate else "guards"
        verilog = ("module top(" + ",".join("input "+n for n in sorted(inputs)) + ",output ok);\n"
                   + "\n".join(f"wire {n};" for n in sorted(driven)) + "\n" + "\n".join(wiring)
                   + "\nassign ok = " + " && ".join(checks) + "; endmodule\n")
        (out / (stem + ".v")).write_text(verilog)
        mode = "-falsify -dump_vcd reversed.vcd" if mutate else "-verify"
        command = f"read_verilog {stem}.v; prep -top top; check -assert; sat {mode} -prove ok 1 -show-inputs"
        run = subprocess.run([yosys, "-p", command], cwd=out, capture_output=True, check=True)
        (out / (stem + ".log")).write_bytes(run.stdout)
        assert (b"model found: FAIL" if mutate else b"SUCCESS") in run.stdout
    print(len(checks), "comparator outputs proved, reversed output detected")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ("report", "yosys", "out"):
        p.add_argument(arg, type=Path)
    args = p.parse_args()
    prove(args.report, args.yosys.resolve(), args.out)
