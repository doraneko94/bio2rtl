"""Bounded pad observations of tight odd/even divisors and an inter-snapshot pulse."""
import argparse
import json
from pathlib import Path
from assess import run

def replay(project,observer,out):
    name=project.parent.name
    # The deadline is an accepted upper bound on return to WAIT; it is not an
    # exact minimum. Exercise neighboring periods on the actual CPU model.
    bound=json.loads((project/'timing/deadline.json').read_bytes())
    safe=bound['sufficient_steady_period']
    mapped=project/'tr1um/sampled_proof.json'
    image=project.parent/'timing-evidence/cpu/imem.bin'
    out.mkdir(parents=True)
    tests={}
    spec=json.loads(mapped.read_bytes())
    q=spec['period_clocks']
    def trace(label,period,v):
        f=out/(label+'.json')
        f.write_text(json.dumps(v))
        tracepath=out/(label+'-trace.json')
        r=run(out,label,[observer,image,mapped,f,tracepath,str(period),'0'],50)
        if r['status']!='PASS':
            tests[label]=r
            return None
        t=json.loads(tracepath.read_bytes())
        processing=[row for row in t['ticks'] if row['aclk']>t['last_divider_reset']][1:]
        tests[label]=dict(r,period=period,sufficient_steady=safe,first_park=t['first_park'],
                          missed_waits=sum(not row['parked'] for row in processing),
                          pin_trace_rows=len(processing))
        return t
    v={'input':[0]*8}
    for period in [safe-1,safe,safe+1]:
        if period>0:trace('period'+str(period),period,v)
    base=trace('idle',q,v)
    if base:
        ticks=[t for t in base['ticks'] if t['parked']]
        # Origin is the APB start boundary, all output times are absolute ACLK.
        offset=ticks[1]['aclk']-base['origin']+q//3
        pad=0  # All fixtures declare pad zero as an input.
        v=dict(v,external_levels=[0]*offset+[1<<pad,0],level_aclk=1)
        pulse=trace('short_pulse',q,v)
        if pulse:
            equal=(base['ticks']==pulse['ticks'])
            def outputs(t):
                return [line.split()[1:] for line in (out/t).read_text().splitlines()]
            tests['short_pulse'].update(offset=offset,width_aclk=1,pad=pad,snapshots_unchanged=equal,
                every_data_oe_edge_unchanged=outputs('idle-trace.json.edges')==outputs('short_pulse-trace.json.edges'))
    (out/'results.json').write_text(json.dumps(tests,indent=2)+'\n')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ('proofs','observer','out'):p.add_argument(k,type=lambda s:Path(s).resolve())
    a=p.parse_args()
    for f in a.proofs.glob('*/timing-deploy/timing/deadline.json'):
        project=f.parents[1]
        dest=a.out/project.parent.name
        if not dest.exists():replay(project,a.observer,dest)
