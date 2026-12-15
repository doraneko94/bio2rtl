"""Check the named FPGA top, before or after ECP5 synthesis, at its public clock and pins."""
import argparse
import csv
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "examples/serial_pdm_8bit"))
from reference import RUN, TICK, model, samples, serial


def vectors(demo):
    if demo == "counter":
        with (ROOT / "examples/counter_capture_8bit/sequence.csv").open() as stream:
            for row in csv.DictReader(stream):
                word = sum(int(row[k]) << i for i, k in enumerate(("COUNT", "CAPTURE", "RESET"), 1))
                yield word, int(row["DATA"])
        return
    pins = list(samples())
    for level in range(256):
        pins.extend([0, *serial(level)])
        for _ in range(256):
            pins.extend((RUN | TICK, RUN))
    for word, expected in zip(pins, model(pins)):
        yield word, expected >> 16


def check(args):
    run = args.out.resolve()
    run.mkdir(parents=True, exist_ok=False)
    report = json.loads((args.deployment / "report.json").read_text())
    top = report["portable_rtl"]["module"]
    assert top in ("counter", "serial_pdm") and report["mode"] == "sample-equivalent"
    q = report["settings"]["divider"]["value"]
    assert q == 500 and report["settings"]["clock_hz"]["value"] == 25_000_000
    # Independent fixture pin assignments; never derive expected wiring from the DUT.
    pins = {"COUNT": 1, "CAPTURE": 2, "RESET": 3} if top == "counter" else {
        "DATA": 1, "SHIFT_CLK": 2, "LATCH": 3, "RESET_n": 11, "TICK": 12}
    assign = "\n".join(f"dut.{name} = (pins >> {bit}) & 1;" for name, bit in pins.items())
    tb = f"""#include "V{top}.h"
#include <iostream>
int main() {{
    V{top} dut;
    auto clock = [&]() {{ dut.clk=0; dut.eval(); dut.clk=1; dut.eval(); }};
    unsigned pins, expected, previous=0, row=0;
    clock(); // FPGA fabric initialization
    while (std::cin >> pins >> expected) {{
        {assign}
        for (unsigned cycle=1; cycle <= 2*{q}; ++cycle) {{
            clock();
            unsigned want = cycle == 2*{q} ? expected : previous;
            if (dut.led != want) {{
                std::cerr << "row " << row << " reference edge " << cycle
                          << " expected " << want << " got " << unsigned(dut.led) << std::endl;
                return 1;
            }}
        }}
        previous=expected; ++row;
    }}
    std::cout << row << " rows matched at every reference edge" << std::endl;
}}
"""
    (run / "bench.cpp").write_text(tb)
    source = args.deployment / ("gates.v" if args.cells else "core.sv")
    sources = [source.resolve()]
    if args.cells:
        sources.extend([f"-I{args.cells.resolve().parent}", args.cells.resolve()])
    subprocess.run([args.verilator, "--cc", "--exe", "--build", "-Wno-fatal", "--top-module", top,
                    *sources, run / "bench.cpp"], cwd=run, check=True)
    with (run / "vectors").open("w+") as stream:
        for word, expect in vectors(top):
            print(word, expect, file=stream)
        stream.seek(0)
        subprocess.run([run / "obj_dir" / f"V{top}"], stdin=stream, check=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("deployment", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--verilator", default="verilator")
    p.add_argument("--cells", type=Path, help="simulate gates.v with the ECP5 simulation library")
    check(p.parse_args())
