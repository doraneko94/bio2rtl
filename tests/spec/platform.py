"""Execute placed pioasm words with a PWM pad. Independent ideal digital models."""
import hashlib
import json
from pathlib import Path

FULL = (1 << 32) - 1
STROBE = 'PWM sample strobe and full-speed PIO'
MIXED = 'PWM strobe, PIO and external logic'

def report(name):
    return json.loads((Path(name) / 'report.json').read_text())

def config(name, strategy, predicate=lambda c: True):
    return next(c for c in report(name)['allocation']['configurations']
                if c.get('implementation') == strategy and
                c['devices'].get('RP2040') == 1 and predicate(c))

class Model:
    def __init__(self, name, c):
        self.blocks = [{} for b in c['blocks']]
        self.sms = []
        driven = {0}
        for a in c['assignments']:
            filename = 'pio-' + hashlib.sha256(a['program'].encode()).hexdigest() + '.pio.json'
            p = json.loads((Path(name)/filename).read_text())['programs'][0]
            offset = a['program_offset']
            mem = self.blocks[a['block']]
            for i, ins in enumerate(p['instructions']):
                w = int(ins['hex'], 16)
                if w >> 13 == 0:
                    w = (w & ~31) | ((w & 31) + offset)
                assert mem.setdefault(i + offset, w) == w and i + offset < 32
            assert len(p['instructions']) == a['words']
            pins = set(a['outputs_bio_to_gpio'].values())
            assert driven.isdisjoint(pins)
            driven |= pins
            assert a['entry_label'] in ('low', 'start')
            self.sms.append(dict(a=a, mem=mem, pc=offset, wrap=p['wrap']+offset,
                                 target=p['wrapTarget']+offset, x=a['initialize']['X'],
                                 y=a['initialize']['Y'], isr=a['initialize']['ISR'],
                                 osr=a['initialize']['OSR'], output=0))
        for b,mem in zip(c['blocks'],self.blocks):
            assert b['words'] == len(mem)
        assert all(m['a']['input_gpio'] not in driven for m in self.sms)

    def cycle(self, strobe, inputs):
        for m in self.sms:
            w = m['mem'][m['pc']]
            op, a, b = w >> 13, (w >> 5) & 7, w & 31
            pc = m['target'] if m['pc'] == m['wrap'] else m['pc'] + 1
            assert (w >> 8) & 31 == 0
            if op == 1:  # WAIT absolute GPIO 0
                assert w & 127 == 0
                if bool(w & 128) != bool(strobe):
                    continue
            elif op == 0:
                assert a in (0, 2, 4, 6)
                if a == 0 or (a==6 and inputs.get(m['a']['input_gpio'], 0)) or (
                        a==2 and m['x']) or (a==4 and m['y']):
                    pc = b
                if a in (2,4):
                    reg = 'x' if a==2 else 'y'
                    m[reg]=(m[reg]-1)&FULL
            elif op == 5:
                src = b & 7
                value = 0 if src==3 else m[{1:'x', 2:'y', 6:'isr', 7:'osr'}[src]]
                assert (b>>3) in (0,1)
                if b>>3 == 1:
                    value ^= FULL
                m[{0:'output', 1:'x', 2:'y', 6:'isr'}[a]] = value
            else:
                raise AssertionError(hex(w))
            m['pc'] = pc

    def bus(self):
        return {int(pin): (m['output'] >> (rp-m['a']['out_base'])) & 1
                for m in self.sms for pin,rp in m['a']['outputs_bio_to_gpio'].items()}

