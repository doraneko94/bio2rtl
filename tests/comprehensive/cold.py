"""Run the formal standard-start qualification independently of board pin availability."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
from assess import HERE, run


def check(source, cli, dest):
    dest.mkdir(parents=True)
    result = run(dest, 'cold', [cli, 'deploy', HERE/'listings'/(source.name+'.dis'),
                 '-c',source/'timing.toml','--timing-evidence',source/'timing-evidence',
                 '--formal-yosys',os.environ['BIO2RTL_PROOF_YOSYS'],'-o',dest/'deploy'],180)
    (dest/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    print(source.name,result['status'],flush=True)


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('cli','proofs','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    p.add_argument('--jobs',type=int,default=3)
    a=p.parse_args()
    sources=[image.parents[2] for image in sorted(a.proofs.glob('*/timing-evidence/cpu/imem.bin'))]
    with ThreadPoolExecutor(a.jobs) as pool:list(pool.map(lambda s:check(s,a.cli,a.out/s.name),sources))
