"""Independently qualify the initialized boundary when the cold proof is unavailable."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
from assess import HERE, run

def check(evidence,cli,out,listings=HERE/"listings"):
    name=evidence.parent.name
    kind=evidence.name.split('-')[0]
    d=out/name/kind
    d.mkdir(parents=True,exist_ok=True)
    cfg=d/'project.toml'
    cfg.write_text((evidence.parent/(kind+'.toml')).read_text().replace('sampled_divider_restart=true','sampled_divider_restart=false'))
    cmd=[cli,'deploy',listings/f'{name}.dis','-c',cfg,'--timing-evidence',evidence,
            '--formal-yosys',os.environ['BIO2RTL_PROOF_YOSYS'],'-o',d/'deploy']
    res=run(d,'initialized',cmd,120)
    if (d/'deploy/report.json').exists():
        report=json.loads((d/'deploy/report.json').read_bytes())
        res.update({k:report[k] for k in ('levels','period','deadline','io_schedule')})
    (d/'result.json').write_text(json.dumps(res,indent=2)+'\n')
    print(name,kind,res['status'],flush=True)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('cli','proofs','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    p.add_argument('--listings',type=lambda s:Path(s).resolve(),default=HERE/'listings')
    p.add_argument('--jobs',type=int,default=2)
    a=p.parse_args()
    paths=[p for p in a.proofs.glob('*/*-evidence') if (p/'peripherals/gpio-writes/result.json').is_file() and not (a.out/p.parent.name/p.name.split('-')[0]/'result.json').exists()]
    with ThreadPoolExecutor(a.jobs) as pool:list(pool.map(lambda e:check(e,a.cli,a.out,a.listings),sorted(paths)))
