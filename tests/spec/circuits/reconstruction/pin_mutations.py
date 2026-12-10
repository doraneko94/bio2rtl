"""Break one numbered connection at a time on already-proved integrated boards."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "production"))
from packages import miter


def check(root, yosys, out):
    cases = [
        ("held-out/5", "Synchronous counter", "carry-enable", "SN74HC163", 1, "10", "3V3"),
        ("held-out/5", "Synchronous counter", "ignore-priority-clear", "SN74HC163", 0, "1", "reset_n"),
        ("held-out/5", "Synchronous counter", "count-without-event", "SN74HC163", 0, "7", "3V3"),
        ("held-out/8", "Functional cells", "truncate-intermediate-carry", "CD74HC283", 1, "7", "GND"),
        ("held-out/11", "Functional cells", "shared-comparison", "CD74HC85", 1, "2", "3V3"),
        ("development/8", "Shift register", "shift-mode", "CD74HC194", 0, "10", "3V3"),
    ]
    out.mkdir(parents=True, exist_ok=True)
    for key, impl, fault, part, digit, pin, value in cases:
        directory = root / key
        report = json.loads((directory / "report.json").read_bytes())
        cfg = next(c for c in report["allocation"]["configurations"]
                   if c.get("implementation", "").startswith(impl))
        rows = deepcopy(cfg["assignments"])
        pins = [u["pins"] for u in rows if u["part"] == part][digit]
        assert pins[pin] != value
        pins[pin] = value
        ref = (directory / "package-reference.sv").resolve()
        width = int(re.search(r"reg \[(\d+):0\] state;", ref.read_text())[1]) + 1
        (out / f"{fault}.sv").write_text(miter(rows, False, width, aliases=cfg["shared_registers"]))
        cmd = (f'read_verilog -sv "{ref}" {fault}.sv; prep -top m -flatten; check -assert; '
               f'sat -seq 10 -falsify -set-at 1 rst 1 -prove ok 1 -show x -dump_vcd {fault}.vcd')
        with (out / (fault + ".log")).open("w") as log:
            subprocess.run([yosys, "-p", cmd], cwd=out, stdout=log, stderr=subprocess.STDOUT, check=True)
        assert (out / (fault + ".vcd")).stat().st_size
        print(fault, "counterexample", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("replay", "yosys", "out"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    check(args.replay, args.yosys.resolve(), args.out)
