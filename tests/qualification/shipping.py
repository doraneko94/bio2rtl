"""Regenerate both fixed-seed traces and both technology targets for all 31 images."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import model
import unseen
from boundaries import HERE
from recheck import oracle, holdout, recheck

if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for key in ("cli", "work", "out"):
        p.add_argument(key, type=lambda s: Path(s).resolve())
    p.add_argument("--jobs", type=int, default=3)
    p.add_argument("names", nargs="*")
    a = p.parse_args()
    groups = [(unseen, "hold-final"), (model, "final"), (oracle, "old-final"), (holdout, "old-final")]
    jobs = [(n, suite, group) for suite, group in groups for n in suite.PINS if not a.names or n in a.names]
    def qualify(job):
        name, suite, group = job
        listing = (HERE if suite in (model, unseen) else HERE.parent/"comprehensive")/"listings"
        recheck(name, a, suite, a.work/group/name, listing, a.work/"old-final/signed_hysteresis/portable/ulx3s-85")
    with ThreadPoolExecutor(a.jobs) as pool:
        list(pool.map(qualify, jobs))
