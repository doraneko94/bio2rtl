"""Rebuild linked images and independent pad traces in a fresh output directory."""
import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path
import model

HERE = Path(__file__).resolve().parent
def freeze(sim, out, suite=model):
    records={}
    for name in suite.PINS:
        dest=out/name
        result=subprocess.check_output([sys.executable,HERE.parents[1]/'examples/assemble_bio.py',
            HERE/'sources'/(name+'.S'),sim,dest])
        rec=json.loads(result)
        assert not rec['linked_errors'] and rec['bytes']<=4096
        rows=list(suite.evaluate(name,suite.samples(name)))
        records[name]=dict(**rec,samples=len(rows),trace_sha256=suite.digest(rows))
        for ext in ['dis','bin']:
            target=out/'listings'/(name+'.'+ext)
            target.parent.mkdir(exist_ok=True)
            shutil.copyfile(dest/('program.'+ext),target)
    (out/'manifest.json').write_text(json.dumps(records,indent=2)+'\n')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('bio_sim',type=Path)
    p.add_argument('out',type=Path)
    args=p.parse_args()
    freeze(args.bio_sim,args.out)
