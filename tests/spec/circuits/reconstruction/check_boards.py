"""Run the independent pin checks after an offline corpus replay."""
from concurrent.futures import ThreadPoolExecutor
import argparse
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent


def check(folder, yosys):
    cfgs = json.loads((folder / "report.json").read_bytes())["allocation"]["configurations"]
    boards = [c for c in cfgs if c.get("logical_scope") and c.get("external_components")]
    event = [c for c in boards if c.get("event_bank")]
    if event:
        subprocess.run([sys.executable,ROOT/"clocked_pins.py",folder,yosys], check=True)
    boards=[c for c in boards if not c.get("event_bank")]
    if not boards:
        return
    if all(len(b.get("combinational_regions", [])) > 8 for b in boards):
        # This oracle targets sampled boards with static publication and carry
        # chains. An unsupported model fails the run, never skips a board.
        if any(b.get("quality_alternative") for b in boards):
            subprocess.run([sys.executable, ROOT/"region_pins.py", folder, yosys, "--alternative"],check=True)
        for fault in ([], ["--miswire"], ["--boundary-miswire"]):
            subprocess.run([sys.executable, ROOT/"region_pins.py", folder, yosys, *fault],check=True)
    else:
        subprocess.run([sys.executable, ROOT.parents[1]/"production/packages.py", yosys, folder],check=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("run",type=Path)
    p.add_argument("yosys",type=Path)
    args = p.parse_args()
    cases = sorted(f.parent for f in args.run.glob("**/report.json")
                   if len(f.relative_to(args.run).parts)<=3)
    assert len(cases)==44, f"expected 44 completed normal reports, got {len(cases)}"
    with ThreadPoolExecutor(max_workers=4) as pool:
        list(pool.map(lambda f: check(f,args.yosys.resolve()),cases))
