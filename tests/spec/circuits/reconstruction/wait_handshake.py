"""Bounded check and release-to-release recurrence from REGISTER_RAM RTL equations."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess


def extract(source, signal, assignment):
    matches=re.findall(r'^\s*'+signal+r'\[j\]\s*'+assignment+r'\s*(.*?);',source,re.M)
    if len(matches)!=1:
        raise ValueError(f'Expected exactly one registered-RAM equation for {signal}')
    return matches[0].replace('[j]','')


def check(rtl, folder, yosys):
    text=rtl.read_text()
    local=text[text.index('mem_valid_d[j] <='):].split('endgenerate',1)[0]
    local='\n'+local
    terms=[extract(local,s,a) for s,a in [('mem_valid_d','<='),('dead_cycle','<='),('mem_ready','=')]]
    module=f"""
module handshake(input mem_valid_d,dead_cycle,quanta_halt,output next_valid_d,next_dead,mem_ready);
wire ext_addr=0,mem_valid=1;
assign next_valid_d={terms[0]};
assign next_dead={terms[1]};
assign mem_ready={terms[2]};
endmodule
"""
    rows=[]
    folder.mkdir(parents=True,exist_ok=True)
    for q in [255,256,257]:
        design=module+f"""
module m(input dead,input [{q-1}:0] halts, output ok,wrong_escape);
wire [{q}:0] d,v,r;
assign d[0]=dead; assign v[0]=1;
genvar i;
generate for(i=0;i<{q};i=i+1) begin
handshake stage(v[i],d[i],halts[i],v[i+1],d[i+1],r[i]);
end endgenerate
assign r[{q}]=v[{q}] && !d[{q}];
assign ok=(&v) && (d[{q}] == (dead ^ 1'b{q%2})) && (r[{q}] == (r[0] ^ 1'b{q%2}));
assign wrong_escape=r[0] || r[{q}];
endmodule
"""
        path=folder/f'q{q}.v'
        path.write_text(design)
        cmd=f'read_verilog {path.name}; prep -flatten -top m; check -assert; sat -verify -prove ok 1'
        if q%2==0: cmd+='; sat -falsify -prove wrong_escape 1 -show dead'
        out=subprocess.run([yosys.resolve(),'-p',cmd],cwd=folder,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        (folder/f'q{q}.log').write_bytes(out.stdout)
        assert out.returncode==0 and b'no model found: SUCCESS' in out.stdout
        if q%2==0: assert b'model found: FAIL' in out.stdout
        rows.append(dict(q=q,release_recurrence='PASS',both_phases_and_arbitrary_halt=True,
                         dead_first_release=('handshake on second release' if q%2 else 'closed non-accepting loop')))
    (folder/'summary.json').write_text(json.dumps(dict(rtl_sha256=sha256(rtl.read_bytes()).hexdigest(),
        assumptions='Persistent valid local RAM request, valid_d initially set, reset inactive, one core edge per release',
        whole_core_progress='UNKNOWN',trials=rows),indent=2)+'\n')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for n in ['rtl','output','yosys']:p.add_argument(n,type=Path)
    a=p.parse_args();check(a.rtl,a.output,a.yosys)
