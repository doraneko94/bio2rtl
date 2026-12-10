"""Recover a ripple connection from its allocated nets and check a full-width count step."""
import json
from pathlib import Path
import subprocess
import sys

cases=Path(sys.argv[1])
out=Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=True)
for bits in (32,64):
    r=json.loads((cases/f'word{bits}'/'report.json').read_text())
    c=next(c for c in r['allocation']['configurations'] if c['devices'].get('SN74LV393A')==bits//8
           and c['status']=='CONDITIONAL MATCH')
    rows=[row for row in c['assignments'] if 'channel' in row]
    sampler=next(a for a in c['assignments'] if a.get('role')=='input sample')
    assert sampler['D']=='GPIO0' and sampler['CLR_n']=='active-low initialization'
    edges={sampler['unit']+'.Q':'(history & ~level)'}
    taps={}
    width=0
    dut=[]
    for a in rows:
        assert a['part_timing']['edge']=='falling' and a['reset']=='asynchronous active high'
        step=a['part_timing']['width']
        base=a['unit']+'.channel'+str(a['channel'])+'.Q'
        j=width+step-1
        dut.append(f"assign nextq[{j}:{width}]=reset?0:q[{j}:{width}]+{edges[a['CLK']]};")
        for k in range(step):
            tap=base+f'[{k}]'
            edges[tap]=f'(q[{width+k}] & ~nextq[{width+k}])'
            taps[tap]=width+k
        width+=step
    pub=next(a for a in c['assignments'] if a.get('role')=='publish preceding sample')
    assert pub['Q_to_gpio']==8 and pub['CLK']==sampler['CLK'] and pub['CLR_n']==sampler['CLR_n']
    tap=taps[pub['D']]
    assert width==bits
    mod=f'''module check(input [{bits-1}:0] q,input history,level,reset,output ok,bad);
wire [{bits-1}:0] nextq;
{chr(10).join(dut)}
wire [{bits-1}:0] reference=reset?0:q+(history & ~level);
assign ok=nextq==reference && (reset?1'b0:q[{tap}])==(reset?1'b0:q[{bits-1}]);
assign bad=ok && nextq[{bits-1}:4]==q[{bits-1}:4];
endmodule
'''
    (out/f'cascade{bits}.v').write_text(mod)
    with (out/f'cascade{bits}.log').open('w') as log:
        script=f'read_verilog cascade{bits}.v; prep -top check; sat -verify -prove ok 1; sat -falsify -prove bad 1 -show-inputs -dump_json lost-carry{bits}.json'
        subprocess.run([str(Path(sys.argv[3]).resolve()),'-Q','-p',script],cwd=out,stdout=log,check=True)
    assert (out/f'lost-carry{bits}.json').is_file()
    print(bits,"bit settled count and staged output SAT PASS; lost carry detected")
