"""Replay a bench pin sequence on the stock APB simulator, checking actual DATA and OE monitors."""
import argparse
import csv
import json
from pathlib import Path
import re
import subprocess

def fixture(path):
    if path.suffix == '.csv':
        outputs=[16,17,18,19,23,24,26,27]
        def scatter(word):
            return sum((word>>i & 1)<<p for i,p in enumerate(outputs))
        with path.open(newline='') as stream:
            rows=list(csv.DictReader(stream))
        return ([sum(int(row[n])<<p for p,n in enumerate(['COUNT','CAPTURE','RESET'],1)) for row in rows],
                [scatter(int(row['DATA'])) for row in rows],scatter(255))
    v=json.loads(path.read_text())
    return v['input'],v['expected_data'],v['oe']

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for a in ('image','vectors','simulator','out'): p.add_argument(a,type=Path)
    p.add_argument('--divider',type=int,default=1250)
    p.add_argument('--quantum-hz', type=int, default=20_000)
    p.add_argument('--hold-quanta', type=int, default=4, help='Quantum periods per stimulus level')
    a=p.parse_args()
    if min(a.divider, a.quantum_hz, a.hold_quanta) < 1:
        p.error('divider, quantum frequency and hold duration must be positive')
    inputs,expected,oe=fixture(a.vectors)
    if not inputs or len(inputs) != len(expected):
        p.error(f'{a.vectors}: expected equal, nonzero counts; inputs={len(inputs)}, expected_data={len(expected)}')
    a.out.mkdir(parents=True,exist_ok=True)
    q=a.divider; start=4*q; dwell=a.hold_quanta*q
    edges=[]; previous=0
    for i,word in enumerate(inputs):
        for pin in range(32):
            if (word^previous)>>pin&1:edges.append(dict(cycle=start+dwell*i,pin=pin,value=word>>pin&1))
        previous=word
    commands=[dict(cmd='load',core=0,bin=str(a.image.resolve())),
              dict(cmd='clock',core=0,style='fixed',div_int=q,div_frac=0),
              dict(cmd='poke',name='sfr_config',value=0),
              *[dict(cmd='monitor',signal=n) for n in ('gpio_dir','gpio_out')],
              dict(cmd='inject',events=edges),dict(cmd='start',cores=[0]),
              dict(cmd='run',cycles=start+dwell*(len(inputs)+1))]
    config=a.out/'simulation.json'
    config.write_text(json.dumps(dict(fclk_mhz=q*a.quantum_hz/1_000_000,commands=commands),indent=2))
    log=a.out/'official.log'
    with log.open('w') as f, (a.out/'simulator.stderr').open('w') as diagnostics:
        subprocess.run([a.simulator.resolve(),config.resolve()],cwd=a.out,stdout=f,stderr=diagnostics,check=True,timeout=600)
    text=log.read_text()
    if not ('[selftest]' in text and '-> PASS' in text) or 'core0 trap' in text: raise ValueError(log)
    rows = [line for line in text.splitlines() if '[mon] cyc=' in line]
    pattern = re.compile(r'\[mon\] cyc=(\d+) \(\d+ ps\)\s+(gpio_out|gpio_dir): 0x[0-9a-fA-F]{8} -> 0x([0-9a-fA-F]{8})')
    observations = []
    for row in rows:
        match = pattern.fullmatch(row)
        if not match:
            raise ValueError(f'Incomplete simulator observation: {row}')
        observations.append(match.groups())
    observations = iter(observations)
    obs=next(observations,None);pins=dict(gpio_out=0,gpio_dir=0)
    for i,v in enumerate(expected):
        while obs and int(obs[0])<start+(i+1)*dwell:
            pins[obs[1]]=int(obs[2],16);obs=next(observations,None)
        data = pins['gpio_out'] & oe
        if (data, pins['gpio_dir']) != (v, oe):
            p.exit(1, f"{a.vectors}: observation {i + 1}/{len(expected)}: "
                      f"expected DATA/OE {v:#010x}/{oe:#010x}, "
                      f"observed {data:#010x}/{pins['gpio_dir']:#010x}\n")
    print(f'{len(expected)} settled DATA/OE observations matched, Q={q}, {a.quantum_hz / 1000:g} kHz target')
if __name__=='__main__':
    main()
