"""Compare official staging and publication against every sample, and replay every ACLK against deployed RTL."""
import json, os, subprocess,sys
from pathlib import Path
v=json.loads(Path(sys.argv[1]).read_bytes())
p=Path(sys.argv[2]); t=json.loads((p/'trace.json').read_bytes())
ticks=[r for r in t['ticks'] if r['parked']]
assert len(ticks)>=len(v['input'])+1
for i,expected in enumerate(v['expected_data']):
    assert ticks[i+1]['stage']==[expected,v['oe']], (i,expected,ticks[i+1])
    assert ticks[i+1]['published']==ticks[i]['stage']
iv=[os.getenv('IVERILOG','iverilog')]
if 'IVERILOG_BASE' in os.environ:iv+=['-B',os.environ['IVERILOG_BASE']]
subprocess.run([*iv,'-g2012','-s','pads_tb','-o',p/'pins',p/'deployment/core.sv','tests/timing/startup/pads_tb.sv'],check=True)
subprocess.run([os.getenv('VVP','vvp'),p/'pins','+edges='+str(p/'trace.json.edges'),'+origin='+str(t['origin']),'+restart='+str(t['last_divider_reset'])],check=True)
(p/'comparison.json').write_text(json.dumps(dict(official_samples=len(v['input']),pin_aclk=t['end_aclk']-t['origin'],status='PASS',hardware='NOT_TESTED'),indent=2)+'\n')
