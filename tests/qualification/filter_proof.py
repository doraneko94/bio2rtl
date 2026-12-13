"""Measure the shared mapper, then its independent CPU, pad and standard-start obligations."""
import argparse
import json
import os
import sys
from pathlib import Path
from boundaries import check, HERE
from assess import run, ROOT
from schematics import verify

def qualify(args):
    name = args.listing.stem
    dest = args.out
    dest.mkdir(parents=True)
    project = dest / "project.toml"
    template = (args.assessed / "sample.toml").read_text()
    template = template.replace("sample-equivalent","timing-equivalent")
    project.write_text(template + 'sampled_divider_restart=true\nword_implementation="shared"\n')
    mapped = dest / "tr1um"
    result = {}
    def save():
        (dest / "audit.json").write_text(json.dumps(result, indent=2) + "\n")
    result["map"] = run(dest, "map", [args.cli, "build", args.listing, "-c", project, "--build-dir", mapped], 180)
    save()
    if result["map"]["status"] != "PASS":
        return
    rec = json.loads((mapped / "sampled_proof.json").read_bytes())
    result["physical"] = {k:rec[k] for k in ("total_cells","area_um2","by_type","period_clocks",
        "stored_bits","physical_verilog_sha256","synthesis_seconds","map_seconds","mapped_proof_seconds")}
    result["cuts"] = dict(count=len(rec["shared"]["retirement_cuts"]), stages=rec["shared"]["clocks"])
    save()
    evidence = args.evidence
    if not evidence or not (evidence / "peripherals/gpio-writes/result.json").is_file():
        evidence = dest / "official"
        result["evidence"] = run(dest,"evidence",["bash",ROOT/"tests/timing/prepare_snapped.sh",
            args.listing,mapped,str(rec["period_clocks"]),args.sim,args.projection,args.cli,evidence],240)
        save()
        if result["evidence"]["status"] != "PASS":
            return
    result["composition"] = check(mapped,evidence,args.listing,
        args.cli.parent / "examples/check-gpio-composition",dest / "composition", budget=600)
    save()
    result["schematic"] = verify(mapped,dest / "schematic",args.cli.parent/"bio2rtl-rs")
    save()

if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for key in ("cli","sim","projection","listing","assessed","out"):
        p.add_argument(key,type=lambda s: Path(s).resolve())
    p.add_argument("--evidence",type=lambda s: Path(s).resolve())
    qualify(p.parse_args())
