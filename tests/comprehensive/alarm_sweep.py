"""Partition exhaustive alarm tests by threshold. Every chunk programs thresholds through the pins."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
from assess import HERE, official, oracle

def sweep(name,thresholds,out,sim):
    words=[16,0]
    for t in thresholds:
        for i in reversed(range(8)):
            bit=(t>>i)&1
            words.extend((bit,bit|2,bit))
        words.extend((0,4,0))
        for v in range(256):
            words.extend((v<<5,(v<<5)|8))
    rows=list(oracle.evaluate('serial_limit_alarm',words))
    folder=out/name/str(thresholds[0])
    folder.mkdir(parents=True)
    res=official(folder,HERE/'listings'/f'{name}.bin',rows,256,sim,113)
    return dict(res,first_threshold=thresholds[0],last_threshold=thresholds[-1],pairs=256*len(thresholds))

def suffix(name,seed,out,sim):
    # The last full serial transfer makes receive=threshold=255. The last
    # measurement sets alarm=0. Re-establish these states through the pins.
    words=list(oracle.samples('serial_limit_alarm',seed))
    short=words[-(8*3+2+256*2+257):]
    rows=list(oracle.evaluate('serial_limit_alarm',short))
    full=list(oracle.evaluate('serial_limit_alarm',words))
    assert rows[-257:]==full[-257:]
    folder=out/name/str(seed)
    folder.mkdir(parents=True)
    r=official(folder,HERE/'listings'/f'{name}.bin',rows,512,sim,170)
    return dict(r, seed=seed, matching_frozen_tail=257)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('sim',type=lambda s:Path(s).resolve())
    p.add_argument('out',type=lambda s:Path(s).resolve())
    p.add_argument('--jobs',type=int,default=3)
    p.add_argument('--tails-only',action='store_true')
    a=p.parse_args()
    for name in ('serial_limit_alarm','serial_limit_alarm_alt'):
        if a.tails_only:
            tail=[suffix(name,k,a.out,a.sim) for k in (20261213,20261214)]
            (a.out/name/'tails.json').write_text(json.dumps(tail,indent=2)+'\n')
            continue
        with ThreadPoolExecutor(a.jobs) as pool:
            result=list(pool.map(lambda t:sweep(name,range(t,t+16),a.out,a.sim),range(0,256,16)))
        (a.out/name/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        print(name,sum(r['pairs'] for r in result if r['status']=='PASS'),flush=True)
