"""Execute startup faults through the same emitted-RTL proof and official pad trace."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
deploy, replay, out = map(Path, sys.argv[1:4])
rec = json.loads((deploy/'tr1um/sampled_proof.json').read_text())
trace = json.loads((replay/'trace.json').read_text())
src = (deploy/'core.sv').read_text()
reg = next(i for i in rec['live'] if 0<i<16 and rec['seed'][i]!=0)
seed = rec['seed'][reg]
wait = 'wire tick=elapsed && phase==2;'
faults = {
    'initial_live_value': (f"stored_x{reg}<=32'h{seed:08x};", f"stored_x{reg}<=32'h{seed^1:08x};"),
    'drop_first_sample': (wait, """reg seen;
wire due=elapsed && phase==2;
always @(posedge time_ref or posedge reset) if(reset) seen<=0; else if(due) seen<=1;
wire tick=due && seen;"""),
    'extra_state_update': (wait, 'wire tick=phase==2;'),
    'early_data': ("published<=32'h00000000;",f"published<=32'h{rec['seed'][16]:08x};"),
    'early_oe': ("published_oe<=32'h00000000;",f"published_oe<=32'h{rec['seed'][17]:08x};"),
    'late_completion': (wait,'wire tick=elapsed && phase==3;'),
}
results={}
for name,(before,after) in faults.items():
    assert before!=after and src.count(before)==1
    d=out/name
    d.mkdir(parents=True,exist_ok=True)
    (d/'target.v').write_text(src.replace(before,after))
    (d/'pin_reference.v').write_bytes((deploy/'timing/pin_reference.v').read_bytes())
    with (d/'proof.log').open('w') as log:
        sat=subprocess.run([sys.argv[4],'-Q','-s',(deploy/'timing/pins.ys').resolve()],cwd=d,stdout=log,stderr=log)
    assert sat.returncode and 'proof did fail' in (d/'proof.log').read_text()
    iv=[os.getenv('IVERILOG','iverilog')]
    if 'IVERILOG_BASE' in os.environ: iv+=['-B',os.environ['IVERILOG_BASE']]
    subprocess.run([*iv,'-g2012','-s','pads_tb','-o',d/'test',d/'target.v',HERE/'pads_tb.sv'],check=True)
    pins=subprocess.run([os.getenv('VVP','vvp'),d/'test','+edges='+str(replay/'trace.json.edges'),
                         '+origin='+str(trace['origin']),'+restart='+str(trace['last_divider_reset'])],
                        capture_output=True,text=True)
    diff=re.search(r'ACLK (\d+) generated DATA/OE (\w+/\w+) official (\w+/\w+)',pins.stdout)
    assert pins.returncode and diff,name
    results[name]=dict(sat_counterexample=True,first_pin_difference_aclk=int(diff[1]),generated=diff[2],official=diff[3])
(out/'result.json').write_text(json.dumps(results,indent=2)+'\n')
