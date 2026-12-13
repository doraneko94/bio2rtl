"""Run real headless Xschem and compare every interface and cell against the selected mapped core."""
import argparse
import json
import sys
from pathlib import Path
from boundaries import HERE
from schematics import verify

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("frontend",type=lambda s:Path(s).resolve())
    p.add_argument("out",type=lambda s:Path(s).resolve())
    p.add_argument("groups",nargs="+",type=lambda s:Path(s).resolve())
    a=p.parse_args()
    for group in a.groups:
        for proof in sorted(group.glob("*/asic/sampled_proof.json")):
            source=proof.parent
            dest=a.out/group.name/source.parent.name
            if (dest/"actual.json").is_file():
                recorded=json.loads((dest/"actual.json").read_bytes())
                if recorded["mapped_sha256"]!=json.loads(proof.read_bytes())["physical_verilog_sha256"]:
                    raise ValueError("new mapped core needs a new output directory")
                continue
            record=verify(source,dest,a.frontend)
            record["mapped_sha256"]=json.loads(proof.read_bytes())["physical_verilog_sha256"]
            (dest/"actual.json").write_text(json.dumps(record,indent=2)+"\n")
            print(group.name,source.parent.name,record.get("compare",{}).get("status"),flush=True)