def replay(n, c, window=False):
    g = report(n)['functions']['features']
    m = Model(n,c)
    old = {i:0 for i in g}
    state=old.copy()
    ext=c.get('external_function')
    inputs = {s['a']['input_gpio']:next((g[i]['input'] for i in s['a']['functions']
                                         if g[i]['input'] is not None),None) for s in m.sms}
    if ext:
        # Read the serialized external netlist. Associate the FF output with
        # its physical counter channel and verify its D, polarity and bit wiring.
        wires=c['external_wiring']
        sampler=next(a for a in wires if a.get('role')=='input sample')
        channel=next(a for a in wires if 'channel' in a)
        assert channel['CLK']==sampler['unit']+'.Q' and sampler['CLK']=='GP0 PWM0A'
        wire_pin=int(sampler['D'].removeprefix('GPIO'))
        ext_outputs={}
        for a in wires:
            if a.get('role')=='publish preceding sample':
                assert a['CLK']=='GP0 PWM0A'
                prefix=channel['unit']+'.channel'+str(channel['channel'])+'.Q['
                assert a['D'].startswith(prefix)
                ext_outputs[a['Q_to_gpio']]=int(a['D'][len(prefix):-1])
        sample=count=0
    seed=0x315ff
    for tick in range(512):
        seed=(1664525*seed+1013904223)&FULL
        data=(seed>>17) if tick>15 else tick
        levels={rp:(data>>pin)&1 for rp,pin in inputs.items() if pin is not None}
        expected={int(pin):(state[i]>>bit)&1 for i,f in g.items() for pin,bit in f['outputs'].items()}
        if ext:
            external={pin:(count>>bit)&1 for pin,bit in ext_outputs.items()}
            v=(data>>wire_pin)&1
            count=(count+(sample and not v)) & 15
            sample=v
        for phase in range(32):
            m.cycle(phase>=16,levels)
            if phase>=18:
                observed=m.bus()
                if ext: observed.update(external)
                assert observed==expected,(n,tick,phase,observed,expected)
        for i,f in g.items():
            if f['kind']=='periodic': state[i]^=1
            if f['kind']=='counter':
                v=(data>>f['input'])&1
                state[i]=(state[i]+((old[i],v)==((0,1) if f['edge']=='rising' else (1,0))))%(1<<f['width'])
                old[i]=v
        if window:
            ti,ci,li=[next(i for i,f in g.items() if f['kind']==k) for k in ('timer','counter','data_hold')]
            state[ti]=(state[ti]+1)%g[ti]['evidence']['period_ticks']
            if not state[ti]:
                state[li]=state[ci]
                state[ci]=0
    print(n,c['implementation'],c['blocks'],'512 sampled transactions passed')

for n in ('parallel','alternate','packed','rising','mixed','three','four','window','window_falling'):
    c=config(n,STROBE)
    assert c['status']=='CONDITIONAL MATCH' and not c['unassigned']
    if n in ('mixed','four'):
        assert sum(b['sms']>0 for b in c['blocks'])>=2
    replay(n,c,n.startswith('window'))

c=config('parallel',MIXED,lambda c:'SN74LV393A' in c['devices'])
assert c['status']=='CONDITIONAL MATCH'
replay('parallel',c)

