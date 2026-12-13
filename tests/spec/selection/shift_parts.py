"""Check visible HC194 Q pins against each identified, initialized serial-shift cut."""
import argparse
from itertools import product
import json
from pathlib import Path


def verify(run):
    results = []
    for case in json.loads((run / "summary.json").read_bytes()):
        report = json.loads((run / case / "report.json").read_bytes())
        for offer in report["semiconductor_selection"]["functional_substitutions"]:
            if offer["part"] not in ("CD74HC194", "CD74HC194E"):
                continue
            source = next(g for g in report["architecture"]["groups"]
                          if g["root"] == offer["root"] and g["kind"] == "serial_shift")
            params = source["parameters"]
            assert params["initial"] == 0 and params["write_when"] == offer["guards"]
            assert params["serial_gpio"] == offer["serial_gpio"]
            # PDIP16 and SOIC16 Q0..Q3 are pins 15,14,13,12. Cascaded DSR samples previous Q3.
            width, lanes = offer["width"], 4 * offer["packages"]
            bits = sorted(offer["outputs"], key=lambda bit: bit["bit"])
            positions = [(b["package"] - 1)*4 + (15,14,13,12).index(b["pin"]) for b in bits]
            assert len(set(positions)) == width and all(0 <= pos < lanes for pos in positions)
            mask = (1 << width) - 1
            def observe(bank):
                return sum(((bank >> pos) & 1) << i for i,pos in enumerate(positions))
            checks = 0
            for bank, shift, serial, clear in product(range(1 << lanes), (0,1), (0,1), (0,1)):
                old = observe(bank)
                ref = ((old << 1) | serial) & mask if params["direction"] == "left" else (old >> 1) | (serial << (width-1))
                next_bank = ((bank << 1) | serial) if shift else bank
                assert observe(0 if clear else next_bank) == (0 if clear else ref if shift else old)
                checks += 1
            results.append(dict(case=case, root=offer["root"], packages=offer["packages"],
                                direction=params["direction"], visible_bits=width, one_step_checks=checks))
    assert results
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    print(json.dumps(verify(parser.parse_args().run),indent=2))
