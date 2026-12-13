"""Replay certified startup and sample boundaries; exercise the conservative period on stock RTL."""
import argparse
import json
from pathlib import Path
import sys
from assess import HERE, ROOT, oracle, holdout, run

def record(name,deploy,observer,image,out):
    model=oracle if name in oracle.PINS else holdout
    out.mkdir(parents=True)
    proof=json.loads((deploy/'report.json').read_bytes())
    if proof['levels']['L3']!='PASS':raise ValueError(proof['levels'])
    q=proof['period']
    safe=proof['deadline']['sufficient_steady_period']
    # First directed transitions and a seeded burst. Use one continuous state history.
    import random
    from itertools import islice
    rng=random.Random(20261214)
    words=list(islice(model.samples(name),16))+[rng.getrandbits(model.PINS[name][0]) for _ in range(32)]
    rows=list(model.evaluate(name,words))
    v={'input':words,'sense':[r[0] for r in rows],'sense_mask':(1<<model.PINS[name][0])-1,
       'data':[d>>16 for _,d,_ in rows],'oe':[oe for _,_,oe in rows]}
    vectors=out/'vectors.json'
    vectors.write_text(json.dumps(v))
    results={'period':q,'sufficient_steady':safe,'L4':proof['levels']['L4'],'pin_test':{}}
    for variant in range(4):
        results['pin_test'][variant]=run(out,'boot'+str(variant),[sys.executable,ROOT/'tests/timing/startup/replay.py',
            observer,image,deploy,vectors,out/f'boot-{variant}','--variant',str(variant)],65)
    results['near_deadline']={}
    for period in (safe-1,safe,safe+1):
        if not 1<=period<=65535:continue
        trace=out/f'q{period}.json'
        rec=run(out,f'q{period}',[observer,image,deploy/'tr1um/sampled_proof.json',vectors,trace,str(period),'0'],60)
        if rec['status']=='PASS':
            t=json.loads(trace.read_bytes())
            ticks=[x for x in t['ticks'] if x['aclk']>t['last_divider_reset']]
            # Keep skips after first useful boundary. A missed first wait is
            # separately visible and does not prove the steady bound is wrong.
            rec.update(first_useful_parked=ticks[1]['parked'], ticks=len(ticks),
                       missed_processing_ticks=sum(not x['parked'] for x in ticks[1:]),
                       first_unparked=next((x['aclk'] for x in ticks[1:] if not x['parked']),None),
                       satisfies_steady_bound=period>=safe)
        results['near_deadline'][period]=rec
    return results

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('proofs','observer','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    for f in sorted(a.proofs.glob('*/*-deploy/report.json')):
        name=f.parents[1].name
        typ=f.parent.name.split('-')[0]
        d=a.out/name/typ
        if d.exists():continue
        m=f.parents[1]/(typ+'-evidence/cpu/imem.bin')
        result=record(name,f.parent,a.observer,m,d)
        (d/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        print(name,typ,[x['status'] for x in result['pin_test'].values()],flush=True)
