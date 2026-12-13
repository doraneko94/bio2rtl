"""Recheck a composed deadline and the actual mapped circuit without running synthesis twice."""
import argparse
import json
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "comprehensive"))
from assess import ROOT, run


def check(mapped, evidence, listing, checker, dest, budget=180):
    dest.mkdir(parents=True)
    physical = mapped / (listing.stem + ".structural.v")
    args = [checker, evidence / "cpu", mapped, listing, mapped / "bio_program.bin", dest / "proof",
            "--peripherals", evidence / "peripherals", "--physical", physical,
            "--yosys", os.environ["BIO2RTL_PROOF_YOSYS"], "--portable-pins"]
    result = run(dest, "composition", args, budget)
    if result["status"] == "FAIL":
        for log in (dest / "proof").rglob("*.log"):
            if "proof did time out!" in log.read_text(errors="replace")[-1024:]:
                result.update(status="TIMEOUT", solver_log=str(log.relative_to(dest)))
                break
    record = dest / "proof/result.json"
    if record.is_file():
        proof = json.loads(record.read_bytes())
        result["levels"] = proof.get("levels")
        result["composition_status"] = proof["status"]
    deadline = dest / "proof/deadline.json"
    if deadline.is_file():
        data = json.loads(deadline.read_bytes())
        result["deadline"] = {k: data.get(k) for k in ("cpu_back_at_wait_by", "safe_cpu_period",
            "hardware_minimum_spacing", "period", "sufficient_steady_period", "program_sha256")}
    (dest / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    print(listing.stem, result["status"], result.get("levels"), flush=True)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("mapped", "evidence", "listing", "checker", "dest"):
        parser.add_argument(arg, type=lambda s: Path(s).resolve())
    parser.add_argument("--budget",type=int,default=180)
    check(**vars(parser.parse_args()))