for part in ('STM32G031K8','AVR32DA28'):
    c=next(c for c in report('aligned_pwm')['allocation']['configurations'] if part in c['devices'])
    assert c['status']=='CONDITIONAL MATCH' and len(c['assignments'])==2
    assert len({a['timer'] for a in c['assignments']})==1
    for a in c['assignments']:
        f=report('aligned_pwm')['functions']['features'][a['function']]
        top=next(v for k,v in a['settings'].items() if k in ('ARR','PER'))
        compare=next(v for k,v in a['settings'].items() if k not in ('ARR','PER'))
        k=c['timer_ticks_per_sample']; phase=a['counter_at_first_published_sample']
        wave=f['evidence']['sampled_output_after_each_tick']
        for t in range(3*(top+1)):
            want=wave[(t//k-1)%len(wave)]
            assert (phase<compare)==want
            phase=(phase+1)%(top+1)
    print(part,'two hardware compare channels and initialized waveform passed')

for width in (32,64):
    data=report('word'+str(width))
    if width==64:
        # Eight dual counters plus the clock, input sampler and publication
        # exceed the practical whole-assembly limit. The archived test replays that board.
        assert all(p['packages']<10 for p in data['semiconductor_selection']['specialist_ics'])
        assert not any(c['devices'].get('SN74LV393A')==8 and c['status']=='CONDITIONAL MATCH'
                       for c in data['allocation']['configurations'])
        assert any(f['width']==64 for f in data['functions']['features'].values())
        assert any(m['part']=='RP2040' and m['status']=='CONDITIONAL'
                   for m in data['semiconductor_selection']['microcontrollers'])
        print(width,'retained width and CPU alternative checked')
        continue
    c=next(c for c in data['allocation']['configurations']
           if c['devices'].get('SN74LV393A')==width//8 and c['status']=='CONDITIONAL MATCH')
    rows=[a for a in c['assignments'] if 'channel' in a]
    assert len(rows)==width//4
    for a,b in zip(rows,rows[1:]):
        assert b['CLK']==a['unit']+'.channel'+str(a['channel'])+'.Q[3]'
    publish=next(a for a in c['assignments'] if 'Q_to_gpio' in a)
    assert publish['D']==rows[-1]['unit']+'.channel'+str(rows[-1]['channel'])+'.Q[3]'
    print(width,'carry cascade, most significant output and preceding-sample register checked')

c=next(c for c in report('aligned_different_pwm')['allocation']['configurations']
       if c.get('implementation')=='Separate hardware timer counters')
assert {a['timer'] for a in c['assignments']}=={'TIM1','TIM3'}
assert {a['period_samples'] for a in c['assignments']}=={8,16}
assert c['status']=='PARTIAL MATCH' and not c['unassigned']
print("Independent periods use separate counters; cross-timer launch remains unverified")

# Cover all retained four-bit counter/result values and all eight window phases.
# Initialize history by an actual sample, then inject an arbitrary related
# synchronous state at WAIT. The 32-bit PIO working word projects to four bits.
for n in ('window','window_falling'):
    c=config(n,STROBE)
    model=Model(n,c)
    m=model.sms[0]
    pin=m['a']['input_gpio']
    roots=[]
    for history in (0,1):
        for t in range(32):
            model.cycle(t>=16,{pin:history})
        roots.append(m['pc'])
    edge=(0,1) if n=='window' else (1,0)
    cases=0
    for history in (0,1):
        for level in (0,1):
            for left in range(8):
                for old in range(16):
                    for last in range(16):
                        m.update(pc=roots[history],x=(~old)&FULL,y=left,isr=last,output=0)
                        for t in range(32):
                            model.cycle(t>=16,{pin:level})
                        total=(old+((history,level)==edge))&15
                        assert m['pc']==roots[level] and m['output']&15==last
                        assert m['isr']&15==(total if left==0 else last)
                        assert (~m['x'])&15==(0 if left==0 else total)
                        assert m['y']==(left-1)%8
                        cases+=1
    print(n,cases,"arbitrary four-bit capture, clear, hold and history transitions passed")

r = report('independent_phases')
phase_words = [set(f['evidence']['phase_state']) for f in r['functions']['features'].values()]
assert len(phase_words) == 2 and phase_words[0].isdisjoint(phase_words[1])
separate = next(c for c in r['allocation']['configurations']
                if c.get('implementation') == 'Separate hardware timer counters')
assert len({a['timer'] for a in separate['assignments']}) == 2
assert separate['status'] == 'PARTIAL MATCH'
assert {a['period_samples'] for a in separate['assignments']} == {8,16}
print('Two independent phase words occupy two distinct physical timers')
r = report('trigger_pulse')
assert not r['functions']['residual']
f, = r['functions']['features'].values()
assert f['kind']=='count_triggered_pulse' and f['evidence']['threshold']==3 and f['edge']=='falling'
assert all(c['status'] in ('UNSUPPORTED','PARTIAL MATCH','NO MATCH')
           for c in r['allocation']['configurations'] if c.get('implementation')!=STROBE)
def verify_terminal(name, threshold):
    pulse=config(name,STROBE)
    assert pulse['status']=='CONDITIONAL MATCH' and not pulse['unassigned']
    m=Model(name,pulse)
    a,=pulse['assignments']
    pad,=map(int,a['outputs_bio_to_gpio'])
    old=count=staged=0
    for tick in range(4096):
        level=((tick*929 >> 3)^(tick//13))&1
        for t in range(32):
            m.cycle(t>=16,{a['input_gpio']:level})
            if t>=20: assert m.bus()=={pad:staged}
        count+=old and not level
        staged=int(count==threshold)
        if staged: count=0
        old=level
    print(name, threshold, 'falling-edge terminal and 4096 pulse publications passed')

verify_terminal('trigger_pulse',3)
if __name__=='__main__':
    import sys
    if len(sys.argv)>1:
        verify_terminal(sys.argv[1],5)

r = report('timer_and_pwm')
assert sorted(f['kind'] for f in r['functions']['features'].values()) == ['periodic','pwm']
for part in ('STM32G031K8', 'AVR32DA28'):
    c = next(c for c in r['allocation']['configurations'] if c['devices'] == {part:1})
    assert c['status'] == 'CONDITIONAL MATCH' and not c['unassigned']
    assert len({a['timer'] for a in c['assignments']}) == 1
    for a in c['assignments']:
        start = a['counter_at_first_published_sample']
        high = a['high_samples']
        for tick in range(64):
            phase = (1 + tick) % 16
            expected = phase >= 8 if a['BIO_output'] == 8 else 8 <= phase < 12
            assert ((start + tick) % 16 < high) == expected
    print(part, 'period generator and PWM share one correctly phased physical timer')

n = 'nine_workers'
c = next(row for row in report(n)['allocation']['configurations']
         if row.get('implementation') == STROBE and row['devices'] == {'RP2350A':1})
assert c['status'] == 'CONDITIONAL MATCH' and not c['unassigned']
assert c['blocks'] == [{'sms':4,'words':15}, {'sms':4,'words':15}, {'sms':1,'words':5}]
assert config(n,STROBE)['status'] == 'PARTIAL MATCH'
replay(n,c)
print('Eight independently sampled bits and a toggle use all three RP2350A PIO blocks')

# Compare independent ideal PWM counters and the assembled PIO words to nine
# functions over startup and continuous strobes. Use the emitted phase offsets.
c=config('nine_workers','Synchronous PWM output and PWM-strobed PIO')
wave=c['periodic_output']
for directory, setup in [('nine_workers', c),
        ('independent_phases',config('independent_phases','Synchronized hardware PWM slices'))]:
    source=(Path(directory)/setup['pico_sdk_startup_c']).read_text()
    # An ordinary PWM_EN assignment disables previously enabled, unrelated slices.
    assert 'hw_set_bits(&pwm_hw->en,' in source and 'pwm_set_mask_enabled' not in source
assert c['status']=='CONDITIONAL MATCH' and not c['unassigned']
assert c['blocks']==[{'sms':4,'words':15}]*2
assert wave['gpio']==18 and wave['slice']==1
assert c['timing']['period_counts_range']==[32,32768]
for n in (32,33,127):
    model=Model('nine_workers',c)
    acc=previous=0
    ctr=n-1
    other=n
    rows=c['assignments']
    functions=report('nine_workers')['functions']['features']
    for _ in range(20):
        model.cycle(False,{r['input_gpio']:0 for r in rows})
    for tick in range(101):
        levels=(tick*167+57)&255
        pins={r['input_gpio']:(levels>>functions[r['functions'][0]]['input'])&1 for r in rows}
        for step_index in range(n):
            ctr=(ctr+1)%n
            other=(other+1)%(2*n)
            model.cycle(ctr<n//2,pins)
            if step_index==3:
                assert int(other<n)==tick%2
                assert sum(val<<(pin-8) for pin,val in model.bus().items())==acc
        acc^=previous & ~levels
        previous=levels
print('RP2040: 8 SM in two blocks, 2 synchronously enabled PWM slices, odd/even periods passed')

# Independent labeled assignment oracle; only the renaming of interchangeable
# counter lanes is quotiented. Require every part multiset and every BOM.
from itertools import product
from collections import Counter
for n in ('parallel','four','nine_workers'):
    a=report(n)['allocation']
    fixed=[c for c in a['configurations'] if c.get('implementation')=='shared-clock register packages']
    functions=report(n)['functions']['features'].values()
    counter_count=sum(f['kind']=='counter' for f in functions)
    published=sum(len(f['outputs']) for f in functions)
    signatures={}
    for design in fixed:
        parts=[r['unit'].split('#')[0] for r in design['assignments'] if 'channel' in r]
        signature=tuple(sorted(parts))
        assert signature not in signatures
        signatures[signature]=design['devices']
        assert design['status']=='CONDITIONAL MATCH' and design['logic_family_exception']
    # These sampled launch/capture recipes require the characterized 3.3 V parts.
    # Equivalent HC variants without these bounds no longer multiply the oracle.
    types=['SN74LV161A','SN74LV393A']
    oracle={}
    for parts in {tuple(sorted(x)) for x in product(types,repeat=counter_count)}:
        # Each rising-edge 161 needs a complementary sampled falling edge.
        # Phase feedback uses another single FF. Other D/Qs share 8-lane banks.
        inverse=sum('161' in part for part in parts)
        banks,tail=divmod(published+counter_count-inverse,8)
        bill={p:(n+1)//2 if '393' in p else n for p,n in Counter(parts).items()}
        bill.update(LTC6900=1,SN74LV273A=banks+int(tail>1),SN74LVC1G74=1+inverse+int(tail==1))
        if sum(bill.values())<=9:
            oracle[parts]=bill
    assert signatures==oracle and not a['truncated'], n
    print(n,'nodes',a['search_nodes'],'distinct small packed counter assignments',len(oracle))
