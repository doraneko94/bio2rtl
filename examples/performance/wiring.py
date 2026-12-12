"""Render or audit DIP wiring using the numbered configuration emitted by bio2rtl spec."""
import argparse
import json
from collections import Counter
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]
# Top-view DIP power pins and outputs, independently transcribed from the manufacturer
# sheets linked beside each installed package. All other pins on these packages are inputs.
PINOUT = {
    'SN74HC393N': (14,7,{3,4,5,6,8,9,10,11}),
    'SN74HC273N': (20,10,{2,5,6,9,12,15,16,19}),
    'SN74HC04N': (14,7,{2,4,6,8,10,12}),
    'SN74HC175N': (16,8,{2,3,6,7,10,11,14,15}),
    'CD74HC283E': (16,8,{1,4,9,10,13}),
    'SN74HC157N': (16,8,{4,7,9,12}),
    'SN74HC595N': (16,8,{1,2,3,4,5,6,7,9,15}),
    'SN74HC165N': (16,8,{7,9}),
}

def configuration(report):
    choices=[c for c in report['allocation']['configurations']
             if 'transfer' in c or c.get('implementation')=='Edge-clocked counter with parallel capture']
    if len(choices)!=1: raise ValueError(f'Expected one connected design, found {len(choices)}')
    return choices[0]

def package_table(cfg, catalog):
    lines=[]; drivers=Counter(); loads=set()
    for i, part in enumerate(cfg['assignments'],1):
        standard=part['device']
        profile=catalog[standard]
        alt=profile.get('assembly_equivalent',profile)
        lines += [f"### U{i} {alt['part']}",'',f"標準選定 {standard}。{part['function']}。[データシート]({alt['source']})",'',
                  '| DIP端子 | 信号 | DIP端子 | 信号 |','|---:|---|---:|---|']
        pins={int(k):v for k,v in part['pins'].items()}
        supply,ground,outputs=PINOUT[standard]
        if set(pins)!=set(range(1,supply+1)) or pins[supply]!='3V3' or pins[ground]!='GND':
            raise ValueError(f'U{i} power or missing pin')
        for p,net in pins.items():
            if p in outputs:
                if net in ('GND','3V3'): raise ValueError(f'U{i}.{p} output drives {net}')
                if net!='NC': drivers[net]+=1
            elif net=='NC': raise ValueError(f'U{i}.{p} floating input')
            elif net not in ('GND','3V3'): loads.add(net)
        for p in range(1,supply//2+1):
            q=supply+1-p
            lines.append(f'| {p} | {pins[p]} | {q} | {pins[q]} |')
        lines.append('')
    if any(n!=1 for n in drivers.values()) or any(n not in drivers for n in loads if not n.startswith('GPIO')):
        raise ValueError('Unconnected or multiply driven net')
    return lines

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('report',type=Path);parser.add_argument('markdown',type=Path)
    parser.add_argument('--check',action='store_true')
    a=parser.parse_args()
    cfg=configuration(json.loads(a.report.read_bytes()))
    cat={v['part']:v for v in json.loads((ROOT/'technology/deployment/devices.json').read_bytes())}
    table='\n'.join(package_table(cfg,cat)).rstrip()
    if a.check:
        text=a.markdown.read_text()
        # Check every installed package, including NCs, rail pins and all numbered nets.
        groups=re.findall(r'^### U\d+ .*?(?=^###? |\Z)',text,re.M|re.S)
        if '\n\n'.join(g.rstrip() for g in groups)!=table:raise ValueError(f'Stale wiring table: {a.markdown}')
        print(f'{len(groups)} packages matched {a.markdown}')
    else:
        a.markdown.write_text('# Numbered DIP connections\n\n'+table+'\n')

if __name__=='__main__':main()
