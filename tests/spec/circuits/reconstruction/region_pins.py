"""Prove numbered register/adder/gate boards using previously proved word boundaries.

Cut candidates name actual physical nets and independently emitted word-cut RTL.
All comparisons are against the original uncut transition modulo prior lemmas.
Each SAT job receives only the transitive fan-in of its obligation.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys
import time

sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'production'))
from packages import miter

TOK=re.compile(r'\b(?:r\d+|digit\d+|n_\w+)\b')


def break_region_connection(cfg):
    owners={w:i for i,g in enumerate(cfg["combinational_regions"]) for w in g["words"]}
    buses={}
    for word,signals in cfg["region_ports"].items():
        if int(word) not in owners:
            continue
        for bit,signal in enumerate(signals):
            if signal.startswith("expanded"):
                buses.setdefault(signal,[]).append((int(word),bit))
    for part in cfg["assignments"]:
        if part["part"]!="CD74HC283":
            continue
        root=part["root"]
        for pin in ("5","3","14","12","6","2","15","11"):
            net=part["pins"][pin]
            for word,bit in buses.get(net,[]):
                if owners[word] < owners[root]:
                    part["pins"][pin]="GND"
                    return dict(source_word=word,bit=bit,consumer_word=root,source_region=owners[word],
                                sink_region=owners[root],net=net,unit=part["unit"],pin=pin,replacement="GND")
    raise ValueError("No connected arithmetic input crossing a region")

def verify(folder,yosys,miswire=False,boundary_fault=False,alternative=False):
    r=json.loads((folder/'report.json').read_bytes())
    cfg=next(c for c in r['allocation']['configurations'] if c.get('region_ports') and c.get('combinational_regions') and bool(c.get('quality_alternative'))==alternative)
    graph=r['functions']['circuits']
    transfer=r['functions']['evidence']['word_transfer']
    source=r['implementation_models']['files']['sampled-circuits.sv']
    mapped={int(a):'r'+b for a,b in re.findall(r'// word-cut (\d+) n(\d+)',source)}
    regs={s['word']:s for s in graph['storage']}
    directory=folder/('region-boundary-fault' if boundary_fault else 'region-fault' if miswire else 'region-proof')
    if alternative:
        directory=directory.with_name(directory.name+"-factored")
    directory.mkdir(exist_ok=True)
    packages=cfg['assignments']
    aliases=cfg['shared_registers']
    changed=break_region_connection(cfg) if boundary_fault else None
    if miswire:
        p=next(p for p in packages if p['part']=='CD74HC283' and p['pins']['7'].startswith('expanded'))
        changed=dict(unit=p['unit'],pin='7',net=p['pins']['7'],replacement='GND')
        p['pins']['7']='GND'
    physical=miter(packages,False,608,aliases=aliases)
    wires={}
    for width,n,value in re.findall(r'^wire (\[\d+:0\] )?(n_\w+|digit\d+) = (.*);$',physical,re.M):
        assert n not in wires
        wires[n]=(width,value)
    for n,v in re.findall(r'^wire \[31:0\] n(\d+) = ([^;]+);',source,re.M):
        wires['r'+n]=('[31:0] ',re.sub(r'\bn(\d+)',r'r\1',v))
    def phy(n):
        if n=='GND': return "1'b0"
        if n=='3V3': return "1'b1"
        if n.startswith('GPIO'):return 'x['+n[4:]+']'
        return 'n_'+n
    def signal(bus):
        return '{'+','.join(phy(x) for x in reversed((bus+['GND']*32)[:32]))+'}'
    def loc(n):
        match=re.fullmatch(r'state(\d+)b(\d+)',n)
        assert match,n
        w,b=map(int,match.groups())
        return w,b
    # The reset/sample state relation: legal old words supply physical Q.
    # Check every D bit, every initial value and both output observations below.
    keep=(1<<608)-1
    fixed=0
    for i in regs:
        v=transfer['invariant'][i]
        var=v['possible']^v['ones']
        assert (transfer['initial'][i]&~var)==v['ones']
        keep &= ~((0xffffffff ^ var) << (i*32))
        fixed |= v['ones'] << (i*32)
    # Only this static publication circuit has been decoded for the partition proof.
    part_names=[p['part'] for p in packages]
    assert part_names.count('SN74LVC1G74')==1
    assert part_names.count('LTC6900')==part_names.count('MCP100T-300I/TT')==1
    assert graph['pad_enable'] is not None
    assert all(p['pins']['3']=='disable' for p in packages if p['part']=='SN74LVC1G74')
    state_d={}
    publish={}
    for p in packages:
        pins=p['pins']
        if p['part']=='SN74LV273A':
            for d,q in [(3,2),(4,5),(7,6),(8,9),(13,12),(14,15),(17,16),(18,19)]:
                q=pins[str(q)]
                if q=='NC':continue
                w,b=loc(q)
                assert not (transfer['initial'][w]>>b&1)
                wires[phy(q)]=('',f'old_and_input[{32*w+b}]')
                state_d[q]=phy(pins[str(d)])
        if p['part']=='SN74LVC574A':
            assert pins['1']=='disable'
            for i in range(8):
                q=pins[str(19-i)]
                if q!='NC':
                    b=int(q.removeprefix('GPIO'))
                    assert b not in publish
                    publish[b]=phy(pins[str(2+i)])
    assert sum(1<<b for b in publish)==graph['pad_enable']
    original_wires=wires.copy()
    aliases_mask=0
    alias_bits=[]
    for alias,owner in aliases.items():
        a,b=loc(alias)
        w,i=loc(owner)
        assert alias not in state_d and owner in state_d
        assert (transfer['initial'][a]>>b ^ transfer['initial'][w]>>i)&1==0
        aliases_mask |= 1 << (32*a+b)
        alias_bits.append(f"({{607'b0,legal[{32*w+i}]}} << {32*a+b})")
    old=f"(legal & 608'h{((1<<608)-1)^aliases_mask:x})"+''.join(' | '+b for b in alias_bits)
    fresh=set()
    results=[]
    def solve(label,conditions):
        start=time.monotonic()
        body=' && '.join('('+s+')' for s in conditions)
        pending=list(TOK.findall(body))
        seen=set()
        while pending:
            n=pending.pop()
            if n in seen:continue
            seen.add(n)
            pending.extend(TOK.findall(wires[n][1]))
        needed=sorted(n for n in seen if n in fresh)
        lines=['module top(input [607:0] s,input [31:0] x,'+''.join('input f'+n+',' for n in needed)+'output ok);',
               f"wire [607:0] legal=(s & 608'h{keep:x}) | 608'h{fixed:x}; wire [639:0] old_and_input={{x,({old})}};"]
        lines.extend(f'wire {wires[n][0]}{n};' for n in sorted(seen))
        lines.extend(f'assign {n}={wires[n][1]};' for n in sorted(seen))
        (directory/'m.v').write_text('\n'.join(lines+['assign ok='+body+'; endmodule']))
        proc=subprocess.run([yosys,'-p','read_verilog m.v; prep -top top; check -assert; sat -timeout 40 -dump_vcd failed.vcd -prove ok 1'],cwd=directory,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        (directory/(label+'.log')).write_bytes(proc.stdout)
        result='PASS' if proc.returncode==0 and b'no model found: SUCCESS' in proc.stdout else 'UNPROVED'
        if proc.returncode==0 and b'model found: FAIL' in proc.stdout:
            result='COUNTEREXAMPLE'
        results.append(dict(obligation=label,status=result,cone_nodes=len(seen),free_boundary_bits=len(needed),wall_seconds=round(time.monotonic()-start,3)))
        return result=='PASS'
    seen_refs=set()
    status='PASS'
    for region in cfg['combinational_regions']:
        proof=[]
        for i in region['words']:
            bus=cfg['region_ports'].get(str(i))
            target=mapped.get(i)
            if bus is None or target is None or target in seen_refs or not any(x.startswith('expanded') for x in bus):
                continue
            seen_refs.add(target)
            proof.append((target,bus))
        if not proof:continue
        label='region-'+str(region['last_word'])
        terms=[f'{n} == {signal(b)}' for n,b in proof]
        if not solve(label,terms):
            # Shared physical fanout may preserve correlations which disappear
            # when all boundary bits become free. Restore actual numbered cones.
            for wire in fresh:
                wires[wire]=original_wires[wire]
            fresh.clear()
            if not solve(label+'-connected',terms):
                status=results[-1]['status']
                break
        for n,bus in proof:
            for x in bus:
                wire=phy(x)
                if x.startswith('expanded'):
                    fresh.add(wire)
                    wires[wire]=('', 'f'+wire)
            wires[n]=('[31:0] ',signal(bus))
    if status=='PASS':
        checks=[]
        for w,s in regs.items():
            src=mapped[s['d']]
            for bit in range(32):
                q=f'state{w}b{bit}'
                actual=aliases.get(q,q)
                if actual in state_d:
                    d=state_d[actual]
                    ow,ob=loc(actual)
                    assert (transfer['initial'][ow]>>ob ^ s['initial']>>bit)&1==0
                    # The same physical D must satisfy the reference bit of every owner and alias.
                else:
                    assert not s['variable_mask']>>bit&1
                    d=str(s['initial']>>bit&1)
                checks.append(f'{src}[{bit}] == {d}')
            if s['role']=='pad_data':
                for bit,v in publish.items():
                    checks.append(f'{v} == old_and_input[{32*w+bit}]')
        if not solve('registers-and-publication',checks):status=results[-1]['status']
    result=dict(status=status,scope='Initialized simultaneous state bank and settled published pins on a reset sample followed by active sample edges',obligations=results,report_sha256=sha256((folder/'report.json').read_bytes()).hexdigest())
    if changed:
        result['changed_connection']=changed
    (directory/'summary.json').write_text(json.dumps(result,indent=2)+'\n')
    return status


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('report',type=Path)
    p.add_argument('yosys',type=Path)
    p.add_argument("--alternative",action="store_true")
    fault=p.add_mutually_exclusive_group()
    fault.add_argument('--miswire',action='store_true')
    fault.add_argument('--boundary-miswire',action='store_true')
    a=p.parse_args()
    result=verify(a.report,a.yosys.resolve(),a.miswire,a.boundary_miswire,a.alternative)
    print(result)
    sys.exit(result != ('COUNTEREXAMPLE' if a.miswire or a.boundary_miswire else 'PASS'))
