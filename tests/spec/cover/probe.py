"""Observe the pinned core through all releases, independent of sample-grid mismatches."""
import argparse
import csv
import json
import os
from pathlib import Path
import subprocess

p=argparse.ArgumentParser()
p.add_argument('replay',type=Path)
p.add_argument('image_dir',type=Path)
p.add_argument('source',type=Path)
p.add_argument('app',type=int)
p.add_argument('out',type=Path)
a=p.parse_args()
r=json.loads((a.image_dir/'analysis/report.json').read_text())
e=r['functions']['evidence']
pc=e.get('read_pc',e.get('wait_paths',{}).get('start_gpio_read_pc'))
assert pc is not None
out=a.out.resolve()
out.mkdir(parents=True,exist_ok=True)
lib=out/'reference.so'
subprocess.run(['cc','-shared','-fPIC','-DHOST',f'-DAPP={a.app}','-include',a.source.resolve(),
    '-x','c','-','-o',lib],input=f'const unsigned reference_mask=MASK,boot_probe_sample_pc={pc};\nunsigned external_stimulus(unsigned h){{unsigned x=(h/337u+1)*0x9e3779b9u;x^=x>>16;x*=0x85ebca6bu;return x^(x>>13);}}'.encode(),check=True)
subprocess.run([a.replay.resolve(),(a.image_dir/'imem.bin').resolve(),out/'boot.json',lib],cwd=out,
    env={**os.environ,'BIO_WAIT_TRACE':str(out/'trace.csv')},stdout=subprocess.DEVNULL,check=True)
with (out/'trace.csv').open() as f:
    rows=list(csv.DictReader(f))
holds={}
for row in rows:
    if row['halt']=='1' and row['release']=='1':
        holds.setdefault(row['pc'],set()).add(int(row['half'])//512)
summary={'sample_pc':pc,'release_windows_by_halted_pc':{k:len(v) for k,v in holds.items()},
         'boot':json.loads((out/'boot.json').read_text())}
(out/'result.json').write_text(json.dumps(summary,indent=2)+'\n')
print(a.image_dir,summary['boot']['status'],summary['boot']['visits'],summary['release_windows_by_halted_pc'])
