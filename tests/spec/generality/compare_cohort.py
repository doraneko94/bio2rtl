"""Compare both compiler releases on exactly the same machine-code listings."""
import argparse
import json
from pathlib import Path
import subprocess

parser=argparse.ArgumentParser()
parser.add_argument("previous_cli",type=Path)
parser.add_argument("results",type=Path)
args=parser.parse_args()
out=args.results.resolve()
summary={}
def config_summary(report):
    configs=report["allocation"]["configurations"]
    return {"features":[f["kind"] for f in report["functions"]["features"].values()],
            "named_residual":report["functions"]["residual"],
            "conditional":[{"devices":c["devices"],"method":c.get("implementation")}
                           for c in configs if c["status"]=="CONDITIONAL MATCH" and not c["unassigned"]],
            "generated_sample_kernel":any(c.get("implementation")=="CPU sampled transfer with PWM wrap polling"
                                          and c.get("pico_sdk_startup_c") and not c["unassigned"] for c in configs)}
for cohort in ("practical","holdout"):
    for listing in sorted((out/cohort).glob("*/program.dis")):
        current=json.loads((listing.parent/"analysis/report.json").read_text())
        folder=out/"before"/cohort/listing.parent.name
        folder.mkdir(parents=True,exist_ok=True)
        subprocess.run([args.previous_cli.resolve(),"spec",listing,"-o",folder],check=True,stdout=subprocess.DEVNULL)
        previous=json.loads((folder/"report.json").read_text())
        assert previous["machine_sha256"]==current["machine_sha256"]
        summary[f"{cohort}/{listing.parent.name}"]={"machine_sha256":current["machine_sha256"],
                 "before":config_summary(previous),"after":config_summary(current)}
(out/"before/comparison.json").write_text(json.dumps(summary,indent=2)+"\n")
for name, row in summary.items():
    print(name, {k:(len(row[k]["conditional"]),row[k]["generated_sample_kernel"]) for k in ("before","after")})
