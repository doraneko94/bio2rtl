"""Fresh post-implementation transfer oracles. Freeze images before screening their products."""
import argparse
import json
from pathlib import Path
import random
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from evaluate import summarize, validate
from freeze import build_images, compare_pads
from targets import compare_samples
from prove_architecture import prove

WIDTH = dict(cross_counts=7, phase_window=5, framed_bank=4, residue=5)


def reference(name, samples):
    q = saved = old = 0
    for x in samples:
        if name == 'cross_counts':
            q = (q + bool(x & 2 and not old & 2)) % 8
            if old & 1 and not x & 1 and x & 4:
                saved = (saved + 3) % 16
            y = saved * 8 + q
        elif name == 'phase_window':
            q = (q + 1) % 16
            if old & 1 and not x & 1:
                saved = q
            y = 2 * saved + (4 <= q < 8)
        elif name == 'framed_bank':
            if x & 4 and not old & 4:
                saved = q
            if x & 2 and not old & 2:
                q = q // 2 + 8 * (x & 1)
            y = saved
        elif name == 'residue':
            q = (5 * q + (x & 7)) % 32 if x & 8 else q ^ 7
            y = q
        yield y
        old = x


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=['freeze','check'])
    parser.add_argument('work',type=Path)
    parser.add_argument('tools',nargs=2,type=Path,help='bio-sim sources and stock executable, or CLI and Yosys')
    a=parser.parse_args()
    root=a.work.resolve()
    if a.operation=='freeze':
        rng=random.Random(79031)
        samples=[0,15,15,0]*8 + [rng.randrange(16) for _ in range(144)]
        expected={n:list(reference(n,samples)) for n in WIDTH}
        build_images(HERE,a.tools[0],root,WIDTH,samples,lambda n:expected[n])
        (HERE/'vectors.json').write_text(json.dumps(dict(inputs=samples,expected=expected))+'\n')
        (HERE/'manifest.json').write_bytes((root/'manifest.json').read_bytes())
        for n,w in WIDTH.items():
            (HERE/'listings'/f'{n}.dis').write_bytes((root/n/'program.dis').read_bytes())
            outcome=compare_pads(root/n,a.tools[1].resolve(),samples,expected[n],w)
            assert outcome['status']=='PASS',outcome
    else:
        v=json.loads((HERE/'vectors.json').read_text())
        results={}
        for n,w in WIDTH.items():
            out=root/n
            subprocess.run([a.tools[0].resolve(),'spec',HERE/'listings'/f'{n}.dis','--emit-models','-o',out],check=True)
            r=json.loads((out/'report.json').read_text())
            assert r['machine_sha256']==json.loads((HERE/'manifest.json').read_text())['cases'][n]['sha256']
            validate(r)
            finite=compare_samples(out,out/'sampled-circuits.sv',w,v['inputs'],v['expected'][n])
            proof=prove(out,a.tools[1].resolve(),functional=True)
            results[n]=dict(products=summarize(r),machine_sha256=r['machine_sha256'],finite=finite['status'],initialized=proof,samples=len(v['inputs']))
            (root/'blind.json').write_text(json.dumps(results,indent=2)+'\n')
            assert finite['status']==proof=='PASS'
