"""Rebuild the independent stimuli, expected traces and post-link screened machine images."""
import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path
from reference import PINS, digest, evaluate, samples

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]

def freeze(upstream, out, names, model=evaluate, stimulus=samples):
    records = {}
    for name in names:
        dest = out/name
        dest.mkdir(parents=True, exist_ok=True)
        raw = subprocess.check_output([sys.executable, ROOT/'examples/assemble_bio.py',
                                      HERE/'sources'/f'{name}.S', upstream, dest])
        record = json.loads(raw)
        if record['bytes']>4096 or record['linked_errors']:
            raise ValueError(record)
        rows = list(model(name, stimulus(name)))
        record.update(samples=len(rows), trace_sha256=digest(rows), seed=20261213)
        records[name] = record
    return records

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('bio_sim',type=Path)
    p.add_argument('out',type=Path)
    a=p.parse_args()
    records=freeze(a.bio_sim,a.out,PINS)
    (a.out/'manifest.json').write_text(json.dumps(records,indent=2)+'\n')
