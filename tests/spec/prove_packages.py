"""SAT proof of the physical octal D-to-Q bindings against the original FF netlist."""
import json
import subprocess
import sys
from pathlib import Path

report=json.loads(Path(sys.argv[1]).read_text())
out=Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=True)
configs=report['allocation']['configurations']
old=next(c for c in configs if c['devices']=={'LTC6900':1,'SN74LV393A':1,'SN74LVC1G74':12})
new=next(c for c in configs if c['devices']=={'LTC6900':1,'SN74LV393A':1,'SN74LVC1G74':1,'SN74LV273A':2})
lanes={}
outputs=[]
refs=[]
def logic(row):
    return {k:v for k,v in row.items() if k not in ('package_binding','dc_levels_capture_to_counter_and_back')}
assert list(map(logic,old['assignments']))==list(map(logic,new['assignments']))
# TI PW pin-function table, expressed independently of the catalog.
d_to_q=dict(zip((3,4,7,8,13,14,17,18),(2,5,6,9,12,15,16,19)))
for a in new['assignments']:
    if (p:=a.get('package_binding')) is None:
        continue
    assert p['CLK']==11 and p['CLR_n']==1 and p['unused_D']=='GND'
    assert a['CLK']=='LTC6900#1.OUT' and a['CLR_n']=='active-low initialization'
    bit=len(outputs)
    pkg=p['unit']
    driver=(pkg,d_to_q[p['D']])
    assert driver not in lanes
    lanes[driver]=bit
    outputs.append((pkg,p['Q']))
    refs.append(bit)
assert len(outputs)==11 and len(set(outputs))==11
values=','.join(f'd[{lanes[q]}]' for q in reversed(outputs))
bad=outputs.copy()
bad[0],bad[1]=bad[1],bad[0]
fault=','.join(f'd[{lanes[q]}]' for q in reversed(bad))
(out/'packages.v').write_text(f'''module check(input [10:0] d,prev,input edge_clk,clear_n,output ok,wrong);
wire [10:0] q=clear_n?(edge_clk?{{{values}}}:prev):0;
wire [10:0] refq=clear_n?(edge_clk?d:prev):0;
wire [10:0] mutant=clear_n?(edge_clk?{{{fault}}}:prev):0;
assign ok=q==refq; assign wrong=mutant==refq;
endmodule
''')
script='read_verilog packages.v; prep -top check; sat -verify -prove ok 1; sat -falsify -prove wrong 1 -show-inputs -dump_json swapped-package-pins.json'
with (out/'proof.log').open('w') as log:
    subprocess.run([str(Path(sys.argv[3]).resolve()),'-Q','-p',script],cwd=out,stdout=log,check=True)
assert (out/'swapped-package-pins.json').is_file()
print('11 physical D/Q lane bindings, shared clock/clear and hold: SAT PASS. Swapped package pins: counterexample.')
