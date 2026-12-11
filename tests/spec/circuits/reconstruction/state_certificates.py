"""Independent SAT checks on the original word transfer and restored physical lanes."""
from argparse import ArgumentParser
import json
from pathlib import Path
import subprocess
import sys

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'decomposition'))
from prove_words import module


def verify(folder, yosys):
    path=folder/'report.json'
    r=json.loads(path.read_bytes())['functions']
    c=r.get('circuits') or r['evidence'].get('retired_read_circuits')
    if not c:
        return
    t=r['evidence']['word_transfer']
    claims={}
    for g in c['groups']:
        p=g['parameters']
        if 'initialized_state_ceiling' in p:
            claims[p['state_word']]=p['initialized_state_ceiling']
    if claims:
        # The current source word model certifies the seed and preserves its
        # known bits separately. Bind these assumptions on original Q only.
        mask=fixed=0
        for i,v in enumerate(t['invariant']):
            mask|=(~(v['possible']^v['ones'])&0xffffffff)<<(32*i)
            fixed|=v['ones']<<(32*i)
        terms=[]
        for w,hi in claims.items():
            assert t['initial'][w]<=hi
            terms.append(f"(s[{32*w}+:32]>32'd{hi} || q[{32*w}+:32]<=32'd{hi})")
        code=module(path,'original')+f"\nmodule m(input [639:0] s,output ok); wire [607:0] q; original step(s,q); assign ok=(s & 640'h{mask:x}) != 640'h{fixed:x} || ("+' && '.join(terms)+'); endmodule'
        (folder/'state-ranges.v').write_text(code)
        run(folder,'state-ranges',yosys,'read_verilog state-ranges.v; prep -top m -flatten; check -assert; sat -timeout 60 -verify -prove ok 1',False)
        print(folder.name,claims)
    for g in c['groups']:
        if g['parameters'].get('cell')=='rounded_shift_accumulate':
            # Moving the bias past the right shift changes the initialized D.
            p=g['parameters'];b=p['bindings']
            base=module(path,'original')
            # Adjust the actual bound add/shift cone, keeping every other node.
            root=g['root']; n=c['nets'][str(root)]; assert n['op']=='shr'
            x,k=n['inputs']; add=c['nets'][str(x)]
            assert add['op']=='add' and b['bias'] in add['inputs']
            data=next(a for a in add['inputs'] if a!=b['bias'])
            line=next(v for v in base.splitlines() if v.startswith(f'wire [31:0] n{root} '))
            before=base.replace('module original','module broken').replace(line,f'wire [31:0] n{root} = (n{data} >> (n{k} & 31)) + n{b["bias"]};')
            w=p['state_word']
            text=base+'\n'+before+f"\nmodule m(input [639:0] s,output ok); wire [607:0] a,b; original u(s,a); broken v(s,b); assign ok=a[{32*w}+:32]==b[{32*w}+:32]; endmodule"
            (folder/'rounding-order.v').write_text(text)
            run(folder,'rounding-order',yosys,'read_verilog rounding-order.v; prep -top m -flatten; sat -falsify -prove ok 1 -show s',True)
    restored=folder/'package-proof-integrated-restored.sv'
    if restored.is_file():
        src=restored.read_text()
        cfg=next(v for v in json.loads(path.read_bytes())['allocation']['configurations'] if v.get('state_restoration'))
        k=cfg['state_restoration']['offset']
        lhs=f" + 32'd{k}) ^ ref_state"
        assert src.count(lhs)==1
        (folder/'wrong-offset.sv').write_text(src.replace(lhs,f" + 32'd{(k+1)%(1<<32)}) ^ ref_state"))
        run(folder,'wrong-offset',yosys,'read_verilog -sv package-reference.sv wrong-offset.sv; prep -top m -flatten; sat -seq 3 -falsify -set-at 1 rst 1 -prove ok 1',True)


def run(folder,stem,yosys,script,negative):
    p=subprocess.run([yosys,'-p',script],cwd=folder,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    (folder/(stem+'.log')).write_bytes(p.stdout)
    assert p.returncode==0 and (b'model found: FAIL' if negative else b'no model found: SUCCESS') in p.stdout,p.stdout[-1200:]


if __name__=='__main__':
    p=ArgumentParser(description=__doc__)
    p.add_argument('yosys',type=Path)
    p.add_argument('folders',nargs='+',type=Path)
    a=p.parse_args()
    for folder in a.folders: verify(folder,a.yosys.resolve())
