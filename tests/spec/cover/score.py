"""Apply the locked unit rubric to both binaries. Reference probes never enter spec."""
import argparse
import ctypes
import json
from pathlib import Path
import random
import subprocess

MASK=2**32-1
def signed(n):
    return n if n<2**31 else n-2**32

def trace_program(c,seed):
    # Test-only evaluation of the emitted cuts. The reference is separately
    # compiled native C and the reconnected RTL has its own SAT miter.
    lines=['def step(w,p):','    n={}']
    for k,n in sorted(c['nets'].items(),key=lambda row:int(row[0])):
        args=[f'n[{a}]' for a in n['inputs']]
        op=n['op']
        if op=='literal':expr=str(n['value'])
        elif op=='sample':expr='p'
        elif op=='previous':expr=f'w[{n["value"]}]'
        elif op=='select':expr=f'{args[1]} if {args[0]} else {args[2]}'
        else:
            a,b=args
            binary={'ltu':'<','ne':'!=','eq':'==','and':'&','or':'|','xor':'^','add':'+','sub':'-','mul':'*'}
            if op in binary:expr=f'{a} {binary[op]} {b}'
            elif op in ('shl','shr','sar'):expr=f'{("signed("+a+")") if op=="sar" else a} {("<<" if op=="shl" else ">>")} ({b}&31)'
            elif op=='lts':expr=f'signed({a})<signed({b})'
            elif op in ('both','either'):expr=f'bool({a}) {("and" if op=="both" else "or")} bool({b})'
            else:raise ValueError(op)
        lines.append(f'    n[{int(k)}]=(({expr})&{n["variable_mask"]})|{n["fixed_ones"]}')
    for s in c['storage']:lines.append(f'    w[{s["word"]}]=n[{s["d"]}]')
    lines.append('    return n')
    env={'signed':signed};exec('\n'.join(lines),env)
    w=seed[:]
    return lambda p:(env['step'](w,p),w[16])

def evaluate(folder,case,source):
    r=json.loads((folder/'analysis/report.json').read_text())
    g=r['functions'];c=g.get('circuits') or g['evidence'].get('retired_read_circuits')
    rows=[dict(**p,direct=[],reconstructed=[],width_correct=False,assigned={}) for p in case['probes']]
    if not c:return {'units':rows,'observed_pads':None,'retired_only':False}
    libfile=(folder/'scoring-oracle.so').resolve()
    subprocess.run(['cc','-O2','-DHOST',f'-DAPP={case["id"]}','-fPIC','-shared',source,'-o',libfile],check=True)
    lib=ctypes.CDLL(str(libfile));lib.reference_step.argtypes=[ctypes.c_uint32];lib.reference_step.restype=ctypes.c_uint32
    probes=(ctypes.c_uint32*len(rows)).in_dll(lib,'probes')
    fn=trace_program(c,g['evidence']['word_transfer']['initial'])
    typed={int(k):[(v['op'],(v['variable_mask']|v['fixed_ones']).bit_length())] for k,v in c['nets'].items()}
    owners={}
    for reg in c['storage']:
        if reg['role']!='internal':continue
        k=reg['d'];width=reg['variable_mask'].bit_count()
        if reg['write_when']:typed[k].append(('enabled_register',width))
        if reg['feedback']:typed[k].append(({'serial_shift_left':'serial_shift:left'}.get(reg['feedback'],reg['feedback']),width))
        if reg['reload']:typed[k].append(('reload_countdown',width))
    for k,v in c['sample_edges'].items():typed[int(k)].append((v[1],1))
    for t in c.get('groups',[]):
        kind=t['kind']
        if kind=='serial_shift':kind+=':'+t['parameters']['direction']
        typed[t['root']].append((kind,t['width_bits']))
    for cfg in r['allocation']['configurations']:
        for a in cfg['assignments']:
            k=a.get('root')
            if k is None:continue
            dest='PIO' if 'sm' in a else 'MCU peripheral' if 'peripheral' in a or 'timer' in a else 'fixed IC'
            owners.setdefault(k,set()).add(dest)
            if 'counter_root' in a:owners.setdefault(a['counter_root'],set()).add(dest)
    candidates=[set(typed) for _ in rows];values=[set() for _ in rows]
    rng=random.Random(0xcca5)
    inputs=[0]*16+[1]*320+[2]*320+[3]*320+list(range(1024))+[rng.randrange(4096) for _ in range(4096)]
    pad_ok=True
    for p in inputs:
        gold=lib.reference_step(p);vals,observed=fn(p);pad_ok &= observed==gold
        for j,v in enumerate(probes):
            candidates[j]={k for k in candidates[j] if vals[k]==v}
            values[j].add(v)
    for j,row in enumerate(rows):
        good=sorted(candidates[j]) if len(values[j])>1 else []
        row['distinct_reference_values']=len(values[j])
        for k in good:
            attrs=[w for kind,w in typed[k] if kind==row['kind']]
            if attrs:
                row['direct'].append(k)
                row['width_correct']|=row['bits'] in attrs
                if k in owners:row['assigned'][k]=sorted(owners[k])
            elif c['nets'][str(k)]['kind']!='wire':
                row['reconstructed'].append(k)
    return {'units':rows,'observed_pads':pad_ok,'samples':len(inputs),'retired_only':'circuits' not in g}
if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('reports',type=Path);p.add_argument('--suite',type=Path,default=Path(__file__).parent/'independent')
    a=p.parse_args()
    rows={case['id']:evaluate(a.reports/str(case['id']),case,a.suite/'applications.c') for case in json.loads((a.suite/'expected.json').read_text())}
    (a.reports/'unit-scores.json').write_text(json.dumps(rows,indent=2)+'\n')
    for i,r in rows.items():
        print(i,len(r['units']),sum(bool(x['direct']) for x in r['units']),sum(bool(x['direct'] or x['reconstructed']) for x in r['units']),r['observed_pads'])
