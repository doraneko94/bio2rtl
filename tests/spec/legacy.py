"""Semantically change the executable, then run spec in a tool-free directory."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
cli = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
def test(name, listing):
    d = out / name
    d.mkdir(parents=True, exist_ok=True)
    (d / 'anonymous.dis').write_text(listing)
    subprocess.run([cli, 'spec', 'anonymous.dis', '-o', 'analysis'], cwd=d,
                   env={**os.environ, 'PATH':''}, check=True)
    r=json.loads((d/'analysis/report.json').read_text())
    assert not list((d/'analysis/semantic').rglob('*.sv'))
    return next(iter(r['functions']['features'].values())),r['allocation']
bus=(root/'examples/i2c_gpio_2bit/i2c-gpio-hw.dis').read_text()
for addr in [0x20,0x21,0x41,0x42,0x43]:
    changed,n=re.subn(r'08400793(\s+li\s+x15,)132',lambda m:f'{((2*addr)<<20)|0x793:08x}{m[1]}{2*addr}',bus)
    assert n==1
    f,a=test(f'bus-{addr:02x}',changed)
    assert f['kind']=='i2c_target' and f['evidence']['properties']['address_7bit']==addr
    assert f['evidence']['read_ack']==f['evidence']['write_ack']==[addr]
    ev=f['evidence']
    assert [ev['properties'][k] for k in ('direction_register','output_register','input_register')]==[0,1,2]
    assert [x['reset_read'] for x in ev['register_probes']]==[0,0,0,32]
    assert [(x['released_gpio'],x['read_low'],x['read_high']) for x in ev['external_input_trials']]==[(18,2,3),(19,1,3)]
    for c in a['direct_comparisons']:
        assert c['status']=='NO MATCH' and any(not x['equal'] and 'transaction' in x for x in c['compared'])
divider=(root/'examples/clock_divider_by4/clock_divider_by4.dis').read_text()
for n in ['clock_divider_by4','clock_divider_by4_75pct','serial_pattern_1101','set_after_3_rises']:
    f,_=test(n,(root/f'examples/{n}/{n}.dis').read_text())
    assert f['kind'] in ('divider','edge_sequence')
fall=re.sub(r'fe028ae3(\s+)beqz',r'fe029ae3\1bnez',divider)
fall=re.sub(r'00a4e463(\s+)bltu',r'00a4f463\1bgeu',fall)
f,a=test('falling',fall)
assert f['edge']=='falling' and any(c['devices']=={'SN74LV393A':1} and c['status']=='CONDITIONAL MATCH' for c in a['configurations'])

# Change a read-only payload in the actual linked program. No model fields
# or bus annotations accompany the input. The device comparison sees the byte.
changed,n=re.subn(r'02000513(\s+li\s+x10,)32\b',r'02b00513\g<1>43',bus)
assert n==1
f,a=test('payload',changed)
assert f['evidence']['register_probes'][3]['reset_read']==43
assert all(any(x.get('required')==43 and not x['equal'] for x in c['compared']) for c in a['direct_comparisons'])
