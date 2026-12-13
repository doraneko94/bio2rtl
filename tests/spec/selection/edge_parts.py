"""Replay reported divider wiring against the assembly's independent phase counter.

An exhaustive product-state traversal covers arbitrary held levels and clean
input edges after common reset. Physical apertures and elapsed time are open.
"""
import argparse
from collections import deque
from copy import deepcopy
import json
from pathlib import Path


def check(wiring, wrong_edge=False):
    ring = "stages" in wiring
    if ring:
        seed = tuple(wiring["initial_ring_bits_lsb_first"])
        tap = lambda q: q[0] ^ (wiring["tap_pin_role"] == "Q_n")
        published = wiring["registered_output"]
        reset = wiring["reset_output"] if published else tap(seed)
    else:
        seed = 0
        low, high = wiring["tap_bits_lsb_zero"]
        def lane(role):
            pins = wiring["ff_pins"][role]
            return pins[0] if isinstance(pins, list) else pins
        assert wiring["output_pin"] in (lane("Q"), lane("Q_n"))
        complement = wiring["output_pin"] == lane("Q_n")
        reset = wiring["ff_initial_q"] ^ complement
    queue = deque([(0, 0, 0, seed, reset)])
    seen = set()
    while queue:
        state = queue.popleft()
        if state in seen:
            continue
        seen.add(state)
        old, phase, source, q, pin = state
        if source != pin:
            return False, len(seen)
        for level in (0, 1):
            step = old == 0 and level == 1
            phase_d = (phase + step) % 4
            output = int(phase_d < 2) if step else source
            active = (old == 1 and level == 0) if wrong_edge else step
            qd, out = q, pin
            if active:
                if ring:
                    qd = (1 - q[-1], *q[:-1])
                    out = tap(q if published else qd)
                else:
                    qd = (q + 1) % 16
                    out = ((q >> low) ^ (q >> high) ^ complement) & 1
            queue.append((level, phase_d, output, qd, out))
    return True, len(seen)


def verify(report):
    offers = report["semiconductor_selection"]["functional_substitutions"]
    results = []
    for offer in offers:
        if offer["classification"] not in ("FULL_FUNCTION_MATCH", "ASSISTED_MATCH"):
            continue
        w = offer["implementation"]
        good, count = check(w)
        assert good and not check(w, wrong_edge=True)[0]
        fault = deepcopy(w)
        if "stages" in w:
            fault["tap_pin_role"] = "Q_n" if w["tap_pin_role"] == "Q" else "Q"
        else:
            fault["tap_bits_lsb_zero"][0] = fault["tap_bits_lsb_zero"][1]
        assert not check(fault)[0]
        results.append(dict(devices=offer.get("devices", [offer["part"]]),
                            packages=offer["packages"], reachable_states=count,
                            wrong_edge="COUNTEREXAMPLE", wrong_tap="COUNTEREXAMPLE"))
    assert results and min(row["packages"] for row in results) == 1
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    print(json.dumps(verify(json.loads(args.report.read_bytes())), indent=2))
