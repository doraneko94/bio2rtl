"""Sweep common external level dwell time against the official model and deployed portable pins."""
import json,os,subprocess,sys
from pathlib import Path
from reference import CASES,vectors
cert,out,observer=map(Path,sys.argv[1:])
out.mkdir(parents=True,exist_ok=True)
results={}
for name in CASES:
    w=cert/name/'program'
    v=vectors(name)
    controls=[2] if name!=CASES[2] else [4,8,4096]
    def rises(levels,mask):
        return sum(bool((b&~a)&mask) for a,b in zip([0]+levels,levels))
    for dwell in (2048,768,512,320,192):
        # Make the first two snapshots idle so boot never races the first active edge.
        ext=[v['input'][0]]*(1024//dwell+2)+v['input']+[v['input'][-1]]*4
        actual=out/'test.json'
        actual.write_text(json.dumps(dict(input=[0]*(len(ext)*dwell//512+4),external_levels=ext,level_aclk=dwell)))
        trace=out/'wave.json'
        subprocess.run([observer,w/'evidence/cpu/imem.bin',w/'deployment/tr1um/sampled_proof.json',actual,trace,'512','0'],check=True,stdout=subprocess.DEVNULL)
        t=json.loads(trace.read_bytes())
        ticks=[r for r in t['ticks'] if r['parked']]
        samples=[r['sync2'] for r in ticks]
        ref=vectors(name,samples)
        for i,row in enumerate(ticks[1:]):
            assert row['stage']==[ref['expected_data'][i],v['oe']],(name,dwell,i)
            assert row['published']==ticks[i]['stage']
        subprocess.run([os.getenv('VVP','vvp'),w/'pins','+edges='+str(trace)+'.edges','+origin='+str(t['origin']),'+restart='+str(t['last_divider_reset'])],check=True,stdout=subprocess.DEVNULL)
        results.setdefault(name,[]).append(dict(level_aclk=dwell,half_period_us=dwell/25,source_edges=[rises(ext,c) for c in controls],sampled_edges=[rises(samples,c) for c in controls],official_vs_fpga_aclk=t['end_aclk']-t['origin'],hardware='NOT_TESTED'))
(out/'results.json').write_text(json.dumps(results,indent=2)+'\n')
