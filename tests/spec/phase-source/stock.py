"""Compare the frozen linked binaries to their independent pad traces using stock bio-sim."""
import argparse
import json
from pathlib import Path
import sys
from freeze import CASES, WIDTH, HERE
sys.path.insert(0,str(HERE.parent/'acceptance'))
from observe import compare_pads

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('images',type=Path);p.add_argument('sim',type=Path)
    a=p.parse_args()
    vectors=json.loads((HERE/'vectors.json').read_bytes())
    results={}
    for case,width in zip(CASES,WIDTH):
        results[case]=compare_pads((a.images/case).resolve(),a.sim.resolve(),vectors['inputs'],vectors['outputs'][case],width)
    (a.images/'official.json').write_text(json.dumps(results,indent=2)+'\n')
    print(json.dumps(results))
