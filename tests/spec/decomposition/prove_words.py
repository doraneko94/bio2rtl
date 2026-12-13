"""Prove equality of two independently generated word reports on arbitrary register/pad inputs."""
import argparse
import json
from pathlib import Path
import subprocess

def module(path,name):
    graph=json.loads(path.read_text())['functions']['evidence']['word_transfer']
    lines=[f"module {name}(input [639:0] state,output [607:0] result);"]
    signs={'add':'+','sub':'-','xor':'^','and':'&','or':'|','ltu':'<','eq':'==','ne':'!=','both':'&&','either':'||'}
    def expr(n):
        a=n['args']
        if n['op']=='Register': return f'state[{32*a}+:32]'
        if n['op']=='Constant': return f"32'd{a}"
        if n['op']=='Select':return f'n{a[0]} ? n{a[1]} : n{a[2]}'
        op,x,y=a
        if op=='lts':return f'$signed(n{x}) < $signed(n{y})'
        if op in ('shr','shl','sar'):
            left=f'$signed(n{x})' if op=='sar' else f'n{x}'
            return left+{'shr':' >> ','shl':' << ','sar':' >>> '}[op]+f'n{y}[4:0]'
        return f'n{x} {signs[op]} n{y}'
    for i,n in enumerate(graph['nodes']):
        lines.append(f'wire [31:0] n{i} = {expr(n)};')
    for i,v in enumerate(graph['next_word_indices']):
        lines.append(f'assign result[{32*i}+:32] = n{v};')
    return '\n'.join(lines+['endmodule'])

def main():
    p=argparse.ArgumentParser()
    p.add_argument('yosys',type=Path);p.add_argument('old',type=Path);p.add_argument('new',type=Path);p.add_argument('out',type=Path)
    a=p.parse_args();a.out.mkdir(parents=True,exist_ok=True)
    failed=[]
    for case in ['previous-final/fan','previous-final/index','previous-final/alarm','scale/filter/4096','practical/encoder','practical/spi_rx','practical/encoder_pwm']:
        before=case.replace('previous-final/','holdout/')
        v=module(a.old/before/'analysis/report.json','a')+'\n'+module(a.new/case/'analysis/report.json','b')
        v+='\nmodule m(input [639:0] s,output ok);wire [607:0] x,y;a a1(s,x); b b1(s,y);assign ok=x==y;endmodule\n'
        work=a.out/case; work.mkdir(parents=True,exist_ok=True)
        (work/'check.v').write_text(v)
        with (work/'proof.log').open('w') as f:
            result=subprocess.run([a.yosys.resolve(),'-p','read_verilog check.v; prep -flatten -top m; techmap; opt -full; sat -timeout 120 -verify -prove ok 1'],cwd=work,stdout=f,stderr=subprocess.STDOUT)
        if result.returncode:
            failed.append(case)
            print(case,"did not prove equality; see proof.log",flush=True)
            continue
        print(case,"PASS (19 whole next words, arbitrary previous words and input)",flush=True)
    if failed: raise SystemExit('Unproved: '+', '.join(failed))
if __name__=='__main__':main()
