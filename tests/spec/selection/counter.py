"""Check the offered HC163 state update against its bound functional cell."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "circuits"))
from prove_architecture import cell_equation


def check(folder, report, offer, yosys, broken_carry):
    group = next(g for g in report["architecture"]["groups"]
                 if g["root"] == offer["root"] and g["parameters"].get("cell") == "event_saturating_up")
    model = group["parameters"]
    bound = model["bindings"]
    assert bound["event"] == offer["count_enable"]["sampled_event_net"]
    assert offer["initial"] == model["initial"] == 0
    pins = offer["pins"]
    assert pins["Q"] == [14, 13, 12, 11]
    assert [pins[k] for k in ("CLK", "CLR_n", "ENP", "ENT", "RCO", "LOAD_n")] == [2, 1, 7, 10, 15, 9]
    digits = offer["packages"]
    total = digits * len(pins["Q"])
    clear = offer["synchronous_clear"]
    assert clear is not None and clear["net"] == bound["clear"]
    limit = offer["count_enable"]["q_less_than"]
    assert limit.bit_length() == offer["width_bits"] <= total
    # The unused high Q pins have a zero reset seed; prove they remain zero.
    lines = [f"module top(input [{total-1}:0] q, input pulse, clear_input, output ok);",
             f"wire enabled = pulse && (q < 32'd{limit});",
             "wire reset = " + ("" if clear["active_high"] else "!") + "clear_input;",
             f"wire [{total-1}:0] d;"]
    carry = "1'b1"
    for digit in range(digits):
        bits = f"[{4*digit+3}:{4*digit}]"
        ent = "1'b1" if broken_carry else carry
        lines.append(f"assign d{bits} = reset ? 0 : (enabled && {ent}) ? q{bits} + 1'b1 : q{bits};")
        carry = f"({ent} && (&q{bits}))"
    equation = cell_equation(model["equation"], {"q":"q", "event":"pulse", "clear":"clear_input"})
    lines += [f"assign ok = (q > 32'd{limit}) || (d == {equation} && d <= 32'd{limit});", "endmodule"]
    mode = "-falsify" if broken_carry else "-verify"
    path = folder / ("broken-counter.v" if broken_carry else "counter.v")
    path.write_text("\n".join(lines))
    subprocess.run([yosys, "-Q", "-p", f"read_verilog {path.name}; prep -top top; check -assert; sat {mode} -prove ok 1"],
                   cwd=path.parent, stdout=subprocess.DEVNULL, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("yosys", type=Path)
    args = parser.parse_args()
    report = json.loads((args.folder / "report.json").read_bytes())
    offers = [a for c in report["allocation"]["configurations"] if {"SN74HC163N", "SN74HC163"} & c["devices"].keys()
              for a in c["assignments"] if a.get("method") == "Cascaded enabled synchronous counter"]
    assert offers
    for offer in offers:
        check(args.folder, report, offer, args.yosys.resolve(), False)
        if offer["packages"] > 1:
            check(args.folder, report, offer, args.yosys.resolve(), True)
    print(f"{len(offers)} state updates verified")
