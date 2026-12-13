"""Finite cycle-by-cycle pin witness for the cold RTL, even if its universal proof timed out."""
import argparse
import json
import os
from pathlib import Path
from itertools import islice
import random
from assess import ROOT, oracle, holdout, run

def check(project,observer,out):
    name=project.parent.name
    model=oracle if name in oracle.PINS else holdout
    image=project.parent/'timing-evidence/cpu/imem.bin'
    mapped=project/'tr1um/sampled_proof.json'
    rec=json.loads(mapped.read_bytes())
    out.mkdir(parents=True)
    rng=random.Random(20261214)
    words=list(islice(model.samples(name),36))+[rng.getrandbits(model.PINS[name][0]) for _ in range(48)]
    vectors=out/'stimulus.json'
    vectors.write_text(json.dumps(dict(input=words)))
    trace=out/'trace.json'
    res=run(out,'official',[observer,image,mapped,vectors,trace,str(rec['period_clocks']),'0'],90)
    if res['status']!='PASS':return res
    data=json.loads(trace.read_bytes())
    iv=[os.getenv('IVERILOG','iverilog')]
    if os.getenv('IVERILOG_BASE'):iv+=['-B',os.environ['IVERILOG_BASE']]
    res=run(out,'compile',[*iv,'-g2012','-s','pads_tb','-o','pins.vvp',project/'timing/target.v',ROOT/'tests/timing/startup/pads_tb.sv'],90)
    if res['status']!='PASS':return res
    res=run(out,'pins',[os.getenv('VVP','vvp'),'pins.vvp','+edges='+str(trace)+'.edges',
            '+origin='+str(data['origin']),'+restart='+str(data['last_divider_reset'])],90)
    return dict(res,aclk=data['end_aclk']-data['origin'],reset=data['last_divider_reset'],
                first_wait=data['first_park'],samples=len(words),period=rec['period_clocks'],
                scope='Finite standard host sequence. Actual pad drive and external stimulus resolved every half-cycle.')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('proofs','observer','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    for verilog in a.proofs.glob('*/timing-deploy/timing/target.v'):
        project=verilog.parents[1]
        out=a.out/project.parent.name
        result=check(project,a.observer,out)
        (out/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        print(project.parent.name,result['status'],flush=True)
