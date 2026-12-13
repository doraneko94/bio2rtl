"""Check reported word lifetimes and multi-bank reservations on a generated cohort."""
import argparse
import json
from pathlib import Path


def peak(circuit):
    nets = {int(i): net for i, net in circuit["nets"].items()}
    roots = [s["d"] for s in circuit["storage"]]
    used, stack = set(), roots.copy()
    while stack:
        i = stack.pop()
        if i not in used:
            used.add(i)
            stack.extend(nets[i]["inputs"])
    # Compare live intervals directly. Reading the inputs and creating the
    # result occupy a common step. All D inputs survive to simultaneous commit.
    end = {i: i for i in used}
    for dest in sorted(used):
        for src in nets[dest]["inputs"]:
            assert src < dest
            end[src] = max(end[src], dest)
    end.update(dict.fromkeys(roots, max(used, default=0) + 1))
    changes = {}
    for i in used:
        if nets[i]["op"] not in ("previous", "literal", "sample"):
            changes[i] = changes.get(i, 0) + 1
            changes[end[i] + 1] = changes.get(end[i] + 1, 0) - 1
    live = maximum = 0
    for i in sorted(changes):
        live += changes[i]
        maximum = max(maximum, live)
    return 4 * maximum


def validate(run):
    schedules = banks = expanded = 0
    for case in json.loads((run / "summary.json").read_bytes()):
        j = json.loads((run / case / "report.json").read_bytes())
        s = j["semiconductor_selection"]
        for m in s["microcontrollers"]:
            for a in m["attempts"]:
                if a.get("word_schedule_peak_temp_bytes") is not None:
                    assert a["word_schedule_peak_temp_bytes"] == peak(j["functions"]["circuits"])
                    xip = a["external_flash_execution"]
                    if xip:
                        assert xip["sample_ceiling_hz"] is None
                        assert a["ram_reservation_bytes"] == xip["data_reservation_bytes"] + xip["code_reservation_in_external_flash_bytes"]
                    schedules += 1
                if "pin_assignment" in a:
                    pins = a["pin_assignment"]
                    assert len(set(p["pad"] for p in pins)) == len(set(p["bio"] for p in pins)) == len(pins)
                    assert len(pins) == s["requirements"]["known_gpio_count"] <= m["gpio_capacity"]
                    assert a["sample_ceiling_hz"] is None and not a["conditional"]
                    used = {pin["pad"].rstrip("0123456789") for pin in pins}
                    assert used == set(a["gpio_banks_used"])
                    if len(used) > 1:
                        banks += 1
                    else:
                        expanded += 1
    assert schedules and banks
    return dict(worker_attempts=schedules, multiple_bank_attempts=banks, expanded_single_bank_attempts=expanded)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run", type=Path)
    print(json.dumps(validate(p.parse_args().run)))
