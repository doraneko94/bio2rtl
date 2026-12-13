"""Inject faults into linked programs and generated numbered netlists; retain the first observable error."""
import argparse
import json
import sys
from pathlib import Path

import model
from pins import compare

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "comprehensive"))
from mutations import check

PROGRAMS = {
    "rare_high_bit": ("rare_escape_counter", "addi x8,x8,1", "addi x8,x8,1\n    andi x8,x8,255"),
    "limit_as_invariant": ("variable_limit_timer_10bit", "andi x8,x5,1023", "andi x8,x5,1023\n    bgeu x13,x8,show\n    mv x8,x13"),
    "switched_guard": ("variable_limit_timer_10bit", "bltu x8,x13,increase", "bgeu x8,x13,increase"),
    "oldest_not_removed": ("rolling_population_9", "sub x9,x9,x11", "addi x9,x9,0"),
    "narrow_population": ("rolling_population_9", "sub x9,x9,x11", "sub x9,x9,x11\n    andi x9,x9,7"),
    "drive_high": ("dual_open_drain_exchange", "mv x21,x12", "ori x12,x12,96\n    mv x21,x12"),
    "shared_enables": ("dual_open_drain_exchange", "slli x12,x12,4", "andi x12,x12,2\n    slli x12,x12,4\n    srli x13,x12,5\n    slli x13,x13,6\n    or x12,x12,x13"),
    "clear_fixed_enable": ("dual_open_drain_exchange", "clear:\n", "clear:\n    li x13,196608\n    mv x25,x13\n"),
    "exchanged_lanes": ("dual_rotate_filter", "add x9,x9,x11", "add x9,x8,x11"),
}


def wire_fault(label, part, pins):
    if label == "load_polarity" and part == "SN74HC161N":
        pins["9"] = "GPIO22"
    elif label == "carry_disconnected" and part == "SN74HC161N" and pins["10"] != "3V3":
        pins["10"] = "GND"
    elif label == "swapped_compare_inputs" and part == "CD74HC85E":
        pins["9"], pins["10"] = pins["10"], pins["9"]
    elif label == "wrong_compare_cascade" and part == "CD74HC85E" and pins["2"] != "GND":
        pins["2"], pins["4"] = pins["4"], pins["2"]
    elif label == "omitted_storage_clock" and part == "SN74HC595N":
        pins["12"] = pins["11"]


def main(args):
    args.out.mkdir(parents=True)
    results = {}
    def record(label, result):
        results[label] = result
        (args.out / "results.json").write_text(json.dumps(results, indent=2) + "\n")
        print(label, result["status"], flush=True)
    for label, change in PROGRAMS.items():
        record(label, check(label, change, args.cli, args.sim, args.out, model, HERE / "sources"))
    for label, name in [("load_polarity", "reload_timer_6bit"), ("carry_disconnected", "reload_timer_6bit"),
                        ("swapped_compare_inputs", "latched_compare_4bit"),
                        ("wrong_compare_cascade", "serial_threshold_ge_8bit"),
                        ("omitted_storage_clock", "serial_threshold_ge_8bit")]:
        result = compare(args.assessed / name / "spec/report.json", model, args.out / label,
                         lambda i, device, pins: wire_fault(label, device, pins))
        log = result.get("reason", [])
        detected = result["status"] == "FAIL" and any("FATAL: tb.sv" in line for line in log)
        record(label, {"status": "DETECTED" if detected else "UNDETECTED", "program": name, "witness": log})
    return all(v["status"] == "DETECTED" for v in results.values())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("cli", "sim", "assessed", "out"):
        parser.add_argument(key, type=lambda s: Path(s).resolve())
    sys.exit(not main(parser.parse_args()))
