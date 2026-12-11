"""Publish only official-main rewritten listings and separate qualification evidence."""
import argparse
import json
from pathlib import Path
from shutil import copyfile


def extract(folder, observation):
    report = json.loads((folder / "spec/report.json").read_bytes())
    assert report["machine_sha256"] == observation["sha256"]
    s = report["semiconductor_selection"]
    ics = [(list(p["devices"]), p["packages"], p["classification"]) for p in s["specialist_ics"]]
    ics += [(p.get("devices", [p["part"]]), p["packages"], p["classification"])
            for p in s["functional_substitutions"]]
    req = s["requirements"]
    return dict(machine_sha256=report["machine_sha256"], bytes=observation["bytes"],
                model=observation["source_model"],
                features=[{k: f[k] for k in ("kind", "width", "edge")} for f in report["functions"]["features"].values()],
                recognized_cuts=[dict(kind=g["kind"], root=g["root"], width=g.get("width_bits"),
                                      selected=g.get("parameters", {}).get("selected"))
                                 for g in report["architecture"]["groups"] or []],
                retained_internal_bits=req["internal_state_bits"], timebase=req["timebase"],
                timing=observation["timing"], source_waits=observation["source_waits"],
                specialist_bindings=ics, mcu={m["part"]: m["status"] for m in s["microcontrollers"]},
                main_checker_findings=len(observation["checks"]["main"]),
                gpio_operand_edges={q: t["gpio_operand_enabled_core_edges"] for q,t in observation["traces"].items()},
                independent_pads_q256={k:v for k,v in observation["independent_pads_q256"].items()
                                       if k in ("status", "samples", "output_changes", "difference")})


def publish(run, dest):
    dest.mkdir(parents=True, exist_ok=True)
    results = {}
    for observation in json.loads((run / "study.json").read_bytes()):
        case, variant = observation["case"], observation["variant"]
        if case == "explicit-0" or variant not in ("original", "repaired"):
            continue
        folder = run / case / variant
        results.setdefault(case, {})[variant] = extract(folder, observation)
        if variant == "repaired":
            copyfile(folder / "program.dis", dest / (case + ".dis"))
    assert len(results) == 4
    for pair in results.values():
        assert pair["repaired"]["main_checker_findings"] == 0
        assert pair["repaired"]["independent_pads_q256"]["samples"] == 512
        assert pair["repaired"]["independent_pads_q256"]["status"] == "PASS"
        assert pair["original"]["independent_pads_q256"]["status"] == "FAIL"
    (dest / "selection.json").write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    publish(args.run, args.destination)
